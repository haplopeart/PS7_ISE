//! PS7 ISE v2 — cross-platform PowerShell ISE built on iced.
//!
//! Script pane: `iced-code-editor` with PowerShell syntax highlighting (two-face/syntect)
//! and LSP-driven intellisense via PowerShell Editor Services.
//! Console pane: colored output stream from the engine child process.
//! Debugging: line breakpoints (F9), Step/Continue, Variables and Call Stack panel.
//! Engine: `PowerShellEngineHost.exe` speaking the same line-based protocol as v1.x.

#![allow(dead_code)]

mod commands;
mod debug;
mod engine;
mod spell;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::widget::{
    button, column, container, row, scrollable, space, stack, text, text_input,
};
use iced::{Element, Fill, Length, Task, Theme};

use iced_code_editor::{
    view_lsp_overlay, CodeEditor, LspOverlayMessage, LspOverlayState, LspPosition,
    LspRange, LspTextChange, Message as EditorMessage,
};

use debug::{DebugKind, Model as DebugModel, VariableRow};
use engine::{Engine, EventKind};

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
    editor: CodeEditor,
    console_lines: Vec<ConsoleLine>,
    console_input: String,
    engine: Arc<Mutex<Option<Engine>>>,
    status: String,
    dark_mode: bool,
    running: bool,
    debug: DebugModel,
    show_debug_panel: bool,
    immediate_input: String,
    spell: spell::SpellChecker,
    last_spell_hash: u64,
    overlay: LspOverlayState,
    last_completion_token: String,
    /// Ticks until the next completion re-ask (the engine answers empty while
    /// the session is busy, so an empty answer gets retried while the token
    /// stays put). 0 = nothing pending.
    completion_retry: u8,
    theme: Theme,
}

/// One colored run of text in the console pane.
#[derive(Clone)]
struct ConsoleLine {
    fg: [u8; 3],
    text: String,
}

// ─── Messages ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
enum Message {
    EditorEvent(EditorMessage),
    PollEngine,
    ConsoleSubmitted,
    ConsoleInputChanged(String),
    RunScript,
    StopExecution,
    ToggleTheme,
    EngineReady(bool),
    // Debugging
    ToggleBreakpoint,
    DebugContinue,
    DebugStepInto,
    DebugStepOver,
    DebugStepOut,
    DebugFrameClicked(usize),
    DebugEvaluate,
    DebugInputChanged(String),
    ToggleDebugPanel,
    // Editor overlays (completion popup, hover card)
    Overlay(LspOverlayMessage),
}

// ─── App lifecycle ───────────────────────────────────────────────────────────

/// Where unsaved script buffers are written so the debugger can bind breakpoints
/// (SetPSBreakpoint requires a real file path, not console-pasted text).
fn unsaved_path() -> PathBuf {
    std::env::temp_dir().join("ps7ise-unsaved.ps1")
}

impl App {
    fn new() -> (Self, Task<Message>) {
        let sample = "# Welcome to PowerShell 7 ISE v2\n# Ctrl+F to find, Run Script to execute\n# F9 to toggle breakpoint on current line\n\nfunction Get-Sum {\n    param([int]$A, [int]$B)\n    $result = $A + $B\n    return $result\n}\n\n$x = Get-Sum -A 3 -B 4\nWrite-Host \"The answer is $x\"\n";

        let editor = CodeEditor::new(sample, "ps1")
            .with_line_numbers_enabled(true)
            .with_folding_enabled(true);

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

        (
            Self {
                editor,
                console_lines: Vec::new(),
                console_input: String::new(),
                engine: engine_slot,
                status: "Starting PowerShell engine...".into(),
                dark_mode: true,
                running: false,
                debug: DebugModel::default(),
                show_debug_panel: false,
                immediate_input: String::new(),
                spell: spell::SpellChecker::new(),
                last_spell_hash: 0,
                overlay: LspOverlayState::new(),
                last_completion_token: String::new(),
                completion_retry: 0,
                theme: Theme::CatppuccinMocha,
            },
            task,
        )
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::EditorEvent(event) => self.editor.update(&event).map(Message::EditorEvent),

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
                    text: "Engine failed to start. Ensure PowerShellEngineHost.exe is next to PS7_ISE.exe.".into(),
                });
                Task::none()
            }

            Message::PollEngine => {
                self.poll_engine();
                Task::none()
            }

            Message::ConsoleSubmitted => {
                let line = std::mem::take(&mut self.console_input);
                if !line.is_empty() {
                    self.console_lines.push(ConsoleLine {
                        fg: [0xcc, 0xcc, 0xcc],
                        text: format!("PS> {line}"),
                    });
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
                Task::none()
            }

            Message::RunScript => {
                let script = self.editor.content();
                if !script.trim().is_empty() {
                    self.console_lines.push(ConsoleLine {
                        fg: [0x0c, 0xc0, 0xb0],
                        text: "PS> Running script...".into(),
                    });
                    // Run unsaved buffers through a temp file so the debugger can
                    // bind breakpoints to a real path (SetPSBreakpoint needs one).
                    let path = unsaved_path();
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

            Message::StopExecution => {
                if let Ok(mut g) = self.engine.lock() {
                    if let Some(eng) = g.as_mut() {
                        eng.stop();
                    }
                }
                Task::none()
            }

            Message::ToggleTheme => {
                self.dark_mode = !self.dark_mode;
                self.theme = if self.dark_mode {
                    Theme::CatppuccinMocha
                } else {
                    Theme::CatppuccinLatte
                };
                Task::none()
            }

            // ─── Debugging ────────────────────────────────────────────────

            Message::ToggleBreakpoint => {
                let (line, _) = self.editor.cursor_position();
                let line_1based = (line + 1) as i32;
                // Breakpoints bind to the temp file Run Script executes.
                let path = unsaved_path();
                let _ = std::fs::write(&path, self.editor.content());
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

            Message::DebugContinue => {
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
                if let Ok(mut g) = self.engine.lock() {
                    if let Some(eng) = g.as_mut() {
                        eng.debug_resume("i");
                    }
                }
                Task::none()
            }

            Message::DebugStepOver => {
                if let Ok(mut g) = self.engine.lock() {
                    if let Some(eng) = g.as_mut() {
                        eng.debug_resume("o");
                    }
                }
                Task::none()
            }

            Message::DebugStepOut => {
                if let Ok(mut g) = self.engine.lock() {
                    if let Some(eng) = g.as_mut() {
                        eng.debug_resume("u");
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
        let toolbar = self.toolbar();
        let debug_bar = if self.debug.stop.is_some() {
            self.debug_toolbar()
        } else {
            row![].into()
        };

        let main_area = if self.show_debug_panel || self.debug.stop.is_some() {
            row![
                self.editor_and_console(),
                self.debug_panel(),
            ]
            .height(Fill)
            .into()
        } else {
            self.editor_and_console()
        };

        column![toolbar, debug_bar, main_area, self.status_bar()]
            .height(Fill)
            .into()
    }

    fn subscription(&self) -> iced::Subscription<Message> {
        iced::time::every(Duration::from_millis(32)).map(|_| Message::PollEngine)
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
                _ => {
                    self.console_lines.push(ConsoleLine {
                        fg: ev.fg,
                        text: ev.text,
                    });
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

        drop(guard);

        if self.console_lines.len() > 10_000 {
            let excess = self.console_lines.len() - 8_000;
            self.console_lines.drain(..excess);
        }
    }

    // ─── Completions ──────────────────────────────────────────────────────────

    /// The identifier-ish token ending at the caret (letters, digits, `-`, `_`).
    fn token_at_caret(&self) -> String {
        let (line, col) = self.editor.cursor_position();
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
        self.editor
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
        let (line, col) = self.editor.cursor_position();
        let Some(line_text) = self.line_text(line) else { return };
        let items = eng.completions(&line_text, col);
        if items.is_empty() {
            self.overlay.clear_completions();
            self.completion_retry = 15;
        } else if let Some(point) = self.editor.cursor_screen_position() {
            self.overlay.set_completions(items, point);
        }
    }

    /// Replace the token at the caret with the chosen completion, as one
    /// undo step, then dismiss the popup.
    fn insert_completion(&mut self, label: &str) {
        let (line, col) = self.editor.cursor_position();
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
        self.editor.apply_lsp_text_edits(&[edit]);
        self.overlay.clear_completions();
        // Re-arm the trigger with the inserted token so the popup does not
        // immediately reopen for the text we just placed.
        self.last_completion_token = self.token_at_caret();
        self.completion_retry = 0;
    }

    // ─── Spell check ──────────────────────────────────────────────────────────

    fn run_spell_check(&mut self) {        let text = self.editor.content();
        // Only re-check when the content actually changed (hash the bytes cheaply).
        let mut hash: u64 = 0xcbf29ce484222325;
        for b in text.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        if hash == self.last_spell_hash {
            return;
        }
        self.last_spell_hash = hash;

        let diags = self.spell.check_script(&text);
        self.editor.set_diagnostics(diags);
    }

    // ─── UI sections ─────────────────────────────────────────────────────────

    fn toolbar(&self) -> Element<'_, Message> {
        let run_btn = button("Run Script").on_press(Message::RunScript);
        let stop_btn = if self.running {
            button("Stop").on_press(Message::StopExecution)
        } else {
            button("Stop")
        };
        let bp_btn = button("Toggle Breakpoint (F9)").on_press(Message::ToggleBreakpoint);
        let panel_btn = button("Debug Panel").on_press(Message::ToggleDebugPanel);
        let theme_btn = button(if self.dark_mode { "Light" } else { "Dark" })
            .on_press(Message::ToggleTheme);

        row![
            run_btn,
            stop_btn,
            bp_btn,
            panel_btn,
            space().width(Fill),
            theme_btn,
        ]
        .spacing(8)
        .padding([4, 12])
        .align_y(iced::Alignment::Center)
        .into()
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
        column![
            self.script_pane(),
            container("").height(1),
            self.console_pane(),
        ]
        .height(Fill)
        .into()
    }

    fn script_pane(&self) -> Element<'_, Message> {
        let editor = self.editor.view().map(Message::EditorEvent);
        let overlay = view_lsp_overlay(
            &self.overlay,
            &self.editor,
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
        let lines: Vec<Element<Message>> = self
            .console_lines
            .iter()
            .map(|line| {
                let [r, g, b] = line.fg;
                text(&line.text)
                    .size(13)
                    .style(move |_| text::Style {
                        color: Some(iced::Color::from_rgb8(r, g, b)),
                    })
                    .into()
            })
            .collect();

        let output = scrollable(column(lines).spacing(0)).height(Fill);

        let input_row = {
            let input = text_input("Type a command...", &self.console_input)
                .on_input(Message::ConsoleInputChanged)
                .on_submit(Message::ConsoleSubmitted)
                .size(13)
                .padding(4);
            row![text("PS> "), input]
                .spacing(4)
                .align_y(iced::Alignment::Center)
        };

        container(column![output, input_row].spacing(2))
            .height(Length::FillPortion(60))
            .padding([4, 8])
            .into()
    }

    fn debug_panel(&self) -> Element<'_, Message> {
        let mut panel_parts: Vec<Element<Message>> = Vec::new();

        // Call Stack
        panel_parts.push(
            text("Call Stack")
                .size(13)
                .style(|_| text::Style {
                    color: Some(iced::Color::from_rgb8(0x89, 0xb4, 0xfa)),
                })
                .into(),
        );

        if self.debug.frames.is_empty() {
            panel_parts.push(
                text("  (not stopped)")
                    .size(11)
                    .style(|_| text::Style {
                        color: Some(iced::Color::from_rgb8(0x6c, 0x70, 0x86)),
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
                                iced::Color::from_rgb8(0xf9, 0xe2, 0xaf)
                            } else {
                                iced::Color::from_rgb8(0xba, 0xc2, 0xfe)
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
                .style(|_| text::Style {
                    color: Some(iced::Color::from_rgb8(0x89, 0xb4, 0xfa)),
                })
                .into(),
        );

        if self.debug.variables.is_empty() {
            panel_parts.push(
                text("  (no variables)")
                    .size(11)
                    .style(|_| text::Style {
                        color: Some(iced::Color::from_rgb8(0x6c, 0x70, 0x86)),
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
                                .style(|_| text::Style {
                                    color: Some(iced::Color::from_rgb8(0xa6, 0xe3, 0xa1)),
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
                                        iced::Color::from_rgb8(0xf3, 0x8b, 0xa8)
                                    } else {
                                        iced::Color::from_rgb8(0x6c, 0x70, 0x86)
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
                .style(|_| text::Style {
                    color: Some(iced::Color::from_rgb8(0x89, 0xb4, 0xfa)),
                })
                .into(),
        );

        if self.debug.breakpoints.is_empty() {
            panel_parts.push(
                text("  (none set)")
                    .size(11)
                    .style(|_| text::Style {
                        color: Some(iced::Color::from_rgb8(0x6c, 0x70, 0x86)),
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
                        .style(|_| text::Style {
                            color: Some(iced::Color::from_rgb8(0xf3, 0x8b, 0xa8)),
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
                .style(|_| text::Style {
                    color: Some(iced::Color::from_rgb8(0x89, 0xb4, 0xfa)),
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
                    .style(|_| text::Style {
                        color: Some(iced::Color::from_rgb8(0xcd, 0xd6, 0xf4)),
                    })
                    .into()
            })
            .collect();
        panel_parts.push(
            scrollable(column(imm_content).spacing(0))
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

        container(scrollable(column(panel_parts).spacing(2)).height(Fill))
            .width(Length::Fixed(320.0))
            .padding(8)
            .into()
    }

    fn status_bar(&self) -> Element<'_, Message> {
        let (line, col) = self.editor.cursor_position();
        let pos = format!("Ln {}, Col {}", line + 1, col + 1);
        let syntax = self.editor.syntax_name();
        let bp_count = self.debug.breakpoints.len();
        let bp_text = format!("{bp_count} breakpoint{}{}",
            if bp_count == 1 { "" } else { "s" },
            if self.debug.stop.is_some() { " [paused]" } else { "" },
        );
        row![
            text(&self.status).size(12),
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

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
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

    #[test]
    fn completion_replaces_the_token_at_the_caret() {
        // Requirement 6: choosing a completion must replace the whole token typed
        // at the caret and re-arm the trigger with the inserted text.
        let (mut app, _) = App::new();
        // "$x = Get-Sum -A 3 -B 4" is line index 10 of the startup sample.
        let _ = app.editor.set_cursor(10, 12); // just past "Get-Sum"
        app.insert_completion("Get-Max");
        let content = app.editor.content();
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
        let _ = app.editor.set_cursor(10, 12); // after "Get-Sum"
        assert_eq!(app.token_at_caret(), "Get-Sum");
        let _ = app.editor.set_cursor(10, 15); // just past "-A"
        assert_eq!(app.token_at_caret(), "-A");
        let _ = app.editor.set_cursor(0, 1); // just past the comment's '#'
        assert_eq!(app.token_at_caret(), "");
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
}
