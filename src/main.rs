//! PS7 ISE v2 — cross-platform PowerShell ISE built on iced.
//!
//! Script pane: `iced-code-editor` with PowerShell syntax highlighting (two-face/syntect)
//! and LSP-driven intellisense via PowerShell Editor Services.
//! Console pane: colored output stream from the engine child process.
//! Engine: `PowerShellEngineHost.exe` speaking the same line-based protocol as v1.x.

// commands and debug modules are kept for the full debugger/panel wiring.
#![allow(dead_code)]

mod commands;
mod debug;
mod engine;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::widget::{button, column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill, Length, Task, Theme};

use iced_code_editor::{CodeEditor, Message as EditorMessage};

use engine::{Engine, EventKind};

fn main() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .subscription(App::subscription)
        .theme(App::theme)
        .title(|_app: &App| format!("PowerShell 7 ISE v{}", env!("CARGO_PKG_VERSION")))
        .window_size((1100.0, 750.0))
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
}

// ─── App lifecycle ───────────────────────────────────────────────────────────

impl App {
    fn new() -> (Self, Task<Message>) {
        let sample = "# Welcome to PowerShell 7 ISE v2\n# Ctrl+F to find, F5 to run the script\nGet-Process | Where-Object CPU -gt 100 | Sort-Object CPU -Descending\n";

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
                let mut guard = match self.engine.lock() {
                    Ok(g) => g,
                    Err(_) => return Task::none(),
                };
                let eng = match guard.as_mut() {
                    Some(e) => e,
                    None => return Task::none(),
                };
                let events = eng.drain_events(200);
                drop(guard);

                if events.is_empty() {
                    return Task::none();
                }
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
                if self.console_lines.len() > 10_000 {
                    let excess = self.console_lines.len() - 8_000;
                    self.console_lines.drain(..excess);
                }
                Task::none()
            }

            Message::ConsoleSubmitted => {
                let line = std::mem::take(&mut self.console_input);
                if !line.is_empty() {
                    self.console_lines.push(ConsoleLine {
                        fg: [0xcc, 0xcc, 0xcc],
                        text: format!("PS> {line}"),
                    });
                    if let Ok(mut guard) = self.engine.lock() {
                        if let Some(eng) = guard.as_mut() {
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
                    if let Ok(mut guard) = self.engine.lock() {
                        if let Some(eng) = guard.as_mut() {
                            eng.execute(&script);
                        }
                    }
                }
                Task::none()
            }

            Message::StopExecution => {
                if let Ok(mut guard) = self.engine.lock() {
                    if let Some(eng) = guard.as_mut() {
                        eng.stop();
                    }
                }
                Task::none()
            }

            Message::ToggleTheme => {
                self.dark_mode = !self.dark_mode;
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        column![
            self.menu_bar(),
            self.script_pane(),
            self.console_pane(),
            self.status_bar(),
        ]
        .height(Fill)
        .into()
    }

    fn subscription(&self) -> iced::Subscription<Message> {
        iced::time::every(Duration::from_millis(32)).map(|_| Message::PollEngine)
    }

    fn theme(&self) -> Theme {
        if self.dark_mode {
            Theme::CatppuccinMocha
        } else {
            Theme::CatppuccinLatte
        }
    }

    // ─── UI sections ─────────────────────────────────────────────────────────

    fn menu_bar(&self) -> Element<'_, Message> {
        let run_btn = button("Run Script").on_press(Message::RunScript);
        let stop_btn = if self.running {
            button("Stop").on_press(Message::StopExecution)
        } else {
            button("Stop")
        };
        let theme_btn = button(if self.dark_mode { "Light" } else { "Dark" })
            .on_press(Message::ToggleTheme);

        row![
            text("File"),
            text("Edit"),
            text("View"),
            text("Debug"),
            space().width(Fill),
            run_btn,
            stop_btn,
            theme_btn,
        ]
        .spacing(16)
        .padding([4, 12])
        .align_y(iced::Alignment::Center)
        .into()
    }

    fn script_pane(&self) -> Element<'_, Message> {
        let editor = self.editor.view().map(Message::EditorEvent);
        container(editor).height(Length::FillPortion(45)).into()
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
            .height(Length::FillPortion(55))
            .padding([4, 8])
            .into()
    }

    fn status_bar(&self) -> Element<'_, Message> {
        let (line, col) = self.editor.cursor_position();
        let pos = format!("Ln {}, Col {}", line + 1, col + 1);
        let syntax = self.editor.syntax_name();
        row![
            text(&self.status).size(12),
            space().width(Fill),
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
