//! PS7 ISE v2 — cross-platform PowerShell ISE built on iced.
//!
//! Script pane: `iced-code-editor` with PowerShell syntax highlighting (two-face/syntect),
//! tabbed buffers with file Open/Save, and command completion answered by the engine's
//! own TabExpansion2.
//! Console pane: colored output stream from the engine child process.
//! Debugging: line breakpoints (F9), Step/Continue, Variables and Call Stack panel.
//! Engine: `PowerShellEngineHost.exe` speaking the same line-based protocol as v1.x.

#![allow(dead_code)]
// The app is all GUI: without this Windows allocates a console window before
// main() even runs, and it sits there behind the ISE for the whole session.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod commands;
mod debug;
mod engine;
mod icons;
mod menu;
mod settings;
mod spell;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::widget::{
    button, column, container, mouse_area, pick_list, row, scrollable, space, stack, svg, text,
    text_input, tooltip,
};
// The scrollable ids that the `follow_output` pin targets.
const CONSOLE_OUTPUT: &str = "ps7ise-console-output";
const IMMEDIATE_OUTPUT: &str = "ps7ise-immediate";
const DEBUG_PANEL: &str = "ps7ise-debug-panel";

use iced::{Element, Fill, Length, Task, Theme};

use iced_code_editor::{
    from_iced_theme, view_lsp_overlay, CodeEditor, LspOverlayMessage, LspOverlayState, LspPosition,
    LspRange, LspTextChange, Message as EditorMessage,
};

use debug::{DebugKind, Model as DebugModel, VariableRow};
use engine::{Engine, EventKind, JobsOffer};

fn main() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .subscription(App::subscription)
        .theme(App::theme)
        .title(|_app: &App| format!("PowerShell 7 ISE v{}", env!("CARGO_PKG_VERSION")))
        .window_size((1200.0, 800.0))
        .run()
}

// ─── Model ───────────────────────────────────────────────────────────────────

struct App {
    tabs: Vec<Tab>,
    current: usize,
    console_lines: Vec<ConsoleLine>,
    console_input: String,
    /// Commands typed into the console, oldest first, recalled with Up/Down
    /// like the v1 pane. Password lines never enter it (see `masked`).
    console_history: Vec<String>,
    history_pos: usize,
    /// The half-typed line put aside while recalling, restored on Down past
    /// the newest entry.
    history_draft: String,
    /// The engine is waiting for a line it must not echo (`Read-Host
    /// -AsSecureString`): the console input draws dots and the answer skips
    /// both the history and the echo.
    masked: bool,
    /// The engine's offer to enable background jobs, taken from it once at startup. `None` means
    /// jobs work here - or the engine has not spoken yet, which draws the same nothing.
    jobs_offer: Option<JobsOffer>,
    engine: Arc<Mutex<Option<Engine>>>,
    status: String,
    dark_mode: bool,
    running: bool,
    debug: DebugModel,
    show_debug_panel: bool,
    immediate_input: String,
    spell: spell::SpellChecker,
    overlay: LspOverlayState,
    last_completion_token: String,
    /// Ticks until the next completion re-ask (the engine answers empty while
    /// the session is busy, so an empty answer gets retried while the token
    /// stays put). 0 = nothing pending.
    completion_retry: u8,
    theme: Theme,
    // Menus and panes (the v1 menu bar, rebuilt on iced widgets).
    open_menu: Option<usize>,
    /// The File menu's history, newest first, kept between runs.
    mru: Vec<String>,
    /// Where that history is written. A field rather than `settings::file()` at every call, so a test
    /// can point it at its own folder instead of editing the developer's settings.
    settings_file: Option<PathBuf>,
    show_script: bool,
    show_console: bool,
    /// The console and Immediate panes are pinned to their end while output arrives, so a
    /// running command stays readable. View > Follow Output releases the pin: without it, a
    /// scrollback read mid-stream is impossible, the next line snaps back.
    follow_output: bool,
    /// Whether we've already checked for updates this session (once per launch).
    update_checked: bool,
    // Commands column: the v1 right-hand pane over the `commands` store.
    show_commands: bool,
    cmds: commands::CommandStore,
    cmd_find: String,
    /// Index into `cmds.modules()`, None = every module.
    cmd_module: Option<usize>,
    cmd_selected: Option<String>,
    // ─── Command pane (functional; the spike's rulings made real) ─────────
    /// The Console pane's visibility (View > Show/Hide Console Pane). When
    /// shown, the Command pane's slot carries a Command/Console switcher and
    /// Console draws a labelled placeholder until the pseudoconsole probe
    /// attaches a real terminal.
    show_term: bool,
    /// Which tab the switcher shows: `true` = Console, `false` = Command.
    term_active: bool,
    /// The live Write-Progress block: the newest progress line, replaced in
    /// place while the command runs and settled into the stream (one dim
    /// line) when the engine reports the record completed. `None` = idle.
    progress: Option<String>,
    /// The completion picker above the command input: the engine's own
    /// TabExpansion2 answers for the token at the end of the input, Up/Down
    /// move `picker_sel`, Enter inserts, Esc closes.
    picker_items: Vec<String>,
    picker_sel: usize,
    /// The token `picker_items` was asked for, so each token queries once.
    picker_token: String,
    /// Ctrl+R reverse search over `console_history`: the query is typed into
    /// the command input itself, the newest match shows above it, Enter
    /// accepts the match, Esc restores the draft.
    searching: bool,
    /// The half-typed line put aside when the search started.
    search_draft: String,
    search_match: Option<String>,
}

/// One colored run of text in the console pane.
#[derive(Clone)]
struct ConsoleLine {
    fg: [u8; 3],
    text: String,
}

/// One script buffer. Each tab owns its editor, so switching tabs keeps every
/// tab's undo history and selection; `path` is the file it is bound to and
/// `saved_hash` the content at the last save (dirty = content changed since).
struct Tab {
    editor: CodeEditor,
    path: Option<PathBuf>,
    saved_hash: u64,
    spell_hash: u64,
}

impl Tab {
    fn new(text: &str, path: Option<PathBuf>) -> Self {
        let editor = CodeEditor::new(text, "ps1")
            .with_line_numbers_enabled(true)
            .with_folding_enabled(true);
        Self {
            editor,
            path,
            saved_hash: content_hash(text),
            spell_hash: 0,
        }
    }

    fn is_dirty(&self) -> bool {
        content_hash(&self.editor.content()) != self.saved_hash
    }

    fn title(&self) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into());
        if self.is_dirty() {
            format!("{name} \u{25cf}")
        } else {
            name
        }
    }
}

/// FNV-1a: cheap content fingerprint for the dirty flag and the spell-check
/// re-run trigger.
fn content_hash(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in text.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Maps an output colour meant for the dark console onto the light theme.
/// The engine picks its colours against a dark background - pale greys and
/// pastels vanish on Catppuccin Latte - so on light a too-bright colour is
/// pulled to a solid dark tone, keeping its hue. Near-grey goes to plain
/// black rather than to a muddy tint.
fn pane_color(rgb: [u8; 3], dark: bool) -> iced::Color {
    let [r, g, b] = rgb;
    let color = iced::Color::from_rgb8(r, g, b);
    if dark {
        return color;
    }
    let (h, s, l) = rgb_to_hsl(color);
    let l = if l > 0.55 { 0.28 } else { l };
    let s = if s < 0.15 { 0.0 } else { s.max(0.55) };
    hsl_to_rgb(h, s, l)
}

fn rgb_to_hsl(c: iced::Color) -> (f32, f32, f32) {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == c.r {
        ((c.g - c.b) / d + (if c.g < c.b { 6.0 } else { 0.0 })) / 6.0
    } else if max == c.g {
        ((c.b - c.r) / d + 2.0) / 6.0
    } else {
        ((c.r - c.g) / d + 4.0) / 6.0
    };
    (h, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> iced::Color {
    if s.abs() < f32::EPSILON {
        return iced::Color::from_rgb(l, l, l);
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let channel = |mut t: f32| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            return p + (q - p) * 6.0 * t;
        }
        if t < 1.0 / 2.0 {
            return q;
        }
        if t < 2.0 / 3.0 {
            return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
        }
        p
    };
    iced::Color::from_rgb(channel(h + 1.0 / 3.0), channel(h), channel(h - 1.0 / 3.0))
}

// ─── Messages ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
enum Message {
    EditorEvent(EditorMessage),
    PollEngine,
    ConsoleSubmitted,
    ConsoleInputChanged(String),
    ConsoleHistoryUp,
    ConsoleHistoryDown,
    /// Right-click in the console pane: paste the clipboard into the prompt.
    ConsoleRightPaste,
    ConsoleClipboard(Option<String>),
    /// The job offer's button: run the engine's own `enable-jobs` script in this session. Only
    /// offered when the engine said its folder is writable, which it found out by writing a file.
    JobsEnable,
    /// Put that command on the clipboard, for a terminal that has the permissions the folder needs.
    JobsCopy,
    /// Stop showing the offer. Nothing remembers it: the engine re-derives the state from the
    /// folder at every start, so a dismissal lasts until the next one.
    JobsDismiss,
    RunScript,
    RunSelection,
    /// F5: Run Script normally, Continue while the debugger holds the shell
    /// (the v1 binding).
    GlobalF5,
    StopExecution,
    ToggleTheme,
    SetTheme(bool),
    EngineReady(bool),
    // Files and tabs
    FileNew,
    FileOpen,
    FileSave,
    FileSaveAs,
    /// A path from the File menu's most-recently-used list. The path is carried with the row rather
    /// than indexed, so a menu rebuilt between opening and clicking cannot open the wrong file.
    MruOpen(String),
    TabSelected(usize),
    TabClose(usize),
    // The native dialogs run off the update thread (see dialog_* handlers):
    // these carry their answers back once the user has dealt with them.
    DialogOpened(Option<PathBuf>),
    DialogSaveAs(Option<PathBuf>),
    DialogCloseTab(usize, bool),
    DialogDismissed,
    // Menu bar (the v1 menus; the table lives in App::menu_table)
    MenuToggle(usize),
    MenuPick(usize, usize),
    MenuClose,
    Exit,
    // Edit menu, aimed at the script pane
    EditorCut,
    EditorCopy,
    EditorPasteAsk,
    EditorPaste(Option<String>),
    // View menu
    ToggleScriptPane,
    ToggleConsolePane,
    ClearConsole,
    Help,
    About,
    RunAsAdmin,
    // Debugging
    ToggleBreakpoint,
    ClearBreakpoints,
    DebugContinue,
    DebugStepInto,
    DebugStepOver,
    DebugStepOut,
    DebugStop,
    DebugFrameClicked(usize),
    DebugEvaluate,
    DebugInputChanged(String),
    ToggleDebugPanel,
    ToggleFollowOutput,
    // Commands column
    CommandsToggled,
    CmdFindChanged(String),
    CmdModulePicked(String),
    CmdRowClicked(String),
    CmdInsert,
    CmdRun,
    CmdRefresh,
    // Command pane
    ToggleTermPane,
    TermSelected(bool),
    ConsoleSearchToggle,
    // Editor overlays (completion popup, hover card)
    Overlay(LspOverlayMessage),
}

// ─── App lifecycle ───────────────────────────────────────────────────────────

/// Where a tab's buffer is written when it has no saved file, so the debugger
/// can bind breakpoints (SetPSBreakpoint requires a real file path, not
/// console-pasted text).
/// shortcut: keyed by tab position, so closing a tab shifts which file a stale
/// breakpoint points at; save the script and reopen it to re-bind.
fn temp_script_path(tab_index: usize) -> PathBuf {
    std::env::temp_dir().join(format!("ps7ise-unsaved-{tab_index}.ps1"))
}

/// The identifier-ish token at the end of `line` (letters, digits, `-`, `_`) -
/// the rule `token_at_caret` applies to the editor, applied to the command input.
fn input_token(line: &str) -> String {
    line.chars()
        .rev()
        .take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
        .collect::<Vec<char>>()
        .into_iter()
        .rev()
        .collect()
}

/// Replace the token at the end of `line` with `label` - the picker's Enter.
/// Char-counted, not byte-sliced: the token can hold non-ASCII letters.
fn apply_completion(line: &str, label: &str) -> String {
    let keep = line.chars().count() - input_token(line).chars().count();
    let head = line.chars().take(keep).collect::<String>();
    head + label
}

/// The newest history entry containing `query`, case-insensitive; `None` when
/// the query is empty or nothing matches (Ctrl+R).
fn history_match(history: &[String], query: &str) -> Option<String> {
    if query.is_empty() {
        return None;
    }
    let q = query.to_lowercase();
    history
        .iter()
        .rev()
        .find(|h| h.to_lowercase().contains(&q))
        .cloned()
}

impl App {
    fn new() -> (Self, Task<Message>) {
        // `PS7_ISE.exe demo.ps1` starts with that file in a tab.
        let startup = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .and_then(|p| std::fs::read_to_string(&p).ok().map(|text| (p, text)));
        let startup_path = startup.as_ref().map(|(path, _)| path.clone());
        let tabs = vec![match startup {
            Some((path, text)) => Tab::new(&text, Some(path)),
            None => Tab::new("", None),
        }];

        let engine_slot = Arc::new(Mutex::new(None));

        let task = {
            let slot = engine_slot.clone();
            Task::perform(
                async move {
                    let result = start_engine().await;
                    match result {
                        Ok(eng) => {
                            *slot.lock().unwrap() = Some(eng);
                            true
                        }
                        Err(_) => false,
                    }
                },
                Message::EngineReady,
            )
        };

        let theme = Theme::CatppuccinMocha;
        let mut tabs = tabs;
        // The canvas editor carries its own colour style; without this the
        // script pane would keep its default palette whatever the app theme
        // later becomes.
        for tab in &mut tabs {
            tab.editor.set_theme(from_iced_theme(&theme));
        }

        // The File menu's history, with this run's startup file already at the top: opening a script
        // by double-clicking it is exactly the thing worth remembering.
        let settings_file = settings::file();
        let mut mru = settings_file
            .as_ref()
            .map(|path| settings::load(path))
            .unwrap_or_default();
        if let Some(path) = startup_path {
            settings::remember(&mut mru, &path);
            if let Some(file) = &settings_file {
                settings::save(file, &mru);
            }
        }

        // Screenshot hook: `PS7ISE_VIEW=console` starts with the Console tab
        // selected, so the pane can be photographed without menu clicking.
        let term_active = std::env::var("PS7ISE_VIEW").as_deref() == Ok("console");

        (
            Self {
                tabs,
                current: 0,
                follow_output: true,
                console_lines: Vec::new(),
                console_input: String::new(),
                console_history: Vec::new(),
                history_pos: 0,
                history_draft: String::new(),
                masked: false,
                jobs_offer: None,
                engine: engine_slot,
                status: "Starting PowerShell engine...".into(),
                dark_mode: true,
                running: false,
                debug: DebugModel::default(),
                show_debug_panel: false,
                immediate_input: String::new(),
                spell: spell::SpellChecker::new(),
                overlay: LspOverlayState::new(),
                last_completion_token: String::new(),
                completion_retry: 0,
                theme,
                open_menu: None,
                mru,
                settings_file,
                show_script: true,
                show_console: true,
                update_checked: false,
                show_commands: false,
                cmds: commands::CommandStore::default(),
                cmd_find: String::new(),
                cmd_module: None,
                cmd_selected: None,
                show_term: true,
                term_active,
                progress: None,
                picker_items: Vec::new(),
                picker_sel: 0,
                picker_token: String::new(),
                searching: false,
                search_draft: String::new(),
                search_match: None,
            },
            task,
        )
    }

    fn tab(&self) -> &Tab {
        &self.tabs[self.current]
    }

    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.current]
    }

    /// Switches light/dark. The canvas editor keeps its own colour style, so
    /// every tab's editor is restyled here - without this the script pane
    /// stayed on its original palette no matter what the app theme became.
    fn apply_theme(&mut self, dark: bool) {
        self.dark_mode = dark;
        self.theme = if dark {
            Theme::CatppuccinMocha
        } else {
            Theme::CatppuccinLatte
        };
        for tab in &mut self.tabs {
            tab.editor.set_theme(from_iced_theme(&self.theme));
        }
    }

    /// What Run Selection executes: the selection, or the whole buffer when
    /// nothing is selected (v1 fell back to Run Script, which is the same
    /// text for a clean tab and keeps an unsaved one running too).
    fn run_selection_text(&self) -> String {
        match self.tab().editor.selected_text() {
            Some(selection) if !selection.is_empty() => selection,
            _ => self.tab().editor.content(),
        }
    }

    /// The command line the Insert button writes: the name plus its
    /// mandatory parameters as `-Name <type>` placeholders the user fills in,
    /// like the original ISE's command builder.
    fn cmd_skeleton(&self, name: &str) -> String {
        let mut out = name.to_owned();
        if let Some(detail) = self.cmds.detail(name) {
            for p in detail.parameters.iter().filter(|p| !p.is_common) {
                if !p.mandatory {
                    continue;
                }
                if p.is_switch {
                    out.push_str(&format!(" -{}", p.name));
                } else {
                    out.push_str(&format!(" -{} <{}>", p.name, p.type_name));
                }
            }
        }
        out.push(' ');
        out
    }

    /// The menu bar, built fresh for both the view and the click handler so
    /// the two can never disagree. Rows with `None` are shown greyed - the
    /// action exists but the current state refuses it, which is what v1's
    /// enabled/disabled menu items said.
    fn menu_table(&self) -> Vec<(&str, Vec<(&str, Option<Message>)>)> {
        let paused = self.debug.stop.is_some();
        let mut file: Vec<(&str, Option<Message>)> = vec![
            ("New Script\tCtrl+N", Some(Message::FileNew)),
            ("Open Script...\tCtrl+O", Some(Message::FileOpen)),
            ("Save Script\tCtrl+S", Some(Message::FileSave)),
            ("Save Script As...\tCtrl+Shift+S", Some(Message::FileSaveAs)),
            ("Close Script\tCtrl+W", Some(Message::TabClose(self.current))),
            ("Exit", Some(Message::Exit)),
        ];
        if !self.mru.is_empty() {
            // The scripts from the last runs, newest first, under a row with no action: an item with
            // nothing to do is drawn greyed and inert, which reads as the divider without the
            // dropdown growing a concept for one. The label is the whole path, because two scripts
            // called `Get-Data.ps1` are only told apart by the folder they live in.
            file.push(("", None));
            file.extend(
                self.mru
                    .iter()
                    .map(|path| (path.as_str(), Some(Message::MruOpen(path.clone())))),
            );
        }
        vec![
            ("File", file),
            (
                "Edit",
                vec![
                    ("Cut", Some(Message::EditorCut)),
                    ("Copy", Some(Message::EditorCopy)),
                    ("Paste", Some(Message::EditorPasteAsk)),
                ],
            ),
            (
                "Debug",
                vec![
                    ("Run Script\tF5", Some(Message::RunScript)),
                    ("Run Selection\tF8", Some(Message::RunSelection)),
                    ("Stop Run\tCtrl+C", Some(Message::StopExecution)),
                    ("Toggle Breakpoint\tF9", Some(Message::ToggleBreakpoint)),
                    (
                        "Clear All Breakpoints",
                        (!self.debug.breakpoints.is_empty()).then_some(Message::ClearBreakpoints),
                    ),
                    ("Continue\tF5", paused.then_some(Message::DebugContinue)),
                    ("Step Into\tF11", paused.then_some(Message::DebugStepInto)),
                    ("Step Over\tF10", paused.then_some(Message::DebugStepOver)),
                    ("Step Out\tShift+F11", paused.then_some(Message::DebugStepOut)),
                    ("Stop Debugger\tShift+F5", paused.then_some(Message::DebugStop)),
                ],
            ),
            (
                "View",
                vec![
                    (
                        "Show/Hide Script Pane",
                        Some(Message::ToggleScriptPane),
                    ),
                    (
                        "Show/Hide Command Pane",
                        Some(Message::ToggleConsolePane),
                    ),
                    (
                        "Show/Hide Console Pane",
                        Some(Message::ToggleTermPane),
                    ),
                    ("Clear Command Pane", Some(Message::ClearConsole)),
                    (
                        "Show/Hide Commands Column",
                        Some(Message::CommandsToggled),
                    ),
                    (
                        "Show/Hide Debugger Column",
                        Some(Message::ToggleDebugPanel),
                    ),
                    ("Follow Output", Some(Message::ToggleFollowOutput)),
                    ("Refresh Command List", Some(Message::CmdRefresh)),
                    ("Light Mode", Some(Message::SetTheme(false))),
                    ("Dark Mode", Some(Message::SetTheme(true))),
                ],
            ),
            (
                "Help",
                vec![
                    ("PowerShell 7 Help\tF1", Some(Message::Help)),
                    ("About PowerShell ISE", Some(Message::About)),
                    ("Run as Administrator", Some(Message::RunAsAdmin)),
                ],
            ),
        ]
    }

    /// Runs the message, then pins to their end the panes output was written to. Kept
    /// apart from the match so every append is followed, including the ones a message
    /// reaches through `self.update`.
    fn update(&mut self, message: Message) -> Task<Message> {
        let before = (self.console_lines.len(), self.debug.immediate.len());
        let task = self.update_message(message);
        Task::batch(
            self.grown_panes(before)
                .into_iter()
                .map(iced::widget::operation::snap_to_end),
        )
        .chain(task)
    }

    /// The scrollable ids written to since `before`, empty when the pin is off. A pane
    /// that did not grow is left exactly where the reader put it.
    fn grown_panes(&self, before: (usize, usize)) -> Vec<&'static str> {
        if !self.follow_output {
            return Vec::new();
        }
        let mut grown = Vec::new();
        if self.console_lines.len() > before.0 {
            grown.push(CONSOLE_OUTPUT);
        }
        if self.debug.immediate.len() > before.1 {
            grown.extend([IMMEDIATE_OUTPUT, DEBUG_PANEL]);
        }
        grown
    }

    fn update_message(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::EditorEvent(event) => self
                .tab_mut()
                .editor
                .update(&event)
                .map(Message::EditorEvent),

            Message::EngineReady(true) => {
                self.status = "Ready".into();
                self.console_lines.push(ConsoleLine {
                    fg: [0x0c, 0xc0, 0xb0],
                    text: "PowerShell 7 engine started. Type a command or press Run.".into(),
                });
                // Ask for existing breakpoints as soon as the shell is up.
                if let Ok(mut g) = self.engine.lock() {
                    if let Some(eng) = g.as_mut() {
                        eng.debug_request("l", "");
                    }
                }
                Task::none()
            }
            Message::EngineReady(false) => {
                self.status = "Engine failed to start".into();
                self.console_lines.push(ConsoleLine {
                    fg: [0xff, 0x44, 0x44],
                    text: "Engine failed to start. The PowerShellEngineHost files must sit \
                           next to PS7_ISE.exe; on Linux/macOS `dotnet` must also be on PATH."
                        .into(),
                });
                Task::none()
            }

            Message::PollEngine => {
                self.poll_engine();
                Task::none()
            }

            Message::ConsoleSubmitted => {
                // With the picker open, Enter inserts the selection instead of
                // submitting; with a search open, Enter accepts the match.
                if !self.picker_items.is_empty() {
                    if let Some(item) = self.picker_items.get(self.picker_sel).cloned() {
                        self.console_input = apply_completion(&self.console_input, &item);
                        self.picker_close();
                    }
                    return Task::none();
                }
                if self.searching {
                    if let Some(m) = self.search_match.take() {
                        self.console_input = m;
                    }
                    self.searching = false;
                    self.search_draft.clear();
                    return Task::none();
                }
                let line = std::mem::take(&mut self.console_input);
                if !line.is_empty() {
                    let masked = std::mem::take(&mut self.masked);
                    self.console_lines.push(ConsoleLine {
                        fg: [0xcc, 0xcc, 0xcc],
                        // A password keeps its stars in the transcript too.
                        text: if masked { "PS> ****".into() } else { format!("PS> {line}") },
                    });
                    if !masked {
                        self.console_history.push(line.clone());
                        self.history_pos = self.console_history.len();
                        self.history_draft.clear();
                    }
                    if let Ok(mut g) = self.engine.lock() {
                        if let Some(eng) = g.as_mut() {
                            eng.execute(&line);
                        }
                    }
                }
                Task::none()
            }

            Message::ConsoleInputChanged(val) => {
                self.console_input = val;
                if self.searching {
                    self.search_match = history_match(&self.console_history, &self.console_input);
                } else {
                    self.picker_refresh();
                }
                Task::none()
            }

            Message::ConsoleHistoryUp => {
                if !self.picker_items.is_empty() {
                    self.picker_sel = self.picker_sel.saturating_sub(1);
                } else if !self.searching && !self.console_history.is_empty() {
                    if self.history_pos == self.console_history.len() {
                        self.history_draft = std::mem::take(&mut self.console_input);
                    }
                    self.history_pos = self.history_pos.saturating_sub(1);
                    self.console_input = self.console_history[self.history_pos].clone();
                }
                Task::none()
            }

            Message::ConsoleHistoryDown => {
                if !self.picker_items.is_empty() {
                    let last = self.picker_items.len() - 1;
                    self.picker_sel = (self.picker_sel + 1).min(last);
                } else if !self.searching && self.history_pos < self.console_history.len() {
                    self.history_pos += 1;
                    self.console_input = if self.history_pos == self.console_history.len() {
                        std::mem::take(&mut self.history_draft)
                    } else {
                        self.console_history[self.history_pos].clone()
                    };
                }
                Task::none()
            }

            Message::ConsoleRightPaste => {
                iced::clipboard::read().map(Message::ConsoleClipboard)
            }

            Message::ConsoleClipboard(Some(text)) => {
                self.console_input.push_str(&text);
                Task::none()
            }

            Message::ConsoleClipboard(None) => Task::none(),

            Message::JobsEnable => {
                // The command goes through the path a typed line takes, which is what puts it in the
                // transcript and the history like any other command. It is a PowerShell script run in
                // the engine's own runspace, so it needs no `pwsh` - the payload has none, on purpose.
                match self.jobs_offer.take() {
                    Some(offer) if !offer.command.is_empty() => {
                        self.console_input = offer.command;
                        self.update(Message::ConsoleSubmitted)
                    }
                    _ => Task::none(),
                }
            }

            Message::JobsCopy => {
                match self.jobs_offer.as_ref() {
                    Some(offer) => {
                        self.status = "Copied the enable-jobs command - run it in a terminal that \
                                       can write to the application's folder"
                            .into();
                        iced::clipboard::write(offer.command.clone())
                    }
                    None => Task::none(),
                }
            }

            Message::JobsDismiss => {
                self.jobs_offer = None;
                Task::none()
            }

            Message::FileNew => {
                self.tabs.push(Tab::new("", None));
                self.current = self.tabs.len() - 1;
                self.on_tab_switch();
                Task::none()
            }

            Message::FileOpen => dialog_open(),

            Message::DialogOpened(Some(path)) => {
                if self.open_path(path.clone()) {
                    self.note_path(&path);
                }
                Task::none()
            }

            Message::DialogOpened(None) => Task::none(),

            Message::FileSave => match self.tab().path.clone() {
                Some(path) => {
                    if self.save_current(&path) {
                        self.note_path(&path);
                    }
                    Task::none()
                }
                None => self.save_as(),
            },

            Message::FileSaveAs => self.save_as(),

            Message::DialogSaveAs(Some(path)) => {
                if self.save_current(&path) {
                    self.note_path(&path);
                }
                Task::none()
            }

            Message::DialogSaveAs(None) => Task::none(),

            Message::MruOpen(path) => {
                // Clicking the top row again is the ordinary case: open_path focuses the tab that is
                // already showing the file, and note_path puts the row back at the top of the menu.
                let path = PathBuf::from(path);
                if self.open_path(path.clone()) {
                    self.note_path(&path);
                }
                Task::none()
            }

            Message::TabSelected(i) => {
                if i < self.tabs.len() {
                    self.current = i;
                    self.on_tab_switch();
                }
                Task::none()
            }

            Message::TabClose(i) => {
                if i >= self.tabs.len() {
                    return Task::none();
                }
                if self.tabs[i].is_dirty() {
                    // Ask off the update thread; the tab closes in
                    // DialogCloseTab when the user has answered.
                    let title = self.tabs[i].title();
                    return Task::perform(
                        async move {
                            rfd::AsyncMessageDialog::new()
                                .set_title("Unsaved changes")
                                .set_description(format!(
                                    "Close {title} and discard its changes?"
                                ))
                                .set_buttons(rfd::MessageButtons::YesNo)
                                .show()
                                .await
                                == rfd::MessageDialogResult::Yes
                        },
                        move |yes| Message::DialogCloseTab(i, yes),
                    );
                }
                self.close_tab(i)
            }

            Message::DialogCloseTab(i, true) => {
                if i < self.tabs.len() {
                    self.close_tab(i)
                } else {
                    Task::none()
                }
            }

            Message::DialogCloseTab(_, false) => Task::none(),

            Message::RunScript => {
                let script = self.tab().editor.content();
                if !script.trim().is_empty() {
                    self.console_lines.push(ConsoleLine {
                        fg: [0x0c, 0xc0, 0xb0],
                        text: "PS> Running script...".into(),
                    });
                    // The debugger binds breakpoints to a real path
                    // (SetPSBreakpoint needs one): a clean tab runs as its own
                    // file, an unsaved or edited buffer through a per-tab temp
                    // copy - the user's file is never overwritten unasked.
                    let path = self.run_path();
                    if std::fs::write(&path, &script).is_err() {
                        self.status = "Could not write temp script".into();
                        return Task::none();
                    }
                    if let Ok(mut g) = self.engine.lock() {
                        if let Some(eng) = g.as_mut() {
                            eng.execute(&format!(". '{}'", path.display()));
                        }
                    }
                }
                Task::none()
            }

            Message::GlobalF5 => {
                if self.debug.stop.is_some() {
                    self.update(Message::DebugContinue)
                } else {
                    self.update(Message::RunScript)
                }
            }

            Message::RunSelection => {
                // v1 semantics: the selection if there is one, the whole
                // buffer if not. Text goes to the prompt as typed lines, so
                // unlike Run Script this cannot carry breakpoints - the shell
                // is running a block of text with no file behind it.
                let text = self.run_selection_text();
                if text.trim().is_empty() {
                    self.status = "Nothing to run".into();
                    return Task::none();
                }
                self.console_lines.push(ConsoleLine {
                    fg: [0x9c, 0xa3, 0xb8],
                    text: text.trim_end().to_owned(),
                });
                if let Ok(mut g) = self.engine.lock() {
                    if let Some(eng) = g.as_mut() {
                        // The engine feeds characters to the console input, so
                        // the line endings the shell's own Enter key expects.
                        eng.execute(&text.replace("\r\n", "\n").replace('\n', "\r\n"));
                    }
                }
                Task::none()
            }

            Message::StopExecution => {
                if let Ok(mut g) = self.engine.lock() {
                    if let Some(eng) = g.as_mut() {
                        eng.stop();
                    }
                }
                Task::none()
            }

            Message::ToggleTheme => {
                let dark = !self.dark_mode;
                self.apply_theme(dark);
                Task::none()
            }

            Message::SetTheme(dark) => {
                self.apply_theme(dark);
                Task::none()
            }

            // ─── Menu bar ─────────────────────────────────────────────────

            Message::MenuToggle(m) => {
                self.open_menu = if self.open_menu == Some(m) {
                    None
                } else {
                    Some(m)
                };
                Task::none()
            }

            Message::MenuPick(menu, item) => {
                self.open_menu = None;
                let message = self
                    .menu_table()
                    .get(menu)
                    .and_then(|(_, items)| items.get(item))
                    .and_then(|(_, message)| message.clone());
                match message {
                    Some(message) => self.update(message),
                    None => Task::none(),
                }
            }

            Message::MenuClose => {
                // Esc has one job at a time: leave the search, then dismiss
                // the picker, then close the menu - in that order.
                if self.searching {
                    self.searching = false;
                    self.console_input = std::mem::take(&mut self.search_draft);
                    self.search_match = None;
                } else if !self.picker_items.is_empty() {
                    self.picker_close();
                }
                self.open_menu = None;
                Task::none()
            }

            Message::Exit => iced::exit(),

            // ─── Edit menu (script pane) ──────────────────────────────────

            Message::EditorCut => self
                .tab_mut()
                .editor
                .update(&EditorMessage::Cut)
                .map(Message::EditorEvent),

            Message::EditorCopy => self
                .tab_mut()
                .editor
                .update(&EditorMessage::Copy)
                .map(Message::EditorEvent),

            Message::EditorPasteAsk => iced::clipboard::read().map(Message::EditorPaste),

            Message::EditorPaste(Some(text)) => self
                .tab_mut()
                .editor
                .update(&EditorMessage::Paste(text))
                .map(Message::EditorEvent),

            Message::EditorPaste(None) => Task::none(),

            // ─── View menu ────────────────────────────────────────────────

            Message::ToggleScriptPane => {
                self.show_script = !self.show_script;
                Task::none()
            }

            Message::ToggleConsolePane => {
                self.show_console = !self.show_console;
                Task::none()
            }

            Message::ClearConsole => {
                self.console_lines.clear();
                Task::none()
            }

            // ─── Command pane ─────────────────────────────────────────────

            Message::ToggleTermPane => {
                self.show_term = !self.show_term;
                Task::none()
            }

            Message::TermSelected(active) => {
                self.term_active = active;
                Task::none()
            }

            Message::ConsoleSearchToggle => {
                if self.searching {
                    // Ctrl+R again cancels, as Esc does.
                    self.searching = false;
                    self.console_input = std::mem::take(&mut self.search_draft);
                    self.search_match = None;
                } else {
                    self.picker_close();
                    self.search_draft = std::mem::take(&mut self.console_input);
                    self.searching = true;
                    self.search_match = None;
                }
                Task::none()
            }

            Message::Help => {
                open_url("https://learn.microsoft.com/powershell/");
                Task::none()
            }

            Message::About => Task::perform(
                async move {
                    rfd::AsyncMessageDialog::new()
                        .set_title("About PowerShell ISE")
                        .set_description(format!(
                            "PowerShell 7 ISE v{} - iced front end hosting PowerShell 7 in \
                             PowerShellEngineHost.\n\nhttps://github.com/haplopeart/PS7_ISE",
                            env!("CARGO_PKG_VERSION")
                        ))
                        .show()
                        .await;
                },
                |_| Message::DialogDismissed,
            ),

            Message::DialogDismissed => Task::none(),

            Message::RunAsAdmin => {
                self.status = run_as_admin();
                if self.status == "Started as Administrator" {
                    return iced::exit();
                }
                Task::none()
            }

            // ─── Debugging ────────────────────────────────────────────────

            Message::ToggleBreakpoint => {
                let (line, _) = self.tab().editor.cursor_position();
                let line_1based = (line + 1) as i32;
                // Breakpoints bind to the same path Run Script executes.
                let path = self.run_path();
                let _ = std::fs::write(&path, self.tab().editor.content());
                let script = path.display().to_string();

                // Check if there is a breakpoint on this line already.
                let existing = self.debug.breakpoints.iter()
                    .find(|bp| bp.line == line_1based)
                    .map(|bp| bp.id);

                if let Ok(mut g) = self.engine.lock() {
                    if let Some(eng) = g.as_mut() {
                        match existing {
                            Some(id) => eng.debug_request("b", &format!("-{id}")),
                            None => eng.debug_request("b", &format!("+{line_1based} {script}")),
                        }
                    }
                }
                Task::none()
            }

            // A resume asked outside a stop is one the engine can only
            // refuse, so the window refuses it where the user asked - the
            // menu disables these rows and the shortcuts stop here.
            Message::DebugContinue => {
                if self.debug.stop.is_none() {
                    return Task::none();
                }
                if let Ok(mut g) = self.engine.lock() {
                    if let Some(eng) = g.as_mut() {
                        eng.debug_resume("c");
                    }
                }
                self.debug.clear_stop();
                self.show_debug_panel = false;
                self.status = "Running...".into();
                Task::none()
            }

            Message::DebugStepInto => {
                if self.debug.stop.is_some() {
                    if let Ok(mut g) = self.engine.lock() {
                        if let Some(eng) = g.as_mut() {
                            eng.debug_resume("i");
                        }
                    }
                }
                Task::none()
            }

            Message::DebugStepOver => {
                if self.debug.stop.is_some() {
                    if let Ok(mut g) = self.engine.lock() {
                        if let Some(eng) = g.as_mut() {
                            eng.debug_resume("o");
                        }
                    }
                }
                Task::none()
            }

            Message::DebugStepOut => {
                if self.debug.stop.is_some() {
                    if let Ok(mut g) = self.engine.lock() {
                        if let Some(eng) = g.as_mut() {
                            eng.debug_resume("u");
                        }
                    }
                }
                Task::none()
            }

            Message::DebugStop => {
                if self.debug.stop.is_some() {
                    if let Ok(mut g) = self.engine.lock() {
                        if let Some(eng) = g.as_mut() {
                            eng.debug_resume("q");
                        }
                    }
                    self.debug.clear_stop();
                    self.show_debug_panel = false;
                    self.status = "Debugger stopped".into();
                }
                Task::none()
            }

            Message::ClearBreakpoints => {
                let ids: Vec<i64> = self.debug.breakpoints.iter().map(|bp| bp.id).collect();
                if let Ok(mut g) = self.engine.lock() {
                    if let Some(eng) = g.as_mut() {
                        for id in ids {
                            eng.debug_request("b", &format!("-{id}"));
                        }
                    }
                }
                Task::none()
            }

            Message::DebugFrameClicked(idx) => {
                self.debug.frame = idx;
                if let Ok(mut g) = self.engine.lock() {
                    if let Some(eng) = g.as_mut() {
                        eng.debug_request("v", &idx.to_string());
                    }
                }
                Task::none()
            }

            Message::DebugEvaluate => {
                let expr = std::mem::take(&mut self.immediate_input);
                if !expr.is_empty() {
                    self.debug.immediate.push(format!("  ? {expr}"));
                    if self.debug.immediate.len() > debug::MAX_IMMEDIATE {
                        let excess = self.debug.immediate.len() - debug::MAX_IMMEDIATE;
                        self.debug.immediate.drain(..excess);
                    }
                    if let Ok(mut g) = self.engine.lock() {
                        if let Some(eng) = g.as_mut() {
                            eng.debug_request("p", &expr);
                        }
                    }
                }
                Task::none()
            }

            Message::DebugInputChanged(val) => {
                self.immediate_input = val;
                Task::none()
            }

            Message::ToggleDebugPanel => {
                self.show_debug_panel = !self.show_debug_panel;
                Task::none()
            }

            Message::ToggleFollowOutput => {
                self.follow_output = !self.follow_output;
                Task::none()
            }

            // ─── Commands column ──────────────────────────────────────────

            Message::CommandsToggled => {
                self.show_commands = !self.show_commands;
                Task::none()
            }

            Message::CmdFindChanged(val) => {
                self.cmd_find = val;
                Task::none()
            }

            Message::CmdModulePicked(name) => {
                self.cmd_module = if name == "All modules" {
                    None
                } else {
                    self.cmds.modules().iter().position(|m| *m == name)
                };
                Task::none()
            }

            Message::CmdRowClicked(name) => {
                self.cmd_selected = Some(name);
                Task::none()
            }

            Message::CmdInsert => {
                let Some(name) = self.cmd_selected.clone() else {
                    return Task::none();
                };
                let skeleton = self.cmd_skeleton(&name);
                let (line, col) = self.tab().editor.cursor_position();
                let edit = LspTextChange {
                    range: LspRange {
                        start: LspPosition { line: line as u32, character: col as u32 },
                        end: LspPosition { line: line as u32, character: col as u32 },
                    },
                    text: skeleton,
                };
                self.tab_mut().editor.apply_lsp_text_edits(&[edit]);
                self.status = format!("Inserted {name} at the caret");
                Task::none()
            }

            Message::CmdRun => {
                let Some(name) = self.cmd_selected.clone() else {
                    return Task::none();
                };
                self.console_lines.push(ConsoleLine {
                    fg: [0xcc, 0xcc, 0xcc],
                    text: format!("PS> {name}"),
                });
                if let Ok(mut g) = self.engine.lock() {
                    if let Some(eng) = g.as_mut() {
                        eng.execute(&name);
                    }
                }
                Task::none()
            }

            Message::CmdRefresh => {
                self.cmds.ask_refresh();
                self.status = "Refreshing the command list...".into();
                Task::none()
            }

            // ─── Completion overlay ───────────────────────────────────────

            Message::Overlay(msg) => match msg {
                LspOverlayMessage::CompletionSelected(i) => {
                    let label = self.overlay.completion_items.get(i).cloned();
                    if let Some(label) = label {
                        self.insert_completion(&label);
                    }
                    Task::none()
                }
                LspOverlayMessage::CompletionConfirm => {
                    let label = self.overlay.selected_item().map(str::to_owned);
                    if let Some(label) = label {
                        self.insert_completion(&label);
                    }
                    Task::none()
                }
                LspOverlayMessage::CompletionClosed => {
                    self.overlay.clear_completions();
                    Task::none()
                }
                LspOverlayMessage::CompletionNavigateUp => {
                    self.overlay.navigate(-1);
                    Task::none()
                }
                LspOverlayMessage::CompletionNavigateDown => {
                    self.overlay.navigate(1);
                    Task::none()
                }
                // Hover messages: no hover server (completions come from the
                // engine, not LSP), so nothing to show.
                _ => Task::none(),
            },
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let menu_bar = self.menu_bar();
        let toolbar = self.toolbar();
        let debug_bar = if self.debug.stop.is_some() {
            self.debug_toolbar()
        } else {
            row![].into()
        };

        let mut panes: Vec<Element<Message>> = vec![self.editor_and_console()];
        if self.show_commands {
            panes.push(self.commands_column());
        }
        if self.show_debug_panel || self.debug.stop.is_some() {
            panes.push(self.debug_panel());
        }
        let main_area: Element<'_, Message> = row(panes).height(Fill).into();
        // With a menu open the first click anywhere below the bar belongs to
        // the menu: it closes. That is what v1's native menus did.
        let main_area = if self.open_menu.is_some() {
            mouse_area(main_area).on_press(Message::MenuClose).into()
        } else {
            main_area
        };

        column![menu_bar, toolbar, debug_bar, main_area, self.status_bar()]
            .height(Fill)
            .into()
    }

    fn subscription(&self) -> iced::Subscription<Message> {
        let poll = iced::time::every(Duration::from_millis(32)).map(|_| Message::PollEngine);
        // `event::listen` only yields events no widget captured, so these
        // shortcuts land where v1's accelerators did: the editor keeps its
        // own keys (arrows, Ctrl+C as copy), the console input keeps Up/Down
        // for history, and F-keys reach the app.
        let keys = iced::event::listen().filter_map(|event| {
            use iced::keyboard::{key::Named, Event as KeyEvent};
            if let iced::Event::Keyboard(KeyEvent::KeyPressed { key, modifiers, .. }) = event {
                let shift = modifiers.shift();
                match key {
                    iced::keyboard::Key::Named(Named::F1) => Some(Message::Help),
                    iced::keyboard::Key::Named(Named::F5) => Some(Message::GlobalF5),
                    iced::keyboard::Key::Named(Named::F8) => Some(Message::RunSelection),
                    iced::keyboard::Key::Named(Named::F9) => Some(Message::ToggleBreakpoint),
                    iced::keyboard::Key::Named(Named::F10) => Some(Message::DebugStepOver),
                    iced::keyboard::Key::Named(Named::F11) if shift => {
                        Some(Message::DebugStepOut)
                    }
                    iced::keyboard::Key::Named(Named::F11) => Some(Message::DebugStepInto),
                    iced::keyboard::Key::Named(Named::Escape) => Some(Message::MenuClose),
                    iced::keyboard::Key::Named(Named::ArrowUp) => Some(Message::ConsoleHistoryUp),
                    iced::keyboard::Key::Named(Named::ArrowDown) => {
                        Some(Message::ConsoleHistoryDown)
                    }
                    iced::keyboard::Key::Character(c)
                        if c.eq_ignore_ascii_case("r") && modifiers.control() && !shift =>
                    {
                        Some(Message::ConsoleSearchToggle)
                    }
                    _ => None,
                }
            } else {
                None
            }
        });
        iced::Subscription::batch(vec![poll, keys])
    }

    fn theme(&self) -> Theme {
        self.theme.clone()
    }

    // ─── Engine polling ──────────────────────────────────────────────────────

    fn poll_engine(&mut self) {
        // Spell check: re-run if text changed (hash comparison avoids per-tick work).
        self.run_spell_check();

        // Lock through a local Arc clone so the guard does not borrow self.
        let engine_slot = self.engine.clone();
        let mut guard = match engine_slot.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let eng = match guard.as_mut() {
            Some(e) => e,
            None => return,
        };

        // The engine offers the job-host fix once, before its first prompt. The window keeps it
        // until the user runs the command, copies it or dismisses it, so there is nothing to poll.
        if self.jobs_offer.is_none() {
            self.jobs_offer = eng.take_jobs_offer();
        }

        // One-time update check: after engine is ready and jobs offer is known,
        // ask the engine to query GitHub for the latest release.
        if !self.update_checked {
            if self.jobs_offer.is_some() || eng.update_check_pending().is_some() {
                // Engine is ready enough; fire the check.
                let _marker = eng.check_for_updates();
                self.update_checked = true;
            }
        }

        self.poll_completions(eng);

        // Drain output events.
        let events = eng.drain_events(200);
        for ev in events {
            match ev.kind {
                EventKind::CommandStarted => {
                    self.running = true;
                    self.status = "Running...".into();
                }
                EventKind::CommandFinished => {
                    self.running = false;
                    self.status = "Ready".into();
                }
                EventKind::Title => {}
                EventKind::InputRequested | EventKind::InputMasked => {
                    // The shell wants a line; the masked one is a password,
                    // so the input widget draws dots and the answer keeps out
                    // of the history (see ConsoleSubmitted).
                    self.masked = matches!(ev.kind, EventKind::InputMasked);
                    if !ev.text.is_empty() {
                        self.console_lines.push(ConsoleLine {
                            fg: ev.fg,
                            text: ev.text,
                        });
                    }
                }
                EventKind::Verification => {
                    // `name|reason` for a module that will not load: the
                    // Commands column hides its commands. Deliberately not
                    // echoed - a background scan should not paint a wall of
                    // red over the console.
                    let verdict = ev.text.trim().to_owned();
                    let (name, reason) = verdict.split_once('|').unwrap_or((verdict.as_str(), ""));
                    let (name, reason) = (name.trim(), reason.trim());
                    if !name.is_empty() {
                        self.cmds.note_broken(name, reason);
                    }
                }
                EventKind::Progress => {
                    // The engine renders each record as one overwrite line
                    // ("\r" + text); the UI keeps the newest as a live block
                    // above the input, and the Completed record (whitespace
                    // only) settles it into the stream as one dim line.
                    let flat: String = ev
                        .text
                        .chars()
                        .map(|c| if c == '\r' { ' ' } else { c })
                        .collect();
                    if flat.trim().is_empty() {
                        if let Some(done) = self.progress.take() {
                            self.console_lines.push(ConsoleLine {
                                fg: [0x76, 0x76, 0x76],
                                text: done,
                            });
                        }
                    } else {
                        self.progress = Some(flat.trim().to_string());
                    }
                }
                _ => {
                    // Check if this is an update check response (prefixed with our marker).
                    if let Some(marker) = eng.update_check_pending() {
                        let prefix = format!("{}{{", marker); // marker + JSON opening
                        if ev.text.starts_with(&prefix) {
                            // This is our update check response. Parse it.
                            eng.clear_update_check_pending();
                            if let Some(tag_name) = Self::parse_update_response(&ev.text, &marker) {
                                Self::handle_update_found(&mut self.console_lines, &tag_name);
                            }
                        } else {
                            self.console_lines.push(ConsoleLine {
                                fg: ev.fg,
                                text: ev.text,
                            });
                        }
                    } else {
                        self.console_lines.push(ConsoleLine {
                            fg: ev.fg,
                            text: ev.text,
                        });
                    }
                }
            }
        }

        // Drain debug stop/resume notifications.
        let dbg_events = eng.drain_debug_events(16);
        for dev in dbg_events {
            match dev {
                debug::DebugEvent::Stopped(info) => {
                    self.status = format!("Paused at line {}", info.line);
                    self.show_debug_panel = true;
                    self.debug.stop = Some(info);
                    // Request call stack and variables for the innermost frame.
                    eng.debug_request("k", "");
                    eng.debug_request("v", "0");
                }
                debug::DebugEvent::Resumed => {
                    self.debug.clear_stop();
                    // A Continue that finishes the script queues CommandFinished
                    // and Resumed for the same tick, and events drain first:
                    // claiming "Running..." after "Ready" strands the status bar.
                    if self.running {
                        self.status = "Running...".into();
                    }
                }
            }
        }

        // Drain debugger replies (breakpoints, call stack, variables, evaluate).
        let replies = eng.drain_debug(8);
        for reply in replies {
            match reply.kind {
                DebugKind::Breakpoints => {
                    let (points, errors) = debug::parse_breakpoints(&reply.payload);
                    self.debug.breakpoints = points;
                    self.debug.listed = true;
                    for e in errors {
                        self.debug.note = e;
                    }
                }
                DebugKind::CallStack => {
                    self.debug.frames = debug::parse_call_stack(&reply.payload);
                }
                DebugKind::Variables => {
                    self.debug.variables = debug::parse_variables(&reply.payload);
                }
                DebugKind::Evaluate => {
                    let rows = debug::parse_evaluate(&reply.payload);
                    for r in &rows {
                        self.debug.immediate.push(debug::immediate_line(r));
                    }
                }
                DebugKind::Error => {
                    self.debug.note = debug::error_text(&reply.payload);
                }
            }
        }

        // Commands column. The index is asked for once the column has been
        // opened - four thousand names cost the session a second, which
        // nobody should pay for a panel they never look at - and stays warm
        // after that. The store owns the retries and the back-off; this is
        // only the pump.
        self.cmds.tick();
        for reply in eng.drain_metadata(2) {
            self.cmds.apply(reply);
        }
        if (self.show_commands || self.cmds.is_listed()) && self.cmds.index_wanted() {
            if self.cmds.hard_refresh() {
                eng.reread_commands();
            } else {
                eng.read_commands();
            }
            self.cmds.note_index_requested();
        }
        if let Some(name) = &self.cmd_selected {
            if self.cmds.detail_wanted(name) {
                eng.read_command(name);
                self.cmds.note_detail_requested(name);
            }
        }

        drop(guard);

        if self.console_lines.len() > 10_000 {
            let excess = self.console_lines.len() - 8_000;
            self.console_lines.drain(..excess);
        }
    }

    /// Parses the update-check response from the engine. The response text is
    /// prefixed with our marker followed by `{}` and a JSON string (the GitHub tag_name).
    /// Returns the tag name without the marker, or None if parsing fails.
    fn parse_update_response(text: &str, marker: &str) -> Option<String> {
        let prefix = format!("{}", marker); // just the marker
        let json_start = text.find(&prefix)?;
        let json_str = &text[json_start + marker.len()..];
        // Engine outputs marker + "{}" + JSON_string, so json_str starts with "{}"
        // Skip the "{}" prefix and parse the remaining JSON string.
        if !json_str.starts_with("{}") {
            return None;
        }
        let json_str = &json_str[2..]; // skip "{}"
        // JSON string is quoted, so we need to unescape it.
        serde_json::from_str::<String>(json_str).ok()
    }

    /// Handles a successful update check: if the tag is newer than our version,
    /// push a single notice line to the console. Called on the UI thread.
    fn handle_update_found(console_lines: &mut Vec<ConsoleLine>, tag_name: &str) {
        use std::cmp::Ordering;
        let current = env!("CARGO_PKG_VERSION");
        // Compare semver-ish: split by dot, compare numerically.
        let cmp = current.split('.')
            .map(|s| s.parse::<u32>().unwrap_or(0))
            .collect::<Vec<_>>();
        let new = tag_name.trim_start_matches('v').split('.')
            .map(|s| s.parse::<u32>().unwrap_or(0))
            .collect::<Vec<_>>();
        let is_newer = cmp.iter().zip(new.iter())
            .find_map(|(a, b)| match a.cmp(b) {
                Ordering::Less => Some(true),
                Ordering::Greater => Some(false),
                Ordering::Equal => None,
            }).unwrap_or(false);
        if is_newer {
            console_lines.push(ConsoleLine {
                fg: [0xf9, 0xe2, 0xaf],
                text: format!("Update available: {} (current {}) — https://github.com/haplopeart/PS7_ISE/releases/latest", tag_name, current),
            });
        }
    }

    // ─── Files and tabs ───────────────────────────────────────────────────────

    /// The file Run Script dot-sources and F9 binds breakpoints to: the tab's
    /// own file while its buffer is unchanged since the save, a per-tab temp
    /// copy otherwise.
    fn run_path(&self) -> PathBuf {
        match &self.tabs[self.current].path {
            Some(p) if !self.tabs[self.current].is_dirty() => p.clone(),
            _ => temp_script_path(self.current),
        }
    }

    /// Removes tab `i`, always leaving at least one tab and a valid current.
    fn close_tab(&mut self, i: usize) -> Task<Message> {
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            self.tabs.push(Tab::new("", None));
        }
        self.current = self.current.min(self.tabs.len() - 1);
        self.on_tab_switch();
        Task::none()
    }

    fn on_tab_switch(&mut self) {
        self.overlay.clear_completions();
        self.last_completion_token.clear();
        self.completion_retry = 0;
    }

    /// Show `path` in a tab, focusing the existing tab if it is open already. True when the file is
    /// in a tab afterwards - which is what decides whether it belongs in the File menu's history: a
    /// name that could not be read should not become a row the user has to explain.
    fn open_path(&mut self, path: PathBuf) -> bool {
        if let Some(i) = self
            .tabs
            .iter()
            .position(|t| t.path.as_deref() == Some(path.as_path()))
        {
            self.current = i;
            self.on_tab_switch();
            return true;
        }
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                self.tabs.push(Tab::new(&text, Some(path.clone())));
                self.current = self.tabs.len() - 1;
                self.on_tab_switch();
                self.status = format!("Opened {}", path.display());
                true
            }
            Err(e) => {
                self.status = format!("Could not open {}: {e}", path.display());
                false
            }
        }
    }

    /// Write the current buffer to `path`. True when it is on disk, for the same reason.
    fn save_current(&mut self, path: &PathBuf) -> bool {
        let text = self.tab().editor.content();
        match std::fs::write(path, &text) {
            Ok(()) => {
                let tab = self.tab_mut();
                tab.path = Some(path.clone());
                tab.saved_hash = content_hash(&text);
                self.status = format!("Saved {}", path.display());
                true
            }
            Err(e) => {
                self.status = format!("Could not save {}: {e}", path.display());
                false
            }
        }
    }

    /// Add a script the user has just opened or saved to the File menu's history and write the list
    /// out. Deliberately not inside `open_path` and `save_current`: those are driven directly by
    /// tests, which have no business editing the developer's own settings file.
    fn note_path(&mut self, path: &Path) {
        settings::remember(&mut self.mru, path);
        if let Some(file) = &self.settings_file {
            settings::save(file, &self.mru);
        }
    }

    fn save_as(&self) -> Task<Message> {
        let name = self
            .tab()
            .path
            .as_ref()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "untitled.ps1".into());
        Task::perform(
            async move {
                rfd::AsyncFileDialog::new()
                    .add_filter("PowerShell scripts", &["ps1", "psm1", "psd1"])
                    .set_file_name(name)
                    .save_file()
                    .await
                    .map(|handle| handle.path().to_path_buf())
            },
            Message::DialogSaveAs,
        )
    }

    // ─── Completions ──────────────────────────────────────────────────────────

    /// The identifier-ish token ending at the caret (letters, digits, `-`, `_`).
    fn token_at_caret(&self) -> String {
        let (line, col) = self.tab().editor.cursor_position();
        let Some(line_text) = self.line_text(line) else {
            return String::new();
        };
        let mut tok = String::new();
        for c in line_text.chars().take(col).collect::<Vec<char>>().into_iter().rev() {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                tok.insert(0, c);
            } else {
                break;
            }
        }
        tok
    }

    fn line_text(&self, line: usize) -> Option<String> {
        self.tab()
            .editor
            .content()
            .lines()
            .nth(line)
            .map(str::to_owned)
    }

    /// Ask the engine's TabExpansion2 for completions when the token being
    /// typed looks like a PowerShell verb or parameter (`Get-`, `-Name`).
    /// An empty answer (the session was busy) is re-asked every ~500 ms
    /// while the caret keeps that token.
    /// shortcut: synchronous engine round-trip on the UI thread, same as v1;
    /// move to Task::perform if TabExpansion2 ever gets slow.
    fn poll_completions(&mut self, eng: &mut Engine) {
        let token = self.token_at_caret();
        if token == self.last_completion_token {
            if self.completion_retry == 0 {
                return;
            }
            self.completion_retry -= 1;
            if self.completion_retry > 0 {
                return;
            }
        } else {
            self.last_completion_token = token.clone();
            self.completion_retry = 0;
        }
        if !token.contains('-') {
            self.overlay.clear_completions();
            return;
        }
        let (line, col) = self.tab().editor.cursor_position();
        let Some(line_text) = self.line_text(line) else { return };
        let items = eng.completions(&line_text, col);
        if items.is_empty() {
            self.overlay.clear_completions();
            self.completion_retry = 15;
        } else if let Some(point) = self.tab().editor.cursor_screen_position() {
            self.overlay.set_completions(items, point);
        }
    }

    /// Replace the token at the caret with the chosen completion, as one
    /// undo step, then dismiss the popup.
    fn insert_completion(&mut self, label: &str) {
        let (line, col) = self.tab().editor.cursor_position();
        let Some(line_text) = self.line_text(line) else { return };
        let chars: Vec<char> = line_text.chars().collect();
        let mut start = (col as usize).min(chars.len());
        while start > 0
            && (chars[start - 1].is_alphanumeric()
                || chars[start - 1] == '-'
                || chars[start - 1] == '_')
        {
            start -= 1;
        }
        let edit = LspTextChange {
            range: LspRange {
                start: LspPosition { line: line as u32, character: start as u32 },
                end: LspPosition { line: line as u32, character: col as u32 },
            },
            text: label.to_owned(),
        };
        self.tab_mut().editor.apply_lsp_text_edits(&[edit]);
        self.overlay.clear_completions();
        // Re-arm the trigger with the inserted token so the popup does not
        // immediately reopen for the text we just placed.
        self.last_completion_token = self.token_at_caret();
        self.completion_retry = 0;
    }

    /// Ask the engine's TabExpansion2 for the token at the end of the command
    /// input. The picker opens when the token looks like a command (contains
    /// `-`, the same gate the editor's popup uses) and closes on any other
    /// input. Same synchronous round-trip as the editor popup.
    /// shortcut: no busy-retry like the editor's `completion_retry` - an empty
    /// answer (session busy) just leaves the picker closed until the token changes.
    fn picker_refresh(&mut self) {
        let token = input_token(&self.console_input);
        if token == self.picker_token {
            return;
        }
        self.picker_token = token.clone();
        self.picker_items.clear();
        self.picker_sel = 0;
        if !token.contains('-') {
            return;
        }
        let line = self.console_input.clone();
        let caret = line.chars().count();
        if let Ok(mut g) = self.engine.lock() {
            if let Some(eng) = g.as_mut() {
                self.picker_items = eng.completions(&line, caret);
            }
        }
    }

    /// Close the picker and re-arm its token so the text just placed by an
    /// insert does not immediately re-ask for the completion of itself.
    fn picker_close(&mut self) {
        self.picker_items.clear();
        self.picker_sel = 0;
        self.picker_token = input_token(&self.console_input);
    }

    // ─── Spell check ──────────────────────────────────────────────────────────

    fn run_spell_check(&mut self) {
        let text = self.tab().editor.content();
        // Only re-check when the content actually changed (hash comparison).
        let hash = content_hash(&text);
        if hash == self.tab().spell_hash {
            return;
        }
        self.tab_mut().spell_hash = hash;

        let diags = self.spell.check_script(&text);
        self.tab_mut().editor.set_diagnostics(diags);
    }

    // ─── UI sections ─────────────────────────────────────────────────────────

    /// The v1 menu bar. Each title is a `menu::MenuTitle`: the items hang off
    /// it as a floating dropdown, greyed and inert where v1 greyed them.
    fn menu_bar(&self) -> Element<'_, Message> {
        let table = self.menu_table();
        let mut bar_items: Vec<Element<'_, Message>> = Vec::new();
        for (m, (title, items)) in table.iter().enumerate() {
            bar_items.push(
                Element::new(
                    menu::menu_title(
                        title,
                        items
                            .iter()
                            .map(|(label, action)| (menu::label_of(label), action.clone()))
                            .collect(),
                        self.open_menu == Some(m),
                        Message::MenuToggle(m),
                        move |item| Message::MenuPick(m, item),
                    ),
                ),
            );
        }
        row(bar_items).spacing(2).padding([0, 6]).into()
    }

    /// One toolbar icon button with its tooltip. The glyph set tints itself
    /// for the active theme; the shield keeps Windows' own colours.
    fn icon_button<'a>(&self, glyph: &str, message: Message, tip: &'a str, enabled: bool) -> Element<'a, Message> {
        let tint = if self.dark_mode {
            iced::Color::from_rgb8(0xcd, 0xd6, 0xf4)
        } else {
            iced::Color::from_rgb8(0x4c, 0x4f, 0x5b)
        };
        let button = button(svg::<Theme>(icons::handle(glyph, Some(tint))).width(18).height(18))
            .width(32)
            .padding(5);
        let button = if enabled {
            button.on_press(message)
        } else {
            button
        };
        // A solid silver plate with black text: the theme-default tooltip was
        // light-on-transparent and illegible over the toolbar.
        tooltip(button, text(tip).size(12), tooltip::Position::Bottom)
            .gap(4)
            .padding(6)
            .style(|_theme| container::Style {
                text_color: Some(iced::Color::BLACK),
                background: Some(iced::Color::from_rgb8(0xC0, 0xC0, 0xC0).into()),
                border: iced::Border {
                    width: 1.0,
                    color: iced::Color::from_rgb8(0x60, 0x60, 0x60),
                    radius: 3.0.into(),
                },
                shadow: iced::Shadow::default(),
                snap: true,
            })
            .into()
    }

    fn toolbar(&self) -> Element<'_, Message> {
        let mut bar = row![
            self.icon_button(icons::NEW, Message::FileNew, "New Script", true),
            self.icon_button(icons::OPEN, Message::FileOpen, "Open Script", true),
            self.icon_button(icons::SAVE, Message::FileSave, "Save Script", true),
            self.icon_button(icons::RUN, Message::RunScript, "Run Script (F5)", true),
            self.icon_button(
                icons::RUN_SELECTION,
                Message::RunSelection,
                "Run Selection (F8)",
                true
            ),
            self.icon_button(
                icons::STOP,
                Message::StopExecution,
                "Stop Run",
                self.running
            ),
            self.icon_button(
                icons::BREAKPOINT,
                Message::ToggleBreakpoint,
                "Toggle Breakpoint (F9)",
                true
            ),
            self.icon_button(
                icons::PANEL,
                Message::ToggleDebugPanel,
                "Show/Hide Debugger Column",
                true
            ),
            self.icon_button(
                icons::COMMANDS,
                Message::CommandsToggled,
                "Show/Hide Commands Column",
                true
            ),
            self.icon_button(
                icons::SHIELD,
                Message::RunAsAdmin,
                "Run as Administrator",
                true
            ),
        ]
        .spacing(4)
        .padding([4, 8])
        .align_y(iced::Alignment::Center);

        bar = bar
            .push(space().width(Fill))
            .push(self.icon_button(
                if self.dark_mode { icons::SUN } else { icons::MOON },
                Message::ToggleTheme,
                "Switch light/dark mode",
                true,
            ));
        bar.into()
    }

    fn debug_toolbar(&self) -> Element<'_, Message> {
        row![
            text("  Paused — ").size(12),
            button("Continue").on_press(Message::DebugContinue),
            button("Step Into").on_press(Message::DebugStepInto),
            button("Step Over").on_press(Message::DebugStepOver),
            button("Step Out").on_press(Message::DebugStepOut),
        ]
        .spacing(6)
        .padding([2, 12])
        .align_y(iced::Alignment::Center)
        .into()
    }

    fn editor_and_console(&self) -> Element<'_, Message> {
        let mut parts: Vec<Element<'_, Message>> = vec![self.tab_bar()];
        let shared_slot = self.show_console || self.show_term;
        if self.show_script {
            parts.push(self.script_pane());
        }
        if shared_slot {
            if self.show_script {
                parts.push(container("").height(1).into());
            }
            if self.show_term {
                parts.push(self.term_switcher());
            }
            if self.term_active {
                parts.push(self.console_placeholder());
            } else if self.show_console {
                parts.push(self.console_pane());
            }
        }
        column(parts).height(Fill).into()
    }

    /// The Command/Console switcher: the two views share the pane's slot (the
    /// spike's tab placement, the owner's pick). Console is a labelled
    /// placeholder until the pseudoconsole probe lands.
    fn term_switcher(&self) -> Element<'_, Message> {
        let style = |active: bool| {
            if active {
                button::primary
            } else {
                button::text
            }
        };
        row![
            button(text("Command").size(12))
                .style(style(!self.term_active))
                .on_press(Message::TermSelected(false)),
            button(text("Console").size(12))
                .style(style(self.term_active))
                .on_press(Message::TermSelected(true)),
            space::horizontal(),
            text("Console is a placeholder - no pseudoconsole attached yet")
                .size(11)
                .style(|_| text::Style {
                    color: Some(iced::Color::from_rgb8(0x80, 0x80, 0x80)),
                }),
        ]
        .spacing(2)
        .align_y(iced::Alignment::Center)
        .padding([2, 4])
        .into()
    }

    /// The Console pane until a pseudoconsole is attached: the tab and the
    /// switcher are real, the surface says so. Whether a pseudoconsole can
    /// attach at all - to which console, with no `pwsh` in the payload - is
    /// the backend probe this pane waits for; until then it stays honest.
    fn console_placeholder(&self) -> Element<'_, Message> {
        let white = iced::Color::from_rgb8(0xcc, 0xcc, 0xcc);
        let dim = iced::Color::from_rgb8(0x76, 0x76, 0x76);
        let line = |t: &str, c: iced::Color| {
            text(t.to_string())
                .font(iced::Font::MONOSPACE)
                .size(13)
                .style(move |_| text::Style { color: Some(c) })
        };

        let body = column![
            line("Console", white),
            line("", white),
            line("Pseudoconsole not attached yet - this pane is a placeholder.", dim),
            line("The Command/Console switcher and the View toggles are functional;", dim),
            line("attaching a real terminal (ConPTY) is a separate probe.", dim),
        ]
        .spacing(1);

        container(body)
            .style(move |_| container::Style {
                text_color: Some(white),
                background: Some(iced::Color::from_rgb8(0x0c, 0x0c, 0x0c).into()),
                border: iced::Border {
                    width: 0.0,
                    color: iced::Color::TRANSPARENT,
                    radius: 0.0.into(),
                },
                shadow: iced::Shadow::default(),
                snap: true,
            })
            .padding([10, 12])
            .height(Length::FillPortion(60))
            .width(Fill)
            .into()
    }

    fn tab_bar(&self) -> Element<'_, Message> {
        let mut tabs = row![].spacing(2).align_y(iced::Alignment::Center);
        for (i, tab) in self.tabs.iter().enumerate() {
            let style = if i == self.current {
                button::primary
            } else {
                button::text
            };
            tabs = tabs.push(
                row![
                    button(text(tab.title()).size(12))
                        .style(style)
                        .on_press(Message::TabSelected(i)),
                    button(text("\u{d7}").size(11))
                        .style(button::text)
                        .on_press(Message::TabClose(i)),
                ]
                .spacing(1),
            );
        }
        tabs.push(button(text("+").size(13)).style(button::text).on_press(Message::FileNew))
            .into()
    }

    fn script_pane(&self) -> Element<'_, Message> {
        let editor = self.tab().editor.view().map(Message::EditorEvent);
        let overlay = view_lsp_overlay(
            &self.overlay,
            &self.tab().editor,
            &self.theme,
            14.0,
            20.0,
            Message::Overlay,
        );
        container(stack![editor, overlay])
            .height(Length::FillPortion(40))
            .into()
    }

    fn console_pane(&self) -> Element<'_, Message> {
        let dark = self.dark_mode;
        let mut lines: Vec<Element<Message>> = self
            .console_lines
            .iter()
            .map(|line| {
                // Engine colours are chosen for the dark pane; on light they
                // are mapped to solid readable tones.
                let color = pane_color(line.fg, dark);
                text(&line.text)
                    .size(13)
                    .style(move |_| text::Style { color: Some(color) })
                    .into()
            })
            .collect();

        // The live Write-Progress block: the newest progress line, replaced in
        // place while the command runs, settled into the stream above as one
        // dim line when the record completes (see poll_engine).
        if let Some(prog) = &self.progress {
            let yellow = pane_color([0xdc, 0xaa, 0x5f], dark);
            lines.push(
                text(prog.clone())
                    .font(iced::Font::MONOSPACE)
                    .size(12)
                    .style(move |_| text::Style { color: Some(yellow) })
                    .into(),
            );
        }

        let output = scrollable(column(lines).spacing(0)).id(CONSOLE_OUTPUT).height(Fill);

        let mut input = text_input("Type a command...", &self.console_input)
            .on_input(Message::ConsoleInputChanged)
            .on_submit(Message::ConsoleSubmitted)
            .size(13)
            .padding(4);
        if self.masked {
            // A password asked for by the shell (Read-Host -AsSecureString):
            // dots on screen, stars in the transcript, never in the history.
            input = input.secure(true);
        }
        let input_row = row![text("PS> "), input]
            .spacing(4)
            .align_y(iced::Alignment::Center);

        // The engine's offer to enable background jobs: this folder cannot start a second
        // PowerShell, and here is what to do about it. Run it, or copy it for a terminal that has
        // the permissions the folder needs - an installed copy under `C:\Program Files`,
        // `/opt/ps7ise`, or an AppImage's read-only mount is not writable by this process.
        // Dismissing it lasts until the next start, because the state is re-derived from the folder
        // rather than stored.
        let offer: Option<Element<Message>> = self.jobs_offer.as_ref().map(|offer| {
            let dark = self.dark_mode;
            let mut actions = row![].spacing(6);
            if offer.can_run {
                actions = actions.push(
                    button("Run enable-jobs")
                        .on_press(Message::JobsEnable)
                        .padding([2, 8]),
                );
            }
            if !offer.command.is_empty() {
                actions = actions.push(
                    button("Copy command")
                        .on_press(Message::JobsCopy)
                        .padding([2, 8]),
                );
            }
            actions = actions.push(
                button("Dismiss")
                    .on_press(Message::JobsDismiss)
                    .padding([2, 8]),
            );
            container(
                column![
                    text(offer.notice.clone())
                        .size(12)
                        .wrapping(text::Wrapping::Word)
                        .style(move |_| text::Style {
                            color: Some(pane_color([0xdc, 0xaa, 0x5f], dark)),
                        }),
                    actions
                ]
                .spacing(3),
            )
            .padding([3, 6])
            .into()
        });

        // The completion picker: the engine's own TabExpansion2 answers for
        // the token at the end of the input. Up/Down move, Enter inserts,
        // Esc closes - the mock's behaviour on real data.
        let picker: Option<Element<Message>> = (!self.picker_items.is_empty()).then(|| {
            let dim = iced::Color::from_rgb8(0x76, 0x76, 0x76);
            let items: Vec<Element<Message>> = self
                .picker_items
                .iter()
                .enumerate()
                .map(|(i, name)| {
                    let selected = i == self.picker_sel;
                    let marker = if selected { "\u{25b8} " } else { "  " };
                    let color = if selected {
                        iced::Color::WHITE
                    } else {
                        iced::Color::from_rgb8(0xcc, 0xcc, 0xcc)
                    };
                    text(format!("{marker}{name}"))
                        .font(iced::Font::MONOSPACE)
                        .size(12)
                        .style(move |_| text::Style { color: Some(color) })
                        .into()
                })
                .collect();
            container(
                column![
                    text(format!(
                        "TabExpansion2 - token: {}",
                        input_token(&self.console_input)
                    ))
                    .size(11)
                    .style(move |_| text::Style { color: Some(dim) }),
                    column(items).spacing(1),
                    text("Up/Down move, Enter inserts, Esc closes")
                        .size(11)
                        .style(move |_| text::Style { color: Some(dim) }),
                ]
                .spacing(3),
            )
            .style(|_| container::Style {
                text_color: Some(iced::Color::WHITE),
                background: Some(iced::Color::from_rgb8(0x1e, 0x1e, 0x1e).into()),
                border: iced::Border {
                    width: 1.0,
                    color: iced::Color::from_rgb8(0x3b, 0x78, 0xff),
                    radius: 3.0.into(),
                },
                shadow: iced::Shadow::default(),
                snap: true,
            })
            .padding([5, 8])
            .into()
        });

        // Ctrl+R reverse search over the command history: the query is typed
        // into the input itself, the newest match shows here, Enter accepts,
        // Esc restores the draft.
        let search_row: Option<Element<Message>> = self.searching.then(|| {
            let blue = iced::Color::from_rgb8(0x61, 0xaf, 0xef);
            let white = iced::Color::from_rgb8(0xcc, 0xcc, 0xcc);
            let dim = iced::Color::from_rgb8(0x76, 0x76, 0x76);
            let mut r = row![
                text("(reverse-i-search)")
                    .size(12)
                    .style(move |_| text::Style { color: Some(blue) }),
                text(format!("`{}': ", self.console_input))
                    .size(13)
                    .style(move |_| text::Style { color: Some(white) }),
            ];
            let hint = match &self.search_match {
                Some(m) => text(m.clone())
                    .size(12)
                    .style(move |_| text::Style { color: Some(dim) }),
                None => text("(no match)".to_string())
                    .size(12)
                    .style(move |_| text::Style { color: Some(dim) }),
            };
            r = r
                .push(hint)
                .push(space::horizontal())
                .push(
                    text("Enter accepts, Esc cancels".to_string())
                        .size(11)
                        .style(move |_| text::Style { color: Some(dim) }),
                );
            r.spacing(6).align_y(iced::Alignment::Center).into()
        });

        let mut parts: Vec<Element<Message>> = vec![output.into()];
        parts.extend(offer);
        parts.extend(picker);
        parts.extend(search_row);
        parts.push(input_row.into());

        let pane = container(column(parts).spacing(2))
            .height(Length::FillPortion(60))
            .padding([4, 8]);

        // v1's right-click: nothing to do about left-clicks (the pane keeps
        // its own caret handling), a right-click pastes into the prompt.
        mouse_area(pane).on_right_press(Message::ConsoleRightPaste).into()
    }

    /// The v1 Commands column: every command the session can see, filtered
    /// by module and name, with the selected command's syntax, its
    /// parameters, and Insert/Run against the script pane and console.
    fn commands_column(&self) -> Element<'_, Message> {
        let find = text_input("Find command...", &self.cmd_find)
            .on_input(Message::CmdFindChanged)
            .size(12)
            .padding(4);

        let dark = self.dark_mode;
        let heading = |label: &'static str| {
            text(label).size(13).style(move |_| text::Style {
                color: Some(pane_color([0x89, 0xb4, 0xfa], dark)),
            })
        };

        // Module dropdown: "All modules" plus the store's modules, minus the
        // ones the verifier said will not load (their commands are hidden).
        let broken = self.cmds.broken();
        let mut options: Vec<String> = vec!["All modules".to_string()];
        options.extend(
            self.cmds
                .modules()
                .iter()
                .filter(|m| !broken.contains_key(m.as_str()))
                .cloned(),
        );
        let selected: Option<String> = match self.cmd_module {
            Some(i) => self.cmds.modules().get(i).cloned(),
            None => None,
        };
        let module_filter: Option<&str> = selected.as_deref();
        let module_pick = pick_list(options, selected.clone(), |name| {
            Message::CmdModulePicked(name)
        })
        .text_size(12)
        .padding(3);

        let rows = self.cmds.visible(module_filter, &self.cmd_find);
        let list: Vec<Element<Message>> = rows
            .iter()
            .map(|&i| {
                let entry = &self.cmds.entries()[i];
                let is_sel = self.cmd_selected.as_deref() == Some(entry.name.as_str());
                button(text(entry.name.as_str()).size(11))
                    .style(if is_sel {
                        button::primary
                    } else {
                        button::text
                    })
                    .on_press(Message::CmdRowClicked(entry.name.clone()))
                    .into()
            })
            .collect();

        // Detail of the selection.
        let mut detail_parts: Vec<Element<Message>> = Vec::new();
        match self.cmd_selected.as_deref() {
            None => detail_parts.push(
                text("Select a command to see its syntax.")
                    .size(11)
                    .style(move |_| text::Style {
                        color: Some(pane_color([0x6c, 0x70, 0x86], dark)),
                    })
                    .into(),
            ),
            Some(name) => {
                if self.cmds.is_listed() && self.cmds.detail(name).is_none() {
                    let what = if self.cmds.detail_abandoned(name) {
                        "No description available."
                    } else {
                        "Reading..."
                    };
                    detail_parts.push(text(what).size(11).into());
                }
                if let Some(d) = self.cmds.detail(name) {
                    if !d.synopsis.is_empty() {
                        detail_parts.push(
                            text(d.synopsis.clone())
                                .size(11)
                                .wrapping(iced::widget::text::Wrapping::Word)
                                .into(),
                        );
                    }
                    detail_parts.push(
                        text(d.syntax.clone())
                            .size(11)
                            .wrapping(iced::widget::text::Wrapping::Word)
                            .style(move |_| text::Style {
                                color: Some(pane_color([0xf9, 0xe2, 0xaf], dark)),
                            })
                            .into(),
                    );
                    for p in d.parameters.iter().filter(|p| !p.is_common) {
                        let mut row_text = format!("  -{} {}", p.name, p.type_name);
                        if p.mandatory {
                            row_text.push_str(" (mandatory)");
                        }
                        detail_parts.push(
                            text(row_text)
                                .size(11)
                                .style(move |_| text::Style {
                                    color: Some(pane_color([0xa6, 0xe3, 0xa1], dark)),
                                })
                                .into(),
                        );
                    }
                }
            }
        }

        let buttons = row![
            button(text("Insert at caret").size(11)).on_press_maybe(
                self.cmd_selected.clone().map(|_| Message::CmdInsert),
            ),
            button(text("Run").size(11))
                .on_press_maybe(self.cmd_selected.clone().map(|_| Message::CmdRun)),
            button(text("Refresh").size(11)).on_press(Message::CmdRefresh),
        ]
        .spacing(4);

        let error_note: Element<Message> = match self.cmds.error() {
            Some(e) => {
                let e = e.to_owned();
                text(e)
                    .size(11)
                    .style(move |_| text::Style {
                        color: Some(pane_color([0xf3, 0x8b, 0xa8], dark)),
                    })
                    .into()
            }
            None => text("").into(),
        };

        column![
            heading("Commands"),
            find,
            module_pick,
            scrollable(column(list).spacing(0)).height(Length::FillPortion(3)),
            buttons,
            heading("Syntax"),
            scrollable(column(detail_parts).spacing(1)).height(Length::FillPortion(2)),
            error_note,
        ]
        .spacing(4)
        .width(Length::Fixed(280.0))
        .padding(8)
        .into()
    }

    fn debug_panel(&self) -> Element<'_, Message> {
        let dark = self.dark_mode;
        let mut panel_parts: Vec<Element<Message>> = Vec::new();

        // Call Stack
        panel_parts.push(
            text("Call Stack")
                .size(13)
                .style(move |_| text::Style {
                    color: Some(pane_color([0x89, 0xb4, 0xfa], dark)),
                })
                .into(),
        );

        if self.debug.frames.is_empty() {
            panel_parts.push(
                text("  (not stopped)")
                    .size(11)
                    .style(move |_| text::Style {
                        color: Some(pane_color([0x6c, 0x70, 0x86], dark)),
                    })
                    .into(),
            );
        } else {
            for (i, frame) in self.debug.frames.iter().enumerate() {
                let marker = if i == self.debug.frame { "> " } else { "  " };
                let label = format!("{}{} at line {}", marker, frame.function, frame.line);
                let is_current = i == self.debug.frame;
                panel_parts.push(
                    button(
                        text(label).size(11).style(move |_| text::Style {
                            color: Some(if is_current {
                                pane_color([0xf9, 0xe2, 0xaf], dark)
                            } else {
                                pane_color([0xba, 0xc2, 0xfe], dark)
                            }),
                        }),
                    )
                    .style(button::text)
                    .on_press(Message::DebugFrameClicked(i))
                    .into(),
                );
            }
        }

        panel_parts.push(text("").size(8).into());

        // Variables
        panel_parts.push(
            text("Variables")
                .size(13)
                .style(move |_| text::Style {
                    color: Some(pane_color([0x89, 0xb4, 0xfa], dark)),
                })
                .into(),
        );

        if self.debug.variables.is_empty() {
            panel_parts.push(
                text("  (no variables)")
                    .size(11)
                    .style(move |_| text::Style {
                        color: Some(pane_color([0x6c, 0x70, 0x86], dark)),
                    })
                    .into(),
            );
        } else {
            for vrow in &self.debug.variables {
                match vrow {
                    VariableRow::Var(var) => {
                        let label =
                            format!("  {} : {} = {}", var.name, var.type_name, var.value);
                        panel_parts.push(
                            text(label)
                                .size(11)
                                .style(move |_| text::Style {
                                    color: Some(pane_color([0xa6, 0xe3, 0xa1], dark)),
                                })
                                .into(),
                        );
                    }
                    VariableRow::Note { error, text: t } => {
                        let is_err = *error;
                        panel_parts.push(
                            text(format!("  {t}"))
                                .size(11)
                                .style(move |_| text::Style {
                                    color: Some(if is_err {
                                        pane_color([0xf3, 0x8b, 0xa8], dark)
                                    } else {
                                        pane_color([0x6c, 0x70, 0x86], dark)
                                    }),
                                })
                                .into(),
                        );
                    }
                }
            }
        }

        panel_parts.push(text("").size(8).into());

        // Breakpoints
        panel_parts.push(
            text("Breakpoints")
                .size(13)
                .style(move |_| text::Style {
                    color: Some(pane_color([0x89, 0xb4, 0xfa], dark)),
                })
                .into(),
        );

        if self.debug.breakpoints.is_empty() {
            panel_parts.push(
                text("  (none set)")
                    .size(11)
                    .style(move |_| text::Style {
                        color: Some(pane_color([0x6c, 0x70, 0x86], dark)),
                    })
                    .into(),
            );
        } else {
            for bp in &self.debug.breakpoints {
                let state = if bp.enabled { "*" } else { "o" };
                let label = format!("  {state} line {} (hits: {})", bp.line, bp.hits);
                panel_parts.push(
                    text(label)
                        .size(11)
                        .style(move |_| text::Style {
                            color: Some(pane_color([0xf3, 0x8b, 0xa8], dark)),
                        })
                        .into(),
                );
            }
        }

        panel_parts.push(text("").size(8).into());

        // Immediate window
        panel_parts.push(
            text("Immediate")
                .size(13)
                .style(move |_| text::Style {
                    color: Some(pane_color([0x89, 0xb4, 0xfa], dark)),
                })
                .into(),
        );

        let imm_content: Vec<Element<Message>> = self
            .debug
            .immediate
            .iter()
            .map(|line| {
                text(line)
                    .size(11)
                    .style(move |_| text::Style {
                        color: Some(pane_color([0xcd, 0xd6, 0xf4], dark)),
                    })
                    .into()
            })
            .collect();
        panel_parts.push(
            scrollable(column(imm_content).spacing(0))
                .id(IMMEDIATE_OUTPUT)
                .height(Length::FillPortion(1))
                .into(),
        );

        // Evaluate input
        let eval_input = text_input("expression...", &self.immediate_input)
            .on_input(Message::DebugInputChanged)
            .on_submit(Message::DebugEvaluate)
            .size(11)
            .padding(3);
        panel_parts.push(eval_input.into());

        container(scrollable(column(panel_parts).spacing(2)).id(DEBUG_PANEL).height(Fill))
            .width(Length::Fixed(320.0))
            .padding(8)
            .into()
    }

    fn status_bar(&self) -> Element<'_, Message> {
        let (line, col) = self.tab().editor.cursor_position();
        let pos = format!("Ln {}, Col {}", line + 1, col + 1);
        let syntax = self.tab().editor.syntax_name();
        let file = self.tab().title();
        let bp_count = self.debug.breakpoints.len();
        let bp_text = format!("{bp_count} breakpoint{}{}",
            if bp_count == 1 { "" } else { "s" },
            if self.debug.stop.is_some() { " [paused]" } else { "" },
        );
        row![
            text(&self.status).size(12),
            text(file).size(12),
            space().width(Fill),
            text(bp_text).size(12),
            text(syntax).size(12),
            text(pos).size(12),
        ]
        .spacing(16)
        .padding([2, 12])
        .into()
    }
}

// ─── Engine startup ──────────────────────────────────────────────────────────

async fn start_engine() -> Result<Engine, String> {
    let exe_dir = std::env::current_exe()
        .map(|p| {
            p.parent()
                .unwrap_or(std::path::Path::new("."))
                .to_path_buf()
        })
        .unwrap_or_else(|_| PathBuf::from("."));

    let mut engine = Engine::load(&exe_dir)?;
    engine.start()?;
    Ok(engine)
}

// ─── Shell services ──────────────────────────────────────────────────────────

/// Relaunches this process elevated, which is what DISM and `MpCmdRun.exe`
/// need and what the shield on a toolbar button means. The UAC prompt is
/// Windows' own: `ShellExecuteW` with the `runas` verb is the call Explorer
/// makes when you click "Run as administrator". A declined prompt is not a
/// reason to throw away the script someone has open, so the instance only
/// closes once the new one is on its way. Gives back the status line.
#[cfg(windows)]
fn run_as_admin() -> String {
    /// The shell reports failure as a small positive number; anything above 32 is a handle.
    const SHELL_SUCCESS: isize = 32;
    /// `SE_ERR_ACCESSDENIED`, which is what a dismissed prompt returns.
    const DECLINED: isize = 5;

    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return format!("Could not locate this executable: {e}"),
    };

    // The new instance is asked to open the same scripts this one was started
    // with. Each argument is quoted as the shell wants it, or a path with a
    // space in it becomes two.
    let params: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| format!("\"{}\"", arg.to_string_lossy().replace('"', "\\\"")))
        .collect();

    let result = shell_exec("runas", &exe.display().to_string(), &params.join(" "));
    if result > SHELL_SUCCESS {
        "Started as Administrator".into()
    } else if result == DECLINED {
        "Elevation was declined; running without Administrator rights".into()
    } else {
        format!("Could not request elevation (shell error {result})")
    }
}

#[cfg(not(windows))]
fn run_as_admin() -> String {
    "Elevation is a Windows feature; this build runs without it".into()
}

/// The Open dialog on its own thread: a synchronous rfd call inside update()
/// blocks the winit event thread, which stops the window painting and makes
/// Windows report the app as Not Responding for as long as the dialog is up.
fn dialog_open() -> Task<Message> {
    Task::perform(
        async move {
            rfd::AsyncFileDialog::new()
                .add_filter("PowerShell scripts", &["ps1", "psm1", "psd1"])
                .pick_file()
                .await
                .map(|handle| handle.path().to_path_buf())
        },
        Message::DialogOpened,
    )
}

/// Opens a URL in the user's browser (the F1 Help menu).
fn open_url(url: &str) {
    #[cfg(windows)]
    let ok = shell_exec("open", url, "") > SHELL_SUCCESS_THRESHOLD;
    #[cfg(windows)]
    const SHELL_SUCCESS_THRESHOLD: isize = 32;
    #[cfg(not(windows))]
    let ok = std::process::Command::new("xdg-open")
        .arg(url)
        .spawn()
        .is_ok();
    let _ = ok;
}

/// `ShellExecuteW` without pulling in a windows crate for two calls. Returns
/// a window handle as a number on success and one of the `SE_ERR_*` codes
/// below 32 on failure, exactly as the shell defines it.
#[cfg(windows)]
fn shell_exec(verb: &str, target: &str, parameters: &str) -> isize {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut core::ffi::c_void,
            verb: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show_command: i32,
        ) -> isize;
    }
    let wide = |s: &str| -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    };
    let verb = wide(verb);
    let target = wide(target);
    let parameters_w = wide(parameters);
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            if parameters.is_empty() {
                std::ptr::null()
            } else {
                parameters_w.as_ptr()
            },
            std::ptr::null(),
            1, // SW_SHOWNORMAL
        )
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use debug::Breakpoint;
    use std::time::Instant;

    #[test]
    fn powershell_syntax_resolves_to_the_actual_grammar() {
        // Requirement 2: syntax highlighting must resolve to PowerShell, not plain text.
        let editor = CodeEditor::new("Get-Process | Where-Object CPU -gt 100", "ps1");
        let name = editor.syntax_name();
        assert_eq!(
            name, "PowerShell",
            "CodeEditor::new(_, \"ps1\") must resolve to the PowerShell grammar, got: {name}"
        );
    }

    #[test]
    fn syntax_name_is_not_plain_text_fallback() {
        let editor = CodeEditor::new("Write-Host 'hello'", "ps1");
        assert_ne!(
            editor.syntax_name(),
            "Plain Text",
            "The two-face/syntect bundle must include PowerShell syntax"
        );
    }

    #[test]
    fn replace_flow_swaps_the_match_in_the_buffer() {
        // Requirement 4: Replace must rewrite the matched text. Drives the same
        // messages the search-bar widget sends (Ctrl+F opened it in the live app).
        let sample = "# Welcome to PowerShell 7 ISE v2\nWrite-Host 'x'\n";
        let mut editor = CodeEditor::new(sample, "ps1");
        let _ = editor.update(&EditorMessage::OpenSearchReplace);
        let _ = editor.update(&EditorMessage::SearchQueryChanged("Welcome".into()));
        let _ = editor.update(&EditorMessage::ReplaceQueryChanged("Hello".into()));
        let _ = editor.update(&EditorMessage::ReplaceNext);
        let content = editor.content();
        assert!(
            content.contains("# Hello to PowerShell 7 ISE v2"),
            "ReplaceNext must swap the match, buffer: {content:?}"
        );
        assert!(
            !content.contains("Welcome"),
            "the replaced text must be gone, buffer: {content:?}"
        );
    }

    /// The completion tests position the caret in a known buffer; the startup
    /// tab itself is deliberately blank.
    const SAMPLE: &str = "# Welcome to PowerShell 7 ISE v2\n# Ctrl+F to find, Ctrl+H to replace, Run Script to execute\n# Toggle Breakpoint puts a breakpoint on the current line\n\nfunction Get-Sum {\n    param([int]$A, [int]$B)\n    $result = $A + $B\n    return $result\n}\n\n$x = Get-Sum -A 3 -B 4\nWrite-Host \"The answer is $x\"\n";

    #[test]
    fn completion_replaces_the_token_at_the_caret() {
        // Requirement 6: choosing a completion must replace the whole token typed
        // at the caret and re-arm the trigger with the inserted text.
        let (mut app, _) = App::new();
        app.tab_mut().editor.reset(SAMPLE);
        // "$x = Get-Sum -A 3 -B 4" is line index 10 of the sample.
        let _ = app.tab_mut().editor.set_cursor(10, 12); // just past "Get-Sum"
        app.insert_completion("Get-Max");
        let content = app.tab().editor.content();
        assert!(
            content.contains("$x = Get-Max -A 3 -B 4"),
            "completion must replace the whole token, buffer: {content:?}"
        );
        assert_eq!(app.last_completion_token, "Get-Max");
    }

    #[test]
    fn completion_trigger_fires_on_verb_and_parameter_tokens() {
        // poll_completions requests only when the token at the caret contains
        // '-' (a verb prefix like Get- or a parameter like -A).
        let (mut app, _) = App::new();
        app.tab_mut().editor.reset(SAMPLE);
        let _ = app.tab_mut().editor.set_cursor(10, 12); // after "Get-Sum"
        assert_eq!(app.token_at_caret(), "Get-Sum");
        let _ = app.tab_mut().editor.set_cursor(10, 15); // just past "-A"
        assert_eq!(app.token_at_caret(), "-A");
        let _ = app.tab_mut().editor.set_cursor(0, 1); // just past the comment's '#'
        assert_eq!(app.token_at_caret(), "");
    }

    fn test_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ps7ise-test-{}-{name}", std::process::id()))
    }

    /// One insertion edit, as completion insertion and the tests use them.
    fn insert_at_start(text: &str) -> LspTextChange {
        LspTextChange {
            range: LspRange {
                start: LspPosition { line: 0, character: 0 },
                end: LspPosition { line: 0, character: 0 },
            },
            text: text.into(),
        }
    }

    #[test]
    fn about_returns_a_task_without_blocking_the_update_loop() {
        // The v2.1.0 About handler called rfd's synchronous show() inline,
        // which runs a modal on the update thread and never returns until a
        // user dismisses it: in an automated run that is a permanent freeze
        // ("Not Responding"). The fix schedules the dialog as a Task, so
        // update returns at once. Against the old code this test hangs.
        let (mut app, _) = App::new();
        let started = Instant::now();
        let _task = app.update(Message::About);
        assert!(
            started.elapsed() < std::time::Duration::from_millis(200),
            "update must not block on the dialog, took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn closing_a_dirty_tab_defers_to_the_dialog_answer() {
        // Same class of bug: the "discard changes?" prompt used a synchronous
        // modal. update must return at once and leave the tab open until the
        // answer arrives as DialogCloseTab.
        let (mut app, _) = App::new();
        app.tab_mut()
            .editor
            .apply_lsp_text_edits(&[insert_at_start("dirty\n")]);
        let started = Instant::now();
        let _task = app.update(Message::TabClose(0));
        assert!(
            started.elapsed() < std::time::Duration::from_millis(200),
            "update must not block on the confirm dialog, took {:?}",
            started.elapsed()
        );
        assert!(app.tab().is_dirty(), "the tab is not closed before the answer");
        // "No" leaves everything untouched...
        let _ = app.update(Message::DialogCloseTab(0, false));
        assert!(app.tab().is_dirty(), "declining keeps the unsaved tab");
        // ...and "Yes" closes it.
        let _ = app.update(Message::DialogCloseTab(0, true));
        assert!(
            !app.tab().is_dirty(),
            "confirming closes the tab and leaves a clean one"
        );
    }

    #[test]
    fn open_path_loads_a_file_and_reopening_focuses_the_same_tab() {
        let (mut app, _) = App::new();
        let path = test_path("open.ps1");
        std::fs::write(&path, "Write-Host open\n").unwrap();

        app.open_path(path.clone());
        assert_eq!(app.tabs.len(), 2, "the file opens as a new tab");
        assert_eq!(app.tab().editor.content(), "Write-Host open\n");
        assert_eq!(app.tab().path.as_deref(), Some(path.as_path()));
        assert!(!app.tab().is_dirty(), "a freshly read file is clean");

        let _ = app.update(Message::TabSelected(0));
        app.open_path(path.clone());
        assert_eq!(app.tabs.len(), 2, "the open file must not duplicate");
        assert_eq!(app.current, 1, "reopening focuses the existing tab");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn the_file_menu_offers_the_last_five_scripts_and_opens_the_one_you_click() {
        let (mut app, _) = App::new();
        // The app writes its history to this file rather than to %APPDATA%, which is why the path is
        // a field on App and not a call at each use.
        let settings = test_path("mru-settings.xml");
        app.settings_file = Some(settings.clone());
        app.mru.clear();

        let mut paths = Vec::new();
        for i in 0..6 {
            let path = test_path(&format!("mru{i}.ps1"));
            std::fs::write(&path, "# one\n").unwrap();
            app.note_path(&path);
            paths.push(path);
        }

        let rows: Vec<String> = app.menu_table()[0]
            .1
            .iter()
            .filter_map(|(_, action)| match action {
                Some(Message::MruOpen(path)) => Some(path.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(rows.len(), settings::LIMIT, "five rows, no more");
        assert_eq!(rows[0], paths[5].to_str().unwrap(), "newest first");

        let _ = app.update(Message::MruOpen(
            paths[2].to_string_lossy().into_owned(),
        ));
        assert_eq!(app.tab().path.as_deref(), Some(paths[2].as_path()));
        assert_eq!(
            settings::load(&settings)[0],
            paths[2].to_str().unwrap(),
            "the row that was clicked is the newest when the menu is next built"
        );

        for path in paths {
            std::fs::remove_file(path).ok();
        }
        std::fs::remove_file(&settings).ok();
    }

    #[test]
    fn save_writes_the_buffer_and_clears_the_dirty_flag() {
        let (mut app, _) = App::new();
        let path = test_path("save.ps1");
        app.tab_mut().editor.apply_lsp_text_edits(&[insert_at_start("# saved\n")]);
        assert!(app.tab().is_dirty());

        app.save_current(&path);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            app.tab().editor.content()
        );
        assert!(!app.tab().is_dirty());
        assert_eq!(app.tab().path.as_deref(), Some(path.as_path()));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn run_path_uses_the_saved_file_only_while_the_buffer_is_clean() {
        let (mut app, _) = App::new();
        assert_eq!(app.run_path(), temp_script_path(0), "unsaved buffer -> temp copy");

        app.tab_mut().path = Some(PathBuf::from("demo.ps1"));
        assert_eq!(app.run_path(), PathBuf::from("demo.ps1"), "clean file -> itself");

        app.tab_mut().editor.apply_lsp_text_edits(&[insert_at_start("#x")]);
        assert_eq!(
            app.run_path(),
            temp_script_path(0),
            "edited buffer must never overwrite the user's file"
        );
    }

    #[test]
    fn closing_the_last_tab_leaves_a_fresh_untitled_one() {
        // The startup sample tab is clean, so TabClose answers without the
        // discard dialog (a dirty tab's dialog is a human decision by design).
        let (mut app, _) = App::new();
        let _ = app.update(Message::TabClose(0));
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tab().editor.content(), "");
        assert!(app.tab().path.is_none());
    }

    /// One `d` answer's payload, in the wire format `commands.rs` reads:
    /// a C row (command) then P rows (parameters), each field-separated.
    fn detail_payload(name: &str) -> String {
        let f = "\u{1f}";
        let p = "\u{1d}";
        let r = "\u{1e}";
        let c = format!("C{f}{name}{f}TestModule{f}Does a thing.{f}Get-{name} [-Path] <String>");
        let path = format!("P{p}Path{p}String{p}1{p}0{p}0{p}0{p}The path");
        let force = format!("P{p}Force{p}SwitchParameter{p}0{p}-1{p}1{p}0{p}No prompt");
        let verbose = format!("P{p}Verbose{p}SwitchParameter{p}0{p}-1{p}1{p}1{p}Common");
        format!("{c}{r}{path}{r}{force}{r}{verbose}")
    }

    #[test]
    #[ignore = "needs the published engine in dist/ and takes ~30 s to start PowerShell"]
    fn engine_tabexpansion_answers_verb_completions() {
        // Data side of the completion popup: the engine's TabExpansion2 must
        // extend a verb prefix, exactly what poll_completions feeds to the
        // overlay.
        let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        dir.push("dist");
        let mut eng = Engine::load(&dir).expect("engine loads");
        eng.start().expect("engine starts");

        // Let the profile finish: GetCompletions answers empty without waiting
        // while the session is busy (Session.cs TryEnter(0)), which is also why
        // the UI re-asks on every keystroke. Park on a trivial command first.
        eng.execute("Write-Host __ise_ready__");
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut parked = false;
        while Instant::now() < deadline && !parked {
            parked = eng
                .drain_events(64)
                .iter()
                .any(|ev| matches!(ev.kind, EventKind::CommandFinished));
            if !parked {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        assert!(parked, "engine must park at the prompt before completing");

        let mut items = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(15);
        while items.is_empty() && Instant::now() < deadline {
            items = eng.completions("Get-Pro", 7);
            if items.is_empty() {
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        assert!(
            items.iter().any(|i| i.starts_with("Get-Pro")),
            "TabExpansion2 must extend 'Get-Pro', got: {:?}",
            items.iter().take(10).collect::<Vec<_>>()
        );
        eng.shutdown();
    }

    fn submit(app: &mut App, line: &str) {
        let _ = app.update(Message::ConsoleInputChanged(line.into()));
        let _ = app.update(Message::ConsoleSubmitted);
    }

    #[test]
    fn console_history_walks_back_and_forth_and_restores_the_draft() {
        // v1 behaviour: Up recalls older commands, Down returns, and the
        // half-typed line is put back when the walk passes the newest entry.
        let (mut app, _) = App::new();
        submit(&mut app, "first");
        submit(&mut app, "second");
        assert_eq!(app.console_history, vec!["first", "second"]);

        let _ = app.update(Message::ConsoleInputChanged("mid-typed".into()));
        let _ = app.update(Message::ConsoleHistoryUp);
        assert_eq!(app.console_input, "second");
        let _ = app.update(Message::ConsoleHistoryUp);
        assert_eq!(app.console_input, "first");
        let _ = app.update(Message::ConsoleHistoryUp);
        assert_eq!(app.console_input, "first", "the walk stops at the oldest");

        let _ = app.update(Message::ConsoleHistoryDown);
        assert_eq!(app.console_input, "second");
        let _ = app.update(Message::ConsoleHistoryDown);
        assert_eq!(app.console_input, "mid-typed", "the draft comes back");
    }

    #[test]
    fn ctrl_r_search_finds_the_newest_match_and_enter_accepts_it() {
        let (mut app, _) = App::new();
        submit(&mut app, "Get-Process");
        submit(&mut app, "Get-ChildItem *.rs");
        let _ = app.update(Message::ConsoleSearchToggle);
        assert!(app.searching);
        let _ = app.update(Message::ConsoleInputChanged("child".into()));
        assert_eq!(app.search_match.as_deref(), Some("Get-ChildItem *.rs"));
        let _ = app.update(Message::ConsoleSubmitted);
        assert_eq!(app.console_input, "Get-ChildItem *.rs");
        assert!(!app.searching, "Enter accepts and leaves the search");
        assert_eq!(app.console_history.len(), 2, "accepting is not submitting");
    }

    #[test]
    fn search_cancel_restores_the_draft() {
        let (mut app, _) = App::new();
        submit(&mut app, "first");
        let _ = app.update(Message::ConsoleInputChanged("draft".into()));
        let _ = app.update(Message::ConsoleSearchToggle);
        let _ = app.update(Message::ConsoleInputChanged("ch".into()));
        let _ = app.update(Message::MenuClose); // Esc cancels the search
        assert!(!app.searching);
        assert_eq!(app.console_input, "draft");
        assert!(app.search_match.is_none());
    }

    #[test]
    fn apply_completion_replaces_the_typed_token() {
        assert_eq!(input_token("foo bar"), "bar");
        assert_eq!(input_token("Get-Pro"), "Get-Pro");
        assert_eq!(input_token(""), "");
        assert_eq!(apply_completion("Get-Pro", "Get-Process"), "Get-Process");
        assert_eq!(apply_completion("dir Get-Pro", "Get-Process"), "dir Get-Process");
        // No token at the end (trailing space): nothing to replace, it appends.
        assert_eq!(apply_completion("Get-Pro ", "Get-Process"), "Get-Pro Get-Process");
    }

    #[test]
    fn history_match_is_case_insensitive_and_prefers_the_newest() {
        let h = vec![
            "alpha".to_string(),
            "BETA gamma".to_string(),
            "alpha2".to_string(),
        ];
        assert_eq!(history_match(&h, "AL").as_deref(), Some("alpha2"));
        assert_eq!(history_match(&h, "beta").as_deref(), Some("BETA gamma"));
        assert_eq!(history_match(&h, ""), None);
        assert_eq!(history_match(&h, "zzz"), None);
    }

    #[test]
    fn masked_input_keeps_stars_and_stays_out_of_history() {
        // A password the shell asked for (Read-Host -AsSecureString): the
        // transcript shows stars and the history never sees the text.
        let (mut app, _) = App::new();
        app.masked = true;
        submit(&mut app, "hunter2");
        assert_eq!(app.console_lines.last().unwrap().text, "PS> ****");
        assert!(
            !app.console_lines.iter().any(|l| l.text.contains("hunter2")),
            "the password must not reach the transcript"
        );
        assert!(app.console_history.is_empty());
        assert!(!app.masked, "one prompt, one masked line");
    }

    #[test]
    #[test]
    fn update_check_works() {
        let marker = "PS7ISE_UPDATE_CHECK_TEST";
        // The engine outputs: marker + "{}" + JSON string (quoted tag name)
        let json = format!("{}{{}}\"{}\"", marker, "v2.3.6");
        let tag = App::parse_update_response(&json, marker).expect("parse");
        assert_eq!(tag, "v2.3.6");
    }

    #[test]
    fn update_check_handles_error() {
        let marker = "PS7ISE_UPDATE_CHECK_TEST";
        let json = format!("{}{{}}\"ERROR\"", marker);
        let tag = App::parse_update_response(&json, marker);
        assert_eq!(tag.unwrap(), "ERROR");
    }

    #[test]
    fn update_check_ignores_older_version() {
        let mut lines = Vec::new();
        App::handle_update_found(&mut lines, "v2.3.3");
        assert!(lines.is_empty(), "older version should not add notice");
    }

    #[test]
    fn update_check_adds_notice_for_newer() {
        let mut lines = Vec::new();
        App::handle_update_found(&mut lines, "v2.3.6");
        assert!(!lines.is_empty(), "newer version should add notice");
        assert!(lines[0].text.contains("Update available"));
        assert!(lines[0].text.contains("v2.3.6"));
    }

    #[test]
    fn update_check_adds_notice_for_major_bump() {
        let mut lines = Vec::new();
        App::handle_update_found(&mut lines, "v3.0.0");
        assert!(!lines.is_empty());
        assert!(lines[0].text.contains("v3.0.0"));
    }

    fn the_job_offer_runs_the_engines_command_once_and_dismisses() {
        // The engine's offer, as the wire record leaves it. There is no engine in a test, so what
        // is observable is what the window does with it: hand the command to the same path a typed
        // line takes, and stop offering once it has been spoken.
        let (mut app, _) = App::new();
        let command = "& '/opt/ps7ise/enable-jobs.ps1'";
        app.jobs_offer = Some(JobsOffer {
            notice: "Start-Job will not work here.".into(),
            command: command.into(),
            can_run: true,
        });

        let _ = app.update(Message::JobsEnable);
        assert_eq!(app.console_lines.last().unwrap().text, format!("PS> {command}"));
        assert_eq!(app.console_history.last().unwrap(), command);
        assert!(app.jobs_offer.is_none(), "running it must clear the offer");

        // Nothing left to offer, so a second click cannot put a phantom line in the pane.
        let before = app.console_lines.len();
        let _ = app.update(Message::JobsEnable);
        assert_eq!(app.console_lines.len(), before);

        let _ = app.update(Message::JobsDismiss);
        assert!(app.jobs_offer.is_none(), "dismissing is idempotent");
    }

    #[test]
    fn pane_color_keeps_dark_colours_and_darkens_the_light_ones() {
        use iced::Color;
        // Dark mode: exactly the engine's colour.
        assert_eq!(pane_color([0x0c, 0xc0, 0xb0], true), Color::from_rgb8(0x0c, 0xc0, 0xb0));

        // Light mode: the pale grey the engine writes for ordinary output
        // becomes a solid dark tone, and a bright pastel keeps its hue.
        let grey = pane_color([0xcc, 0xcc, 0xcc], false);
        let lum = |c: Color| 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
        assert!(lum(grey) < 0.35, "grey must read as solid text, got {grey:?}");

        let blue = pane_color([0x89, 0xb4, 0xfa], false);
        assert!(lum(blue) < 0.55, "blue must darken, got {blue:?}");
        assert!(blue.b > blue.r && blue.b > blue.g, "blue must stay blue");
    }

    #[test]
    fn run_selection_text_takes_the_selection_else_the_whole_buffer() {
        // v1: empty selection falls back to Run Script.
        let (mut app, _) = App::new();
        app.tab_mut().editor.reset(SAMPLE);
        assert_eq!(app.run_selection_text(), app.tab().editor.content());

        // With a selection, only the selection runs. WordRight(true) extends
        // the caret selection by one word without needing a rendered layout.
        let _ = app.tab_mut().editor.set_cursor(0, 0);
        let _ = app
            .tab_mut()
            .editor
            .update(&EditorMessage::WordRight(true));
        let sel = app.run_selection_text();
        assert!(!sel.is_empty(), "the word at the caret must be selected");
        assert!(
            sel.len() < app.tab().editor.content().len(),
            "only the selection, got {sel:?}"
        );
    }

    #[test]
    fn menu_table_greys_the_rows_the_current_state_refuses() {
        let (mut app, _) = App::new();
        let table = app.menu_table();
        let labels: Vec<&str> = table.iter().map(|(l, _)| *l).collect();
        assert_eq!(labels, vec!["File", "Edit", "Debug", "View", "Help"]);

        let find = |menu: usize, label: &str| {
            table[menu]
                .1
                .iter()
                .find(|(l, _)| l.starts_with(label))
                .map(|(_, m)| m.clone())
        };
        // Not stopped: the resumes are greyed (v1 disabled them).
        assert!(!table[2].1.is_empty());
        assert!(find(2, "Continue").unwrap().is_none());
        assert!(find(2, "Run Selection").unwrap().is_some());
        // No breakpoints: Clear All greyed.
        assert!(find(2, "Clear All").unwrap().is_none());

        app.debug.breakpoints.push(Breakpoint {
            id: 1,
            script: "x.ps1".into(),
            line: 3,
            enabled: true,
            hits: 0,
        });
        assert!(app.menu_table()[2]
            .1
            .iter()
            .any(|(l, m)| l.starts_with("Clear All") && m.is_some()));
    }

    #[test]
    fn cmd_skeleton_fills_the_mandatory_parameters() {
        // The Commands column's Insert button writes the name plus the
        // parameters the command cannot run without, like the original ISE.
        let (mut app, _) = App::new();
        let payload = detail_payload("Get-Foo");
        let applied = app.cmds.apply(commands::MetadataReply {
            kind: commands::MetadataKind::Detail,
            payload,
        });
        assert!(applied);
        assert_eq!(app.cmd_skeleton("Get-Foo"), "Get-Foo -Path <String> ");
    }
}
