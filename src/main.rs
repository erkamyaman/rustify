//! Local desktop frontend for Rust Anything.
mod display;
mod whole;
use display::{Display, Family};
use iced::widget::{button, checkbox, column, container, pick_list, row, scrollable, text_input};
use iced::{Alignment, Element, Length::Fill as FILL, Task, Theme};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use whole::Scope;

fn main() -> iced::Result {
    iced::application(
        || Form {
            display: Display::path()
                .and_then(|p| Display::load(&p))
                .unwrap_or_default(),
            ..Default::default()
        },
        Form::update,
        Form::view,
    )
    .title("Rustify")
    .theme(|_: &Form| {
        Theme::custom(
            "Rustify",
            iced::theme::Palette {
                background: INK,
                text: PAPER,
                primary: MELON,
                success: MINT,
                ..Theme::TokyoNight.palette()
            },
        )
    })
    .subscription(|form: &Form| {
        if form.busy {
            return iced::window::frames().map(|_| Message::Port(Action::Tick));
        }
        iced::event::listen_with(|event, _, _| match event {
            iced::Event::Window(iced::window::Event::FileDropped(path)) => {
                Some(Message::Port(Action::Folder(Some(path))))
            }
            _ => None,
        })
    })
    .font(include_bytes!("../assets/fonts/MonaSans.ttf").as_slice())
    .font(include_bytes!("../assets/fonts/RustifySans.ttf").as_slice())
    .font(include_bytes!("../assets/fonts/PlexMono.ttf").as_slice())
    .default_font(Font::with_name("Mona Sans"))
    .window(iced::window::Settings {
        size: iced::Size::new(1070., 806.),
        min_size: Some(iced::Size::new(955., 720.)),
        ..Default::default()
    })
    .run()
}

fn tool_path() -> std::ffi::OsString {
    tool_dirs(std::env::var_os("PATH").unwrap_or_default())
}

fn tool_dirs(path: std::ffi::OsString) -> std::ffi::OsString {
    let mut dirs: Vec<_> = std::env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .collect();
    if let Some(bin) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_owned))
        && bin
            .join(format!("rust-anything{}", std::env::consts::EXE_SUFFIX))
            .is_file()
    {
        dirs.insert(0, bin);
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = dirs::home_dir() {
            dirs.extend([home.join(".cargo/bin"), home.join(".local/bin")]);
        }
        dirs.extend(
            [
                "/opt/homebrew/opt/rustup/bin",
                "/opt/homebrew/bin",
                "/usr/local/bin",
            ]
            .map(PathBuf::from),
        );
    }
    std::env::join_paths(dirs).unwrap_or(path)
}

fn which(name: &str) -> Option<PathBuf> {
    which_in(name, &tool_path())
}

fn which_in(name: &str, path: &std::ffi::OsStr) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(path)
        .filter(|d| d.is_absolute())
        .map(|d| d.join(&file))
        .find(|p| p.is_file())
}

use iced::{Border, Color, Font, Length};
const INK: Color = Color::from_rgb8(13, 13, 13);
const PANEL: Color = Color::from_rgb8(22, 22, 22);
const DUST: Color = Color::from_rgb8(172, 174, 175);
const PAPER: Color = Color::from_rgb8(237, 237, 234);
const MELON: Color = Color::from_rgb8(224, 118, 63);
const MINT: Color = Color::from_rgb8(79, 196, 143);
const BOLD: Font = Font {
    weight: iced::font::Weight::Semibold,
    ..Font::with_name("Rustify Sans")
};
fn preview(workload: &str) -> Vec<String> {
    if workload.trim().is_empty() {
        return vec![];
    }
    let Some(args) = shlex::split(workload).filter(|a| !a.is_empty()) else {
        return vec!["Warning: unmatched quote. Rustify cannot run this command.".into()];
    };
    let mut lines = vec![format!("Runs: {:?}", args[0])];
    lines.extend(
        args[1..]
            .iter()
            .enumerate()
            .map(|(i, a)| format!("Argument {}: {a:?}", i + 1)),
    );
    let op = |a: &String| {
        a.contains(['|', '&', ';', '<', '>'])
            && a.chars().all(|c| "|&;<>".contains(c) || c.is_ascii_digit())
    };
    if args.iter().any(op) {
        lines.push("Warning: there is no shell. |, &, ;, < and > are passed as plain arguments, not run as pipes, redirects or chained commands.".into());
    }
    lines
}
fn counts(line: &str) -> Option<(u64, u64)> {
    let pair = line
        .strip_suffix(" cases matched")
        .or_else(|| line.strip_suffix(" recorded calls matched."))?;
    let (m, c) = pair.split_once('/')?;
    let (m, c) = (m.parse().ok()?, c.parse().ok()?);
    (c > 0 && m <= c).then_some((m, c))
}

fn proof(display: Display, source: &str, busy: bool) -> Element<'static, Message> {
    let pair = source.lines().find_map(counts);
    let record = pair.map(|(_, n)| n).or_else(|| {
        source
            .lines()
            .find_map(|line| line.strip_suffix(" cases recorded")?.parse::<u64>().ok())
    });
    let red = Color::from_rgb8(242, 115, 92);
    let title = source.lines().next().unwrap_or_default();
    let gate = if busy && source.lines().any(|s| s == "Quality gate passed")
        || !busy
            && matches!(
                title,
                "Verified and enabled in the copy"
                    | "Verification passed"
                    | "Slower than the original. Left off."
            ) {
        ("pass", MINT)
    } else if !busy && title == "Gate failed." {
        ("failed", red)
    } else if busy {
        ("pending", DUST)
    } else {
        ("unconfirmed", DUST)
    };
    let line = |name: &'static str, value: String, color: Color| {
        row![
            display
                .text(name)
                .size(display.px(14))
                .width(FILL)
                .color(DUST),
            display
                .text(value)
                .size(display.px(14))
                .color(color)
                .font(Font::with_name("IBM Plex Mono"))
        ]
    };
    let (diff, color) = match pair {
        Some((m, c)) if m == c => (format!("{m} / {c} matched"), MINT),
        Some((m, c)) => (format!("{} differ", c - m), red),
        None => ((if busy { "pending" } else { "no result" }).into(), DUST),
    };
    container(
        column![
            row![
                iced::widget::image(iced::widget::image::Handle::from_bytes(
                    include_bytes!("../assets/mark.png").as_slice()
                ))
                .width(22)
                .height(22),
                row![
                    display.label("Rust").color(MELON),
                    display.label(" Anything")
                ]
            ]
            .align_y(Alignment::Center)
            .spacing(9),
            line(
                "record",
                record
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "pending".into()),
                PAPER
            ),
            line("diff", diff, color),
            if title == "Recorded cases matched" {
                line("cutover", "manual".into(), DUST)
            } else {
                line("gate", gate.0.into(), gate.1)
            }
        ]
        .spacing(9),
    )
    .padding(15)
    .width(FILL)
    .style(|_| container::Style {
        background: Some(INK.into()),
        border: Border::default().rounded(10),
        ..Default::default()
    })
    .into()
}

fn surface(_: &Theme) -> container::Style {
    container::Style {
        background: Some(PANEL.into()),
        border: Border::default().rounded(12),
        ..Default::default()
    }
}
fn key(active: bool, primary: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, state| {
        let hover = matches!(state, button::Status::Hovered | button::Status::Pressed);
        let disabled = state == button::Status::Disabled;
        let bg = if primary && disabled {
            Color::from_rgb8(48, 48, 48)
        } else if primary {
            if hover {
                Color::from_rgb8(248, 146, 89)
            } else {
                MELON
            }
        } else if active {
            Color::from_rgb8(47, 30, 21)
        } else if hover {
            Color::from_rgb8(40, 40, 40)
        } else {
            PANEL
        };
        button::Style {
            background: Some(bg.into()),
            text_color: if primary && !disabled {
                INK
            } else if active {
                MELON
            } else if disabled {
                DUST
            } else {
                PAPER
            },
            border: Border::default()
                .rounded(9)
                .width(if primary { 0. } else { 1. })
                .color(if active || hover {
                    MELON
                } else {
                    Color::from_rgb8(60, 60, 60)
                }),
            ..Default::default()
        }
    }
}
#[derive(Debug, Clone)]
enum Message {
    Port(Action),
}
impl Form {
    fn copy_text(&self) -> String {
        self.result
            .lines()
            .filter(|l| self.show_input || !l.starts_with("Input: "))
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn view(&self) -> Element<'_, Message> {
        let head = row![
            iced::widget::image(iced::widget::image::Handle::from_bytes(
                include_bytes!("../assets/mark.png").as_slice()
            ))
            .width(48)
            .height(48),
            row![
                self.display
                    .text("Rust")
                    .font(self.display.bold())
                    .size(self.display.px(22))
                    .color(MELON),
                self.display
                    .text(" Anything")
                    .font(self.display.bold())
                    .size(self.display.px(22)),
                self.display
                    .text("   /   ")
                    .color(DUST)
                    .size(self.display.px(21)),
                iced::widget::image(iced::widget::image::Handle::from_bytes(
                    include_bytes!("../assets/rustify.png").as_slice()
                ))
                .width(31)
                .height(31),
                self.display
                    .text(" Rustify")
                    .size(self.display.px(22))
                    .font(self.display.bold())
            ]
            .align_y(Alignment::Center)
            .width(FILL),
            button(
                self.display
                    .text(if self.settings { "Done" } else { "Settings" })
                    .size(self.display.px(15))
            )
            .style(key(self.settings, false))
            .padding([9, 18])
            .on_press(Message::Port(Action::Settings))
        ]
        .spacing(13)
        .align_y(Alignment::Center);
        let mut page = column![head];
        if !self.hide_pipeline {
            page = page.push(self.pipeline());
        }
        let page = page
            .push(
                row![
                    scrollable(self.controls())
                        .width(Length::FillPortion(3))
                        .height(FILL),
                    if self.settings {
                        self.preferences()
                    } else {
                        self.receipt()
                    }
                ]
                .spacing(30)
                .height(FILL),
            )
            .spacing(18)
            .max_width(1180);
        container(page)
            .center_x(FILL)
            .padding(30)
            .height(FILL)
            .into()
    }
    fn preferences(&self) -> Element<'_, Message> {
        let mut panel = column![
            self.display
                .text("Settings")
                .font(self.display.bold())
                .size(self.display.px(24)),
            self.display.label("Interface font"),
            pick_list(Family::ALL, Some(self.display.family), |family| {
                Message::Port(Action::Display(Display {
                    family,
                    ..self.display
                }))
            })
            .width(FILL)
            .font(self.display.family.font())
            .text_size(self.display.px(16)),
            self.display.label("Base size (px)"),
            pick_list(Display::SIZES, Some(self.display.size), |size| {
                Message::Port(Action::Display(Display {
                    size,
                    ..self.display
                }))
            })
            .width(FILL)
            .font(self.display.family.font())
            .text_size(self.display.px(16)),
            button(self.display.text("Reset font"))
                .style(key(false, false))
                .on_press(Message::Port(Action::Display(Display::default()))),
            self.display.small(if self.display_unsaved {
                "Could not save. Changes apply only to this session."
            } else {
                "Font preferences are saved on this device."
            }),
            self.display.small("Display for this session"),
            checkbox(!self.hide_pipeline)
                .font(self.display.family.font())
                .text_size(self.display.px(16))
                .label("Show workflow stages")
                .on_toggle(|v| Message::Port(Action::Pipeline(v))),
            checkbox(!self.hide_log)
                .font(self.display.family.font())
                .text_size(self.display.px(16))
                .label("Show live log")
                .on_toggle(|v| Message::Port(Action::Log(v))),
            self.display.label("Source languages"),
            self.display
                .text("Python · JavaScript · TypeScript")
                .size(self.display.px(16)),
            self.display
                .text("Go · Java · Ruby")
                .size(self.display.px(16)),
            self.display
                .small("Rust Anything detects the language from your workload command."),
            self.display.label("Local tools"),
            self.display
                .small("Checks file availability only. Sign in through each tool.")
        ]
        .spacing(16);
        for (name, bin) in [
            ("Rust Anything", "rust-anything"),
            ("Git", "git"),
            ("Cargo", "cargo"),
            ("Claude Code", "claude"),
            ("Codex", "codex"),
            ("OpenCode", "opencode"),
        ] {
            let found = which(bin).is_some();
            panel = panel.push(row![
                self.display.text(name).width(FILL),
                self.display
                    .text(if found { "Found" } else { "Not found" })
                    .color(if found { MINT } else { DUST })
            ]);
        }
        panel = panel.push(
            self.display
                .small("DeepSeek uses manual handoff. No API key is required here."),
        );
        container(scrollable(panel.padding([0, 16])))
            .style(surface)
            .height(FILL)
            .padding(25)
            .width(Length::FillPortion(2))
            .into()
    }
    fn pipeline(&self) -> Element<'_, Message> {
        let app = self.scope != Scope::Function;
        let first = self.result.lines().next().unwrap_or_default();
        let task = self.agent.is_empty() && !self.custom;
        let active = if self.busy {
            match self.progress.lines().next().unwrap_or_default() {
                "Mapping the application…" | "Building the bridge…" => Some(1),
                "Recording original behavior…" => Some(2),
                "Preparing the port…" | "Writing and building the Rust port…" => Some(3),
                "Replaying the Rust app…"
                | "Checking replay and quality gates…"
                | "Benchmarking the port…" => Some(4),
                "Profiling the workload…" | "Copying the latest commit…" => Some(0),
                _ => None,
            }
        } else {
            match first {
                "Recorded cases matched" | "Verified and enabled in the copy" => Some(5),
                "Task prepared. No port verified yet." => Some(3),
                "App replay incomplete"
                | "Gate failed."
                | "Replay mismatch."
                | "Slower than the original. Left off."
                | "Verification passed" => Some(4),
                _ => None,
            }
        };
        let mut track = row![].spacing(7).align_y(Alignment::Center);
        for (i, (name, desc)) in [
            if app {
                ("copy", "Clone project")
            } else {
                ("analyze", "Find a hot path")
            },
            if app {
                ("plan", "Map the app")
            } else {
                ("bridge", "Create a crate")
            },
            ("record", "Save inputs"),
            if task {
                ("task", "Write TASK.md")
            } else {
                ("port", "Write Rust")
            },
            if app {
                ("replay", "Compare cases")
            } else {
                ("gate", "Compare outputs")
            },
            if app {
                ("review", "Inspect port")
            } else {
                ("enable", "Switch in copy")
            },
        ]
        .into_iter()
        .enumerate()
        {
            let failed = matches!(
                first,
                "App replay incomplete" | "Replay mismatch." | "Gate failed."
            );
            let state = step_state(i, active, failed, task, !self.busy && active == Some(5));
            let current = active == Some(i);
            let dim = state == Step::Skipped;
            let fill = current && i == 5;
            let accent = if state == Step::Failed {
                Color::from_rgb8(242, 115, 92)
            } else {
                MELON
            };
            if i > 0 {
                track = track.push(
                    self.display
                        .text("›")
                        .color(if current { accent } else { DUST })
                        .size(self.display.px(18)),
                );
            }
            let card = column![
                self.display
                    .text(name)
                    .font(Font::with_name("IBM Plex Mono"))
                    .color(if fill {
                        INK
                    } else if current {
                        accent
                    } else if dim {
                        DUST
                    } else {
                        PAPER
                    })
                    .size(self.display.px(16)),
                self.display
                    .text(desc)
                    .size(self.display.px(12))
                    .color(if fill { INK } else { DUST }),
                self.display
                    .text(state.label())
                    .size(self.display.px(12))
                    .color(if fill { INK } else { PAPER })
            ]
            .spacing(4);
            track = track.push(
                container(card)
                    .padding([9, 10])
                    .width(FILL)
                    .style(move |_| container::Style {
                        background: Some(if fill { MELON } else { PANEL }.into()),
                        border: Border::default().rounded(9).width(1.).color(if current {
                            accent
                        } else {
                            Color::from_rgb8(49, 49, 49)
                        }),
                        ..Default::default()
                    }),
            );
        }
        track.into()
    }
    fn receipt(&self) -> Element<'_, Message> {
        let mut content = column![].spacing(18);
        if !self.result.is_empty() {
            let mut lines = self.result.lines();
            let headline = lines.next().unwrap_or("Run report");
            let verified = matches!(
                headline,
                "Recorded cases matched"
                    | "Verified and enabled in the copy"
                    | "Verification passed"
            );
            content = content.push(self.display.small("Run report")).push(
                self.display
                    .text(headline)
                    .font(self.display.bold())
                    .size(self.display.px(26))
                    .color(if verified { MINT } else { MELON }),
            );
            if self.result.lines().any(|l| counts(l).is_some()) {
                content = content.push(proof(self.display, &self.result, false));
            }
            let mut info = column![].spacing(12);
            for line in lines {
                if counts(line).is_some() {
                    continue;
                }
                if let Some(input) = line.strip_prefix("Input: ") {
                    info = info.push(
                        button(self.display.text(if self.show_input {
                            "Hide input"
                        } else {
                            "Show input"
                        }))
                        .padding([6, 12])
                        .style(key(false, false))
                        .on_press(Message::Port(Action::Input)),
                    );
                    if self.show_input {
                        info = info.push(
                            self.display
                                .text(format!("Input: {input}"))
                                .size(self.display.px(15))
                                .color(PAPER)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                        );
                    }
                    continue;
                }
                info = info.push(
                    self.display
                        .text(line)
                        .size(self.display.px(15))
                        .color(PAPER)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                );
            }
            if self.run_dir.is_some() {
                info = info.push(
                    button(self.display.text("Open run folder"))
                        .padding([9, 14])
                        .style(key(true, false))
                        .on_press(Message::Port(Action::Reveal)),
                );
                if !self.note.is_empty() {
                    info = info.push(
                        self.display
                            .text(&self.note)
                            .size(self.display.px(15))
                            .color(MELON),
                    );
                }
            }
            content = content.push(info).push(
                column![
                    button(self.display.text("Copy report"))
                        .padding([10, 18])
                        .style(key(false, false))
                        .on_press(Message::Port(Action::Copy)),
                    button(self.display.text("Copy summary"))
                        .padding([10, 18])
                        .style(key(false, false))
                        .on_press(Message::Port(Action::CopySummary)),
                ]
                .spacing(10),
            );
        } else {
            let prepare = self.agent.is_empty() && !self.custom;
            content = content.push(
                self.display
                    .text(if self.busy {
                        let secs = self.elapsed.as_secs();
                        format!("Running    {:02}:{:02}", secs / 60, secs % 60)
                    } else {
                        "Run preview".to_string()
                    })
                    .size(self.display.px(24))
                    .font(self.display.bold()),
            );
            if self.busy {
                let phase = 1 + ((1.0 - (self.elapsed.as_secs_f64() * 2.8).cos()) * 400.) as u16;
                let bar = row![
                    iced::widget::Space::new().width(Length::FillPortion(phase)),
                    container(iced::widget::Space::new())
                        .height(4)
                        .width(Length::FillPortion(200))
                        .style(|_| container::Style {
                            background: Some(MELON.into()),
                            ..Default::default()
                        }),
                    iced::widget::Space::new().width(Length::FillPortion(802 - phase))
                ];
                content = content.push(container(bar).style(|_| container::Style {
                    background: Some(Color::from_rgb8(53, 53, 53).into()),
                    ..Default::default()
                }));
                let mut log = self.progress.lines();
                content = content.push(
                    self.display
                        .text(log.next().unwrap_or("Working…"))
                        .color(MELON)
                        .size(self.display.px(17)),
                );
                if self.scope == Scope::Function {
                    content = content.push(proof(self.display, &self.progress, true));
                }
                let mut output = column![self.display.label("Run log")].spacing(10);
                for line in log {
                    if counts(line).is_some()
                        || (self.scope == Scope::Function && line.ends_with(" cases recorded"))
                        || line == "Quality gate passed"
                    {
                        continue;
                    }
                    output = output.push(
                        self.display
                            .text(line)
                            .font(Font::with_name("IBM Plex Mono"))
                            .size(self.display.px(13))
                            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                    );
                }
                if !self.hide_log {
                    content = content.push(output).push(self.display.small(
                        "Recent Rust Anything events. The full log stays in the run folder.",
                    ));
                }
                return container(scrollable(content.padding([0, 8])))
                    .style(surface)
                    .height(FILL)
                    .padding(25)
                    .width(Length::FillPortion(2))
                    .into();
            }
            let app = self.scope != Scope::Function;
            let steps = [
                ("Copy project", "Start from the latest Git commit."),
                (
                    "Record behavior",
                    if app {
                        "Run the original repeatedly. Examples alone may cover very little."
                    } else {
                        "Profile the command and save inputs from one function."
                    },
                ),
                if prepare {
                    (
                        "Prepare task",
                        "Write TASK.md for your coding tool. No agent starts.",
                    )
                } else {
                    (
                        "Port to Rust",
                        if app {
                            "Build a standalone Rust app in a second copy."
                        } else {
                            "Let the selected tool edit the function in the copy."
                        },
                    )
                },
                (
                    if app {
                        "Review coverage"
                    } else {
                        "Replay and measure"
                    },
                    if app {
                        "Compare recorded cases. Your original stays in place."
                    } else {
                        "Check outputs and speed before switching on the port."
                    },
                ),
            ];
            for (i, (title, detail)) in
                steps
                    .iter()
                    .copied()
                    .enumerate()
                    .take(if prepare { 3 } else { 4 })
            {
                content = content.push(
                    row![
                        self.display
                            .text(format!("{:02}", i + 1))
                            .size(self.display.px(14))
                            .font(Font::with_name("IBM Plex Mono"))
                            .color(MELON),
                        column![self.display.label(title), self.display.small(detail)]
                            .spacing(5)
                            .width(FILL)
                    ]
                    .spacing(16),
                );
            }
            content = content.push(self.display.small("Only run trusted code. The copy runs with your permissions and can access other files."));
        }
        container(scrollable(content.padding([0, 8])))
            .style(surface)
            .height(FILL)
            .padding(25)
            .width(Length::FillPortion(2))
            .into()
    }
}
#[derive(Debug, Clone)]
enum Action {
    Display(Display),
    JsonByValue(bool),
    Settings,
    Pipeline(bool),
    Log(bool),
    Tick,
    Browse,
    Folder(Option<PathBuf>),
    Workload(String),
    Progress(String),
    Function(String),
    Scope(Scope),
    Agent(&'static str),
    Adapter(String),
    SingleAttempt(bool),
    Trust(bool),
    Run,
    Finished(String, Option<PathBuf>),
    Copy,
    Input,
    CopySummary,
    Reveal,
}

#[derive(Default, Clone)]
struct Form {
    display: Display,
    display_unsaved: bool,
    json_by_value: bool,
    settings: bool,
    hide_pipeline: bool,
    hide_log: bool,
    source: Option<PathBuf>,
    snapshot: String,
    workload: String,
    function: String,
    scope: Scope,
    inputs: String,
    progress: String,
    updates: Option<iced::futures::channel::mpsc::UnboundedSender<String>>,
    agent: String,
    custom: bool,
    single_attempt: bool,
    deepseek: bool,
    trusted: bool,
    busy: bool,
    started: Option<std::time::Instant>,
    elapsed: std::time::Duration,
    result: String,
    show_input: bool,
    run_dir: Option<PathBuf>,
    note: String,
}

fn open_command(dir: &Path) -> (&'static str, Vec<std::ffi::OsString>) {
    let program = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    (program, vec![dir.as_os_str().to_owned()])
}

fn reveal_plan(dir: Option<&Path>) -> Result<(&'static str, Vec<std::ffi::OsString>), String> {
    match dir {
        Some(dir) if dir.is_dir() => Ok(open_command(dir)),
        Some(_) => Err("The run folder no longer exists.".into()),
        None => Err("There is no run folder to open.".into()),
    }
}

impl Form {
    fn update(&mut self, Message::Port(action): Message) -> Task<Message> {
        let form = self;
        match action {
            Action::Display(display) => {
                form.display = display;
                form.display_unsaved =
                    Display::path().is_none_or(|path| display.save(&path).is_err());
            }
            Action::Settings => form.settings = !form.settings,
            Action::Pipeline(show) => form.hide_pipeline = !show,
            Action::Log(show) => form.hide_log = !show,
            Action::Tick => {
                if let Some(start) = form.started {
                    form.elapsed = start.elapsed();
                }
            }
            Action::Finished(report, dir) => {
                form.settings = false;
                form.busy = false;
                form.started = None;
                form.result = report;
                form.run_dir = dir;
                form.note.clear();
                form.show_input = false;
            }
            Action::Progress(step) => form.progress = step,
            _ if form.busy => {}
            Action::JsonByValue(value) => {
                if form.scope != Scope::Function && form.json_by_value != value {
                    form.json_by_value = value;
                    form.reset();
                }
            }
            Action::Scope(mode) => {
                if mode != form.scope {
                    form.json_by_value = false;
                }
                if form.workload == "go test -run XXX -bench . ." && mode != Scope::Function {
                    form.workload = "go run .".into();
                }
                form.scope = mode;
                form.reset();
            }
            Action::Function(value) => {
                if form.scope == Scope::Function {
                    form.function = value;
                } else {
                    form.inputs = value;
                }
                form.reset();
            }
            Action::Browse => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Choose a trusted Git project")
                            .pick_folder()
                            .await
                            .map(|p| p.path().to_owned())
                    },
                    |dir| Message::Port(Action::Folder(dir)),
                );
            }
            Action::Folder(Some(path)) => {
                let workload = if form.scope != Scope::Function && path.join("go.mod").is_file() {
                    "go run .".into()
                } else {
                    suggest(&path).to_string()
                };
                *form = Form {
                    workload,
                    scope: form.scope,
                    snapshot: snapshot(&path),
                    source: Some(path),
                    display: form.display,
                    display_unsaved: form.display_unsaved,
                    hide_pipeline: form.hide_pipeline,
                    hide_log: form.hide_log,
                    single_attempt: form.single_attempt,
                    ..Default::default()
                }
            }
            Action::Folder(None) => {}
            Action::Workload(value) => {
                form.workload = value;
                form.reset();
            }
            Action::Agent(agent) => {
                form.custom = agent == "custom";
                form.deepseek = agent == "deepseek";
                form.agent = if form.custom || form.deepseek {
                    String::new()
                } else {
                    agent.to_string()
                };
                form.reset();
            }
            Action::Adapter(value) => {
                form.agent = value;
                form.reset();
            }
            Action::SingleAttempt(value) => {
                form.single_attempt = value;
                form.reset();
            }
            Action::Trust(value) => {
                form.trusted = value;
                if let Some(p) = form.source.as_deref().filter(|_| value) {
                    form.snapshot = snapshot(p);
                }
            }
            Action::Reveal => {
                form.note = match reveal_plan(form.run_dir.as_deref()) {
                    Ok((program, args)) => match Command::new(program).args(args).spawn() {
                        Ok(_) => String::new(),
                        Err(e) => format!("Could not open the run folder. {e}"),
                    },
                    Err(e) => e,
                };
            }
            Action::Input => form.show_input = !form.show_input,
            Action::Copy => return iced::clipboard::write(form.copy_text()),
            Action::CopySummary => return iced::clipboard::write(shareable(&form.result)),
            Action::Run if form.trusted => {
                let mut request = form.clone();
                form.progress = "Copying the latest commit…".into();
                form.settings = false;
                form.busy = true;
                form.started = Some(std::time::Instant::now());
                form.elapsed = Default::default();
                form.reset();
                let Some(home) = dirs::data_local_dir() else {
                    form.settings = false;
                    form.busy = false;
                    form.started = None;
                    form.result = "No local data folder available.".into();
                    return Task::none();
                };
                let dest = home.join("Rustify RA").join("ports");
                let (tx, rx) = iced::futures::channel::mpsc::unbounded();
                request.updates = Some(tx);
                let (finish, done) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let mut kept = None;
                    let report = request
                        .start(&dest, &mut kept)
                        .unwrap_or_else(|e| format!("Stopped. {e}"));
                    let _ = finish.send((report, kept));
                });
                use iced::futures::StreamExt;
                let final_report = iced::futures::stream::once(async move {
                    let (report, dir) = done
                        .await
                        .unwrap_or_else(|_| ("Runner stopped unexpectedly.".into(), None));
                    Action::Finished(report, dir)
                });
                return Task::run(rx.map(Action::Progress).chain(final_report), Message::Port);
            }
            Action::Run => {}
        }
        Task::none()
    }
}

fn snapshot(dir: &Path) -> String {
    let git = |args: &[&str]| {
        Command::new("git")
            .current_dir(dir)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let Some(sha) = git(&["rev-parse", "--short", "HEAD"]) else {
        return String::new();
    };
    let status = git(&["status", "--porcelain"]).unwrap_or_default();
    let (mut staged, mut unstaged, mut untracked) = (0, 0, 0);
    for line in status.lines().filter(|l| !l.starts_with("!!")) {
        let b = line.as_bytes();
        if line.starts_with("??") {
            untracked += 1;
        } else {
            staged += usize::from(b[0] != b' ');
            unstaged += usize::from(b.get(1).is_some_and(|c| *c != b' '));
        }
    }
    let head = format!("Testing commit {}.", sha.trim());
    let parts: Vec<_> = [
        (staged, "staged"),
        (unstaged, "unstaged"),
        (untracked, "untracked"),
    ]
    .iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, k)| format!("{n} {k}"))
    .collect();
    if parts.is_empty() {
        format!("{head} No uncommitted changes.")
    } else {
        format!(
            "{head} Warning: uncommitted changes are not in the copy ({}). Commit them to test them.",
            parts.join(", ")
        )
    }
}

fn suggest(dir: &Path) -> &'static str {
    if dir.join("main.py").is_file() {
        "python3 main.py"
    } else if dir.join("main.js").is_file() {
        "node main.js"
    } else if dir.join("index.js").is_file() {
        "node index.js"
    } else if dir.join("go.mod").is_file() {
        "go test -run XXX -bench . ."
    } else {
        ""
    }
}

fn runtime_note(command: &str, path: &std::ffi::OsStr) -> Option<Result<PathBuf, String>> {
    let first = shlex::split(command)?.into_iter().next()?;
    let (name, hint) = match first.as_str() {
        "python3" | "python" => (first.as_str(), "Python 3"),
        "node" => ("node", "Node.js"),
        "go" => ("go", "Go"),
        "ruby" => ("ruby", "Ruby"),
        "java" => ("java", "Java"),
        _ => return None,
    };
    Some(which_in(name, path).ok_or_else(|| {
        format!("{name} was not found on PATH. Install {hint}, then restart Rustify, or enter another command.")
    }))
}

fn stage_of(line: &str) -> &'static str {
    match line {
        l if l.starts_with("profiled") => "Building the bridge…",
        l if l.starts_with("bridged") => "Recording original behavior…",
        l if l.starts_with("recorded") => "Preparing the port…",
        l if l.starts_with("handing") => "Writing and building the Rust port…",
        l if l.starts_with("diff:") => "Checking replay and quality gates…",
        l if l.starts_with("gate passed") => "Benchmarking the port…",
        _ => "Running Rust Anything…",
    }
}

// Exclude raw commands, paths and agent output from the live display.
fn event_of(event: &str) -> Option<String> {
    Some(if event.starts_with("profiled") {
        "Profile complete".to_owned()
    } else if event.starts_with("bridged") {
        "Bridge created".to_owned()
    } else if event.starts_with("handing") {
        "Task sent to adapter".to_owned()
    } else if event.starts_with("gate passed") {
        "Quality gate passed".to_owned()
    } else if let Some(n) = event
        .strip_prefix("captured ")
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse::<u64>().ok())
    {
        format!("{n} workload calls captured")
    } else if let Some(n) = event
        .strip_prefix("recorded ")
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse::<u64>().ok())
    {
        format!("{n} cases recorded")
    } else if let Some((a, b)) = event
        .strip_prefix("diff: ")
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.split_once('/'))
        .and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?)))
    {
        format!("{a}/{b} cases matched")
    } else {
        return None;
    })
}

#[cfg(test)]
fn progress(folder: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = fs::File::open(folder.join("run.log")).ok()?;
    let pos = file.metadata().ok()?.len().saturating_sub(8192);
    file.seek(SeekFrom::Start(pos)).ok()?;
    let mut buf = Vec::new();
    file.take(8192).read_to_end(&mut buf).ok()?;
    let log = String::from_utf8_lossy(&buf);
    let line = log.lines().rev().find_map(|l| l.strip_prefix("go: "))?;
    let mut events = vec![stage_of(line).to_owned()];
    for event in log.lines().rev().filter_map(|l| l.strip_prefix("go: ")) {
        events.extend(event_of(event));
        if events.len() == 9 {
            break;
        }
    }
    Some(events.join("\n"))
}

/// Reads run.log once, remembering the offset, the unfinished last line and the
/// newest stage and events, so each poll only touches the bytes added since.
#[derive(Default)]
struct LogTail {
    pos: u64,
    rest: Vec<u8>,
    stage: Option<&'static str>,
    events: std::collections::VecDeque<String>,
}

impl LogTail {
    fn poll(&mut self, folder: &Path) -> Option<String> {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = fs::File::open(folder.join("run.log")).ok()?;
        if file.metadata().ok()?.len() < self.pos {
            *self = Self::default();
        }
        file.seek(SeekFrom::Start(self.pos)).ok()?;
        let mut buf = std::mem::take(&mut self.rest);
        self.pos += file.read_to_end(&mut buf).ok()? as u64;
        let end = buf.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        self.rest = buf.split_off(end);
        if self.rest.len() > 1 << 20 {
            self.rest.clear();
        }
        for line in String::from_utf8_lossy(&buf).lines() {
            let Some(event) = line.strip_prefix("go: ") else {
                continue;
            };
            self.stage = Some(stage_of(event));
            if let Some(e) = event_of(event) {
                self.events.push_front(e);
                self.events.truncate(8);
            }
        }
        let stage = self.stage?;
        Some(
            std::iter::once(stage)
                .chain(self.events.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }
}

impl Form {
    fn reset(&mut self) {
        self.trusted = false;
        self.result.clear();
        self.run_dir = None;
        self.note.clear();
    }

    fn controls(&self) -> Element<'_, Message> {
        let msg = Message::Port;
        let prepare = self.agent.is_empty() && !self.custom;
        let path = self
            .source
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "or drop a Git folder here".into());
        let folder = row![
            button(self.display.text(if self.source.is_some() {
                "Change folder"
            } else {
                "Choose folder"
            }))
            .padding([11, 16])
            .style(key(false, false))
            .on_press_maybe((!self.busy).then_some(msg(Action::Browse))),
            self.display
                .text(path)
                .size(self.display.px(14))
                .color(DUST)
                .width(FILL)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        ]
        .align_y(Alignment::Center)
        .spacing(14);
        let folder = column![folder, self.display.small(&self.snapshot)].spacing(6);
        let app = self.scope != Scope::Function;
        let mut modes = row![].spacing(6);
        for (mode, title) in [
            (Scope::Function, "Function"),
            (Scope::Cli, "Whole CLI app"),
            (Scope::Http, "HTTP server"),
        ] {
            modes = modes.push(
                button(self.display.text(title))
                    .padding([8, 12])
                    .style(key(mode == self.scope, false))
                    .on_press_maybe((!self.busy).then_some(msg(Action::Scope(mode)))),
            );
        }
        let inputs = row![
            text_input("python3 main.py", &self.workload)
                .width(Length::FillPortion(3))
                .font(Font::with_name("IBM Plex Mono"))
                .size(self.display.px(14))
                .padding(13)
                .on_input_maybe((!self.busy).then_some(|s| Message::Port(Action::Workload(s)))),
            text_input(
                if app {
                    "Cases.jsonl (optional)"
                } else {
                    "Function (optional)"
                },
                if app { &self.inputs } else { &self.function }
            )
            .padding(13)
            .size(self.display.px(14))
            .font(self.display.family.font())
            .width(Length::FillPortion(2))
            .on_input_maybe((!self.busy).then_some(|s| Message::Port(Action::Function(s))))
        ]
        .spacing(10);
        let mut agents = row![].spacing(7);
        let mut second = row![].spacing(7);
        for (id, name) in [
            ("", "Task only"),
            ("claude", "Claude Code"),
            ("codex", "Codex"),
            ("opencode", "OpenCode"),
            ("deepseek", "DeepSeek"),
            ("custom", "Local adapter"),
        ] {
            let active = if self.deepseek {
                id == "deepseek"
            } else if self.custom {
                id == "custom"
            } else {
                self.agent == id
            };
            let icon: Option<&'static [u8]> = match id {
                "claude" => Some(include_bytes!("../assets/tools/claudecode-color.png")),
                "codex" => Some(include_bytes!("../assets/tools/codex.png")),
                "deepseek" => Some(include_bytes!("../assets/tools/deepseek-color.png")),
                "opencode" => Some(include_bytes!("../assets/tools/opencode.png")),
                _ => None,
            };
            let mut face = row![].align_y(Alignment::Center).spacing(6);
            if let Some(data) = icon {
                face = face.push(
                    iced::widget::image(iced::widget::image::Handle::from_bytes(data))
                        .width(23)
                        .height(23),
                );
            }
            let choice = button(face.push(self.display.text(name).size(self.display.px(14))))
                .width(FILL)
                .style(key(active, false))
                .padding([7, 8])
                .on_press_maybe((!self.busy).then_some(msg(Action::Agent(id))));
            if matches!(id, "opencode" | "deepseek" | "custom") {
                second = second.push(choice);
            } else {
                agents = agents.push(choice);
            }
        }
        let mut tools = column![self.display.label("Coding tool"), agents, second].spacing(10);
        if self.custom {
            tools = tools.push(
                text_input("Adapter executable on PATH", &self.agent)
                    .font(self.display.family.font())
                    .size(self.display.px(16))
                    .padding(11)
                    .on_input_maybe((!self.busy).then_some(|s| Message::Port(Action::Adapter(s)))),
            );
        }
        if app && !prepare {
            tools = tools.push(
                checkbox(self.single_attempt)
                    .font(self.display.family.font())
                    .label("Stop after one attempt (no automatic repairs)")
                    .text_size(self.display.px(14))
                    .on_toggle_maybe(
                        (!self.busy).then_some(|v| Message::Port(Action::SingleAttempt(v))),
                    ),
            );
        }
        tools = tools.push(self.display.small(if app && !prepare {
            if self.single_attempt {
                "One attempt. Your tool can send code to its provider and incur charges. Rustify builds and runs generated code."
            } else {
                "Up to 3 attempts. Your tool can send code and replay differences to its provider and incur charges. Rustify builds and runs generated code."
            }
        } else if self.deepseek {
            "Manual handoff. Review TASK.md before sharing it with DeepSeek. No files are sent automatically."
        } else if prepare {
            "Inspect the generated task before choosing an agent."
        } else {
            "Up to three turns. Your tool can run commands, send code to its provider and incur charges."
        }));
        let valid = self.trusted
            && self.source.is_some()
            && !self.workload.trim().is_empty()
            && !self.busy
            && (!self.custom || !self.agent.is_empty());
        let run = button(
            self.display
                .text(if self.busy {
                    "Working…"
                } else if self.deepseek {
                    "Prepare DeepSeek task"
                } else if prepare {
                    "Prepare Rust task"
                } else {
                    if app {
                        "Migrate app and replay"
                    } else {
                        "Port and verify"
                    }
                })
                .size(self.display.px(16))
                .font(self.display.bold())
                .center()
                .width(FILL),
        )
        .padding(14)
        .width(FILL)
        .style(key(false, true))
        .on_press_maybe(valid.then_some(msg(Action::Run)));
        column![
            modes,
            column![self.display.label("Project"), folder].spacing(10),
            column![
                self.display.label("Workload"),
                inputs,
                self.display.small(match self.scope {
                    Scope::Cli =>
                        "Enter the CLI command. Add committed JSONL cases for broader coverage.",
                    Scope::Http =>
                        "Start a server that reads PORT. Add JSONL requests for your routes.",
                    Scope::Function =>
                        "Use a command that exercises the function in a fresh clone.",
                }),
                column(
                    match runtime_note(&self.workload, &tool_path()) {
                        Some(Ok(p)) => Some(
                            self.display
                                .text(format!("Runtime: {}", p.display()))
                                .size(self.display.px(14))
                                .color(DUST)
                        ),
                        Some(Err(e)) =>
                            Some(self.display.text(e).size(self.display.px(14)).color(MELON)),
                        None => None,
                    }
                    .map(Element::from)
                )
            ]
            .spacing(9),
            preview(&self.workload)
                .into_iter()
                .fold(column![].spacing(4), |c, l| {
                    let warn = l.starts_with("Warning");
                    c.push(
                        self.display
                            .text(l)
                            .size(self.display.px(14))
                            .font(Font::with_name("IBM Plex Mono"))
                            .color(if warn { MELON } else { PAPER }),
                    )
                }),
            app.then(|| column![
                checkbox(self.json_by_value)
                    .font(self.display.family.font())
                    .text_size(self.display.px(16))
                    .label("Compare JSON by value")
                    .on_toggle_maybe(
                        (!self.busy).then_some(|v| Message::Port(Action::JsonByValue(v)))
                    ),
                self.display
                    .small("Ignore object key order and spacing. Array order still matters.")
            ]
            .spacing(5)),
            tools,
            column![
                checkbox(self.trusted)
                    .font(self.display.family.font())
                    .label("I trust this project and approve the command and tool.")
                    .text_size(self.display.px(14))
                    .on_toggle_maybe((!self.busy).then_some(|v| Message::Port(Action::Trust(v)))),
                run
            ]
            .spacing(15)
        ]
        .padding([0, 5])
        .spacing(16)
        .into()
    }
    fn start(&self, dest: &Path, kept: &mut Option<PathBuf>) -> Result<String, String> {
        let tool = which("rust-anything").ok_or(
            "Install Rust Anything with cargo install rust-anything, then restart Rustify.",
        )?;
        if self.custom
            && (self.agent.is_empty()
                || self.agent.starts_with(['-', '.'])
                || !self
                    .agent
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
                || matches!(self.agent.as_str(), "claude" | "codex" | "opencode"))
        {
            return Err(
                "Enter one adapter name on PATH without arguments, or select a built-in agent."
                    .into(),
            );
        }
        if !self.agent.is_empty() && which(&self.agent).is_none() {
            return Err(format!("Install {} and sign in first.", self.agent));
        }
        self.launch_kept(dest, &tool, kept)
    }

    #[cfg(test)]
    fn launch(&self, dest: &Path, tool: &Path) -> Result<String, String> {
        self.launch_kept(dest, tool, &mut None)
    }

    fn launch_kept(
        &self,
        dest: &Path,
        tool: &Path,
        kept: &mut Option<PathBuf>,
    ) -> Result<String, String> {
        if !self.trusted {
            return Err("Confirm the workload first.".into());
        }
        let source = self
            .source
            .as_ref()
            .ok_or("Choose a project.")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !source.is_dir() || !source.join(".git").exists() {
            return Err("Choose the root of a local Git project with a commit.".into());
        }
        let args = shlex::split(&self.workload)
            .filter(|a| a.first().is_some_and(|s| !s.is_empty()))
            .ok_or("Check the command and its quotes.")?;
        if let Some(Err(e)) = runtime_note(&self.workload, &tool_path()) {
            return Err(e);
        }
        if Command::new("git")
            .current_dir(&source)
            .args(["rev-parse", "--verify", "-q", "HEAD"])
            .output()
            .is_ok_and(|o| o.status.code() == Some(1))
        {
            return Err("This repository has no commit yet. Run git add -A, then git commit -m \"First commit\", and choose it again.".into());
        }
        fs::create_dir_all(dest).map_err(|e| e.to_string())?;
        let dir = tempfile::Builder::new()
            .prefix("port-")
            .tempdir_in(dest)
            .map_err(|e| e.to_string())?;
        let repo = dir.path().join("source");
        let output = Command::new("git")
            .args(["clone", "--no-local", "--depth=1", "--no-tags", "--"])
            .arg(source)
            .arg(&repo)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("Git clone failed. {e}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).into_owned());
        }
        if !repo.join(".git/HEAD").is_file()
            || !Command::new("git")
                .current_dir(&repo)
                .args(["rev-parse", "--verify", "HEAD"])
                .output()
                .is_ok_and(|o| o.status.success())
        {
            return Err("Commit your source before running.".into());
        }
        if self.scope != Scope::Function {
            let root = dir.keep();
            *kept = Some(root.clone());
            return whole::run(self, root, tool, &args);
        }
        let log = fs::File::create(dir.path().join("run.log")).map_err(|e| e.to_string())?;
        let report = fs::File::create(dir.path().join("report.json")).map_err(|e| e.to_string())?;
        let mut cmd = Command::new(tool);
        cmd.env("PATH", tool_path())
            .current_dir(&repo)
            .args(["go", "--json"]);
        if !self.function.trim().is_empty() {
            cmd.args(["--function", self.function.trim()]);
        }
        if !self.agent.is_empty() {
            let agent = if !self.custom && self.agent == "opencode" {
                "opencode run"
            } else {
                &self.agent
            };
            cmd.args(["--agent", agent]);
        }
        let mut child = cmd
            .arg("--")
            .args(args)
            .stdin(Stdio::null())
            .stderr(log)
            .stdout(report)
            .spawn()
            .map_err(|e| format!("Could not start Rust Anything. {e}"))?;
        let folder = dir.keep();
        *kept = Some(folder.clone());
        if let Some(tx) = &self.updates {
            let mut last = String::new();
            let mut tail = LogTail::default();
            let _ = tx.unbounded_send("Profiling the workload…".into());
            while matches!(child.try_wait(), Ok(None)) {
                if let Some(stage) = tail.poll(&folder)
                    && stage != last
                {
                    last = stage.clone();
                    let _ = tx.unbounded_send(stage);
                }
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        }
        let status = child
            .wait()
            .map_err(|e| format!("{e} in {}", folder.display()))?;
        let shown = report_text(status.success(), &folder.join("report.json"));
        Ok(format!(
            "{shown}\nFiles and run.log in {}",
            folder.display()
        ))
    }
}

fn report_text(ok: bool, path: &Path) -> String {
    match read_report(path, &["stage"]) {
        Ok(data) => summary(ok, &data),
        Err(why) => format!("No verified result. {why}"),
    }
}

fn read_report(path: &Path, need: &[&str]) -> Result<serde_json::Value, String> {
    let bytes = fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "The report was not written. Check run.log.".to_string(),
        _ => format!("The report could not be read: {e}. Check run.log."),
    })?;
    parse_report(&bytes, need)
}

fn parse_report(bytes: &[u8], need: &[&str]) -> Result<serde_json::Value, String> {
    let data: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|e| format!("The report is malformed or cut off ({e}). Check run.log."))?;
    let missing: Vec<_> = need
        .iter()
        .copied()
        .filter(|k| data.get(k).is_none())
        .collect();
    if !data.is_object() || !missing.is_empty() {
        return Err(format!(
            "The report is incomplete, missing {}. Check run.log.",
            missing.join(", ")
        ));
    }
    Ok(data)
}

fn summary(ok: bool, data: &serde_json::Value) -> String {
    let stage = data["stage"].as_str().unwrap_or("");
    let matched = data["matched"].as_u64();
    let cases = data["cases"].as_u64();
    let verified = ok && cases.is_some_and(|n| n > 0) && cases == matched;
    let title = match stage {
        "on" if verified => "Verified and enabled in the copy",
        "passed" if verified => "Verification passed",
        "waiting_for_port" if ok => "Task prepared. No port verified yet.",
        "slower" => "Slower than the original. Left off.",
        "thin" => "Too few recorded inputs.",
        "mismatch" => "Replay mismatch.",
        "gate_failed" => "Gate failed.",
        "setup" => "Setup needed.",
        _ => {
            return "No verified result. Check run.log and the installed Rust Anything version."
                .into();
        }
    };
    let mut lines = vec![title.to_string()];
    if let Some(name) = data["pick"]["function"].as_str() {
        lines.push(format!("Function: {name}"));
    }
    if let (Some(m), Some(c)) = (matched, cases) {
        lines.push(format!("{m}/{c} recorded calls matched."));
    }
    if let Some(facts) = data["recording"].as_object() {
        let count = |k: &str| facts.get(k).and_then(|v| v.as_u64());
        match (count("generated"), count("captured")) {
            (Some(g), c) => {
                let c = c.unwrap_or(0);
                lines.push(format!("{g} generated inputs · {c} workload calls"));
                if c == 0 {
                    lines.push("Warning: no workload calls were captured, so these cases do not show real usage.".into());
                }
            }
            (None, Some(c)) => lines.push(format!("{c} workload calls")),
            (None, None) => {}
        }
    }
    if let Some(errors) = data["failed_checks"].as_array() {
        lines.extend(
            errors
                .iter()
                .filter_map(|e| e.as_str())
                .take(4)
                .map(String::from),
        );
    }
    let speed = data["speedup"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0);
    match speed {
        Some(x) if x < 1.0 && (verified || stage == "slower") => {
            lines.push(format!("Slower than the original in this run: {x:.2}×"))
        }
        Some(x) if verified => lines.push(format!("Function speedup in this run: {x:.2}×")),
        None if verified => lines.push(
            "Performance was not measured. Matching outputs do not show it is faster.".into(),
        ),
        _ => {}
    }
    for key in ["task", "next"] {
        if let Some(s) = data[key].as_str() {
            lines.push(s.to_string());
        }
    }
    lines.join("\n")
}

const TITLES: [&str; 11] = [
    "Verified and enabled in the copy",
    "Verification passed",
    "Task prepared. No port verified yet.",
    "Slower than the original. Left off.",
    "Too few recorded inputs.",
    "Replay mismatch.",
    "Gate failed.",
    "Setup needed.",
    "Recorded cases matched",
    "App replay incomplete",
    "No verified result. Check run.log and the installed Rust Anything version.",
];

fn shareable(report: &str) -> String {
    let mut lines = Vec::new();
    if let Some(title) = report.lines().next().filter(|t| TITLES.contains(t)) {
        lines.push(title.to_string());
    }
    if let Some((m, c)) = report.lines().find_map(counts) {
        lines.push(format!("{m}/{c} recorded calls matched."));
    }
    let speed = report
        .lines()
        .find_map(|l| {
            l.strip_prefix("Function speedup in this run: ")?
                .strip_suffix('×')?
                .parse::<f64>()
                .ok()
        })
        .filter(|v| v.is_finite() && *v > 0.0);
    if let Some(speed) = speed {
        lines.push(format!("Function speedup in this run: {speed:.2}×"));
    }
    lines.join("\n")
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Done,
    Current,
    Failed,
    Skipped,
    Pending,
}

impl Step {
    fn label(self) -> &'static str {
        match self {
            Step::Done => "[x] Done",
            Step::Current => "[>] Now",
            Step::Failed => "[!] Failed",
            Step::Skipped => "[-] Skipped",
            Step::Pending => "[ ] Pending",
        }
    }
}

fn step_state(i: usize, active: Option<usize>, failed: bool, task: bool, finished: bool) -> Step {
    match active {
        _ if task && i > 3 => Step::Skipped,
        Some(a) if i == a && failed => Step::Failed,
        Some(a) if i == a && finished => Step::Done,
        Some(a) if i == a => Step::Current,
        Some(a) if i < a => Step::Done,
        _ => Step::Pending,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn snapshot_shows_commit_and_each_dirty_state() {
        let root = tempfile::tempdir().unwrap();
        let d = root.path();
        assert_eq!(snapshot(d), "");
        let git = |args: &[&str]| {
            let o = Command::new("git")
                .current_dir(d)
                .args([
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(o.status.success());
            String::from_utf8(o.stdout).unwrap()
        };
        git(&["init", "-q"]);
        assert_eq!(snapshot(d), "");
        fs::write(d.join("a.txt"), "1").unwrap();
        fs::write(d.join("b.txt"), "1").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "one"]);
        let sha = git(&["rev-parse", "--short", "HEAD"]);
        let head = format!("Testing commit {}.", sha.trim());
        assert_eq!(snapshot(d), format!("{head} No uncommitted changes."));
        let warn = |n: &str| {
            format!(
                "{head} Warning: uncommitted changes are not in the copy ({n}). Commit them to test them."
            )
        };
        fs::write(d.join("new.txt"), "x").unwrap();
        assert_eq!(snapshot(d), warn("1 untracked"));
        fs::write(d.join("a.txt"), "2").unwrap();
        assert_eq!(snapshot(d), warn("1 unstaged, 1 untracked"));
        git(&["add", "a.txt"]);
        assert_eq!(snapshot(d), warn("1 staged, 1 untracked"));
        fs::write(d.join("a.txt"), "3").unwrap();
        fs::write(d.join("b.txt"), "2").unwrap();
        assert_eq!(snapshot(d), warn("1 staged, 2 unstaged, 1 untracked"));
        let before = git(&["status", "--porcelain"]);
        snapshot(d);
        assert_eq!(git(&["status", "--porcelain"]), before);
    }
    #[test]
    fn shareable_summary_keeps_only_stage_counts_and_speed() {
        let data = json!({
            "stage": "on", "cases": 22, "matched": 22, "speedup": 3.5,
            "pick": {"function": "/Users/example/secret-project/parse"},
            "task": r"Prompt: rewrite C:\Users\example\x with API_KEY=dummy-value",
            "next": "cd /home/example/work",
            "failed_checks": ["/Users/example/secret-project failed"],
        });
        let report = format!(
            "{}\nFiles and run.log in /Users/example/secret-project/run\nRun folder: C:/Users/example/x",
            summary(true, &data)
        );
        let out = shareable(&report);
        assert_eq!(
            out,
            "Verified and enabled in the copy\n22/22 recorded calls matched.\nFunction speedup in this run: 3.50×"
        );
        for secret in [
            "example",
            "secret-project",
            "Prompt",
            "API_KEY",
            "dummy-value",
            "run.log",
            "/Users",
            "/home",
            "C:",
            "\\",
        ] {
            assert!(!out.contains(secret), "{secret}");
        }
        let odd = "Prompt: /Users/example/x\n3/4 cases matched\nAPI_KEY=dummy-value";
        assert_eq!(shareable(odd), "3/4 recorded calls matched.");
        assert_eq!(shareable(""), "");
    }

    #[test]
    fn suggestions_and_live_progress_are_read_only() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(suggest(root.path()), "");
        fs::write(root.path().join("main.js"), "").unwrap();
        assert_eq!(suggest(root.path()), "node main.js");
        fs::write(
            root.path().join("run.log"),
            "go: profiled something\ngo: gate passed\n",
        )
        .unwrap();
        assert_eq!(
            progress(root.path()).unwrap(),
            "Benchmarking the port…\nQuality gate passed\nProfile complete"
        );
        fs::write(
            root.path().join("run.log"),
            "go: captured 1000 real calls\nsecret\ngo: diff: 1211/1211 cases match\n",
        )
        .unwrap();
        assert_eq!(
            progress(root.path()).unwrap(),
            "Checking replay and quality gates…\n1211/1211 cases matched\n1000 workload calls captured"
        );
    }
    fn append(dir: &Path, bytes: &[u8]) {
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("run.log"))
            .unwrap();
        f.write_all(bytes).unwrap();
    }
    fn big_log(n: usize) -> String {
        let mut log = String::new();
        for i in 0..n {
            log += &format!("noise line {i} héllo wörld {}\n", "x".repeat(40));
            log += &match i % 4 {
                0 => format!("go: captured {i} real calls\n"),
                1 => format!("go: recorded {i} cases\n"),
                2 => format!("go: diff: {i}/{i} cases match\n"),
                _ => "go: something else\n".to_owned(),
            };
        }
        log + "go: gate passed\n"
    }
    #[test]
    fn incremental_progress_keeps_partial_lines_and_split_chars() {
        let root = tempfile::tempdir().unwrap();
        let mut tail = LogTail::default();
        assert_eq!(tail.poll(root.path()), None);
        let bytes = "go: captured 7 réal calls\n".as_bytes();
        let cut = bytes.iter().position(|&b| b == 0xC3).unwrap() + 1;
        append(root.path(), &bytes[..cut]);
        assert_eq!(tail.poll(root.path()), None);
        append(root.path(), &bytes[cut..cut + 3]);
        assert_eq!(tail.poll(root.path()), None);
        append(root.path(), &bytes[cut + 3..]);
        assert_eq!(
            tail.poll(root.path()).unwrap(),
            "Running Rust Anything…\n7 workload calls captured"
        );
        append(root.path(), b"go: gate");
        assert_eq!(tail.poll(root.path()).unwrap().lines().count(), 2);
        append(root.path(), b" passed\r\n");
        assert_eq!(
            tail.poll(root.path()).unwrap(),
            "Benchmarking the port…\nQuality gate passed\n7 workload calls captured"
        );
        assert_eq!(tail.poll(root.path()), progress(root.path()));
    }
    #[test]
    fn incremental_progress_restarts_after_truncation() {
        let root = tempfile::tempdir().unwrap();
        let mut tail = LogTail::default();
        append(
            root.path(),
            b"go: profiled a long first run of the log\ngo: bridged\n",
        );
        assert!(tail.poll(root.path()).unwrap().starts_with("Recording"));
        fs::write(root.path().join("run.log"), "go: handing off\n").unwrap();
        assert_eq!(
            tail.poll(root.path()).unwrap(),
            "Writing and building the Rust port…\nTask sent to adapter"
        );
        fs::write(root.path().join("run.log"), "").unwrap();
        assert_eq!(tail.poll(root.path()), None);
    }
    #[test]
    fn incremental_progress_matches_full_read_on_a_large_log() {
        let root = tempfile::tempdir().unwrap();
        let log = big_log(40_000);
        assert!(log.len() > 3_000_000);
        let mut tail = LogTail::default();
        let mut ends = 0;
        // Uneven chunks that land inside lines and multi-byte chars.
        for chunk in log.as_bytes().chunks(65_537) {
            append(root.path(), chunk);
            tail.poll(root.path());
            ends += 1;
        }
        assert!(ends > 40);
        let full = progress(root.path()).unwrap();
        assert_eq!(tail.poll(root.path()).unwrap(), full);
        assert!(full.starts_with("Benchmarking the port…\nQuality gate passed"));
    }
    #[test]
    fn runtime_is_resolved_or_explained() {
        let bin = tempfile::tempdir().unwrap();
        let path = std::env::join_paths([bin.path()]).unwrap();
        let exe = |n: &str| format!("{n}{}", std::env::consts::EXE_SUFFIX);
        let err = runtime_note("node main.js", &path).unwrap().unwrap_err();
        assert!(err.contains("node was not found") && err.contains("Install Node.js"));
        assert!(runtime_note("python3 main.py", &path).unwrap().is_err());
        fs::write(bin.path().join(exe("node")), "").unwrap();
        let found = runtime_note("node main.js", &path).unwrap().unwrap();
        assert_eq!(found, bin.path().join(exe("node")));
        assert!(runtime_note("python3 main.py", &path).unwrap().is_err());
        assert!(runtime_note("./run-it.sh --fast", &path).is_none());
        assert!(runtime_note("make bench", &path).is_none());
        assert!(runtime_note("node 'unfinished", &path).is_none());
    }
    #[test]
    fn custom_commands_still_launch() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join(".git")).unwrap();
        let form = Form {
            source: Some(root.path().into()),
            workload: "my-own-runner --fast".into(),
            trusted: true,
            ..Default::default()
        };
        let err = form.launch(root.path(), Path::new("unused")).unwrap_err();
        assert!(!err.contains("PATH"));
    }
    #[test]
    fn settings_survive_project_changes() {
        let display = Display {
            family: Family::Plex,
            size: 20,
        };
        let mut f = Form {
            display,
            scope: Scope::Cli,
            json_by_value: true,
            ..Default::default()
        };
        for a in [
            Action::Settings,
            Action::Pipeline(false),
            Action::Log(false),
            Action::Settings,
            Action::Folder(Some(PathBuf::from("demo"))),
        ] {
            let _ = f.update(Message::Port(a));
        }
        assert_eq!(f.display, display);
        assert!(!f.json_by_value);
        assert!(!f.settings && f.hide_pipeline && f.hide_log && !f.trusted);
    }
    #[test]
    fn json_comparison_is_per_scope_and_requires_new_consent() {
        let mut form = Form {
            scope: Scope::Cli,
            trusted: true,
            result: "old".into(),
            ..Default::default()
        };
        assert!(!form.json_by_value);
        let _ = form.update(Message::Port(Action::JsonByValue(true)));
        assert!(form.json_by_value && !form.trusted && form.result.is_empty());
        form.busy = true;
        let _ = form.update(Message::Port(Action::JsonByValue(false)));
        assert!(form.json_by_value);
        form.busy = false;
        let _ = form.update(Message::Port(Action::Scope(Scope::Function)));
        let _ = form.update(Message::Port(Action::JsonByValue(true)));
        assert!(!form.json_by_value);
    }
    #[test]
    fn changing_repairs_requires_approval_and_is_locked_while_busy() {
        let mut form = Form {
            trusted: true,
            ..Form::default()
        };
        assert!(!form.single_attempt);
        let _ = form.update(Message::Port(Action::SingleAttempt(true)));
        assert!(form.single_attempt && !form.trusted);
        form.busy = true;
        let _ = form.update(Message::Port(Action::SingleAttempt(false)));
        assert!(form.single_attempt);
    }
    #[test]
    fn run_folder_opens_directly_with_one_argument() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("my run; echo hi & dir");
        fs::create_dir(&dir).unwrap();
        let (program, args) = reveal_plan(Some(&dir)).unwrap();
        assert!(["/usr/bin/open", "explorer", "xdg-open"].contains(&program));
        assert_eq!(args, vec![dir.as_os_str().to_owned()]);
        fs::remove_dir(&dir).unwrap();
        assert_eq!(
            reveal_plan(Some(&dir)).unwrap_err(),
            "The run folder no longer exists."
        );
        assert!(reveal_plan(None).is_err());
    }
    #[test]
    fn missing_run_folder_shows_a_note_and_a_new_run_clears_it() {
        let mut f = Form {
            run_dir: Some(PathBuf::from("definitely/not/here")),
            result: "x".into(),
            ..Default::default()
        };
        let _ = f.update(Message::Port(Action::Reveal));
        assert_eq!(f.note, "The run folder no longer exists.");
        let _ = f.update(Message::Port(Action::Function("f".into())));
        assert!(f.run_dir.is_none() && f.note.is_empty());
    }
    #[test]
    fn copied_report_keeps_the_input_hidden_until_shown() {
        let mut f = Form {
            result: "App replay incomplete\nFirst mismatch: one, stdout\nInput: secret".into(),
            ..Default::default()
        };
        assert_eq!(
            f.copy_text(),
            "App replay incomplete\nFirst mismatch: one, stdout"
        );
        let _ = f.update(Message::Port(Action::Input));
        assert!(f.copy_text().ends_with("Input: secret"));
        let _ = f.update(Message::Port(Action::Finished("done".into(), None)));
        assert!(!f.show_input);
    }
    #[test]
    fn manual_handoff_never_starts_an_agent() {
        let mut form = Form::default();
        let _ = form.update(Message::Port(Action::Agent("claude")));
        form.trusted = true;
        let _ = form.update(Message::Port(Action::Agent("deepseek")));
        assert!(form.deepseek && form.agent.is_empty() && !form.custom && !form.trusted);
        let _ = form.update(Message::Port(Action::Agent("custom")));
        assert!(form.custom && !form.deepseek);
    }
    #[test]
    fn live_replay_counts() {
        assert_eq!(counts("1211/1211 cases matched"), Some((1211, 1211)));
        assert_eq!(counts("2/3 recorded calls matched."), Some((2, 3)));
        assert_eq!(counts("0/0 cases matched"), None);
        assert_eq!(counts("9/8 cases matched"), None);
        assert_eq!(counts("not a result"), None);
    }
    #[test]
    fn explain_unusable_reports() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("report.json");
        let why = |p: &Path| {
            let shown = report_text(true, p);
            assert_eq!(shown, report_text(false, p));
            assert!(shown.starts_with("No verified result. "), "{shown}");
            assert!(!shown.contains("Verif"));
            shown
        };
        assert!(why(&path).contains("not written"));
        fs::write(&path, r#"{"stage":"on","cases":3,"mat"#).unwrap();
        assert!(why(&path).contains("malformed"));
        fs::write(&path, "").unwrap();
        assert!(why(&path).contains("malformed"));
        for body in ["{}", r#"{"cases":3}"#, "[1]", "7"] {
            fs::write(&path, body).unwrap();
            assert!(why(&path).contains("incomplete, missing stage."), "{body}");
        }
        fs::write(&path, r#"{"stage":"on","cases":3,"matched":3}"#).unwrap();
        let data = read_report(&path, &["stage"]).unwrap();
        assert!(summary(true, &data).contains("3/3"));
        assert!(summary(false, &data).starts_with("No verified"));
        assert!(parse_report(br#"{"total":1}"#, &["total", "passed"]).is_err());
    }
    #[test]
    fn stage_strip_states_read_without_color() {
        let states = |a, failed, task, fin| {
            (0..6)
                .map(|i| step_state(i, a, failed, task, fin).label())
                .collect::<Vec<_>>()
        };
        // Task only, waiting for a manual port: write step is current, review steps skipped.
        assert_eq!(
            states(Some(3), false, true, false),
            [
                "[x] Done",
                "[x] Done",
                "[x] Done",
                "[>] Now",
                "[-] Skipped",
                "[-] Skipped"
            ]
        );
        // Failed replay: earlier steps done, the replay step failed, the review not reached.
        assert_eq!(
            states(Some(4), true, false, false),
            [
                "[x] Done",
                "[x] Done",
                "[x] Done",
                "[x] Done",
                "[!] Failed",
                "[ ] Pending"
            ]
        );
        assert_eq!(states(Some(5), false, false, true)[5], "[x] Done");
        assert_eq!(states(None, false, false, false)[0], "[ ] Pending");
    }
    #[test]
    fn never_report_a_false_pass() {
        for data in [
            json!({}),
            json!({"stage":"on"}),
            json!({"stage":"passed","cases":0,"matched":0}),
            json!({"stage":"on","cases":9,"matched":8}),
        ] {
            assert!(summary(true, &data).starts_with("No verified"));
        }
        let valid = json!({"stage":"on","cases":22,"matched":22});
        assert!(summary(false, &valid).starts_with("No verified"));
        assert!(summary(true, &valid).contains("22/22"));
        assert!(summary(true, &json!({"stage":"waiting_for_port"})).starts_with("Task prepared"));
    }
    #[test]
    fn performance_states_are_separate() {
        let base = json!({"stage":"passed","cases":4,"matched":4});
        let none = summary(true, &base);
        assert!(none.contains("Performance was not measured"));
        assert!(!none.contains("speedup"));
        for bad in [json!(null), json!(0.0), json!(-1.0), json!("fast")] {
            let mut d = base.clone();
            d["speedup"] = bad;
            let out = summary(true, &d);
            assert!(
                out.contains("not measured") && !out.contains("speedup"),
                "{out}"
            );
        }
        let mut slow = json!({"stage":"slower","cases":4,"matched":4,"speedup":0.5});
        let out = summary(true, &slow);
        assert!(out.starts_with("Slower than the original. Left off."));
        assert!(out.contains("Slower than the original in this run: 0.50×"));
        assert!(!out.contains("not measured") && !out.contains("speedup"));
        slow["speedup"] = json!(1.0);
        slow["stage"] = json!("on");
        let fast = summary(
            true,
            &json!({"stage":"on","cases":4,"matched":4,"speedup":2.5}),
        );
        assert!(
            fast.contains("Function speedup in this run: 2.50×") && !fast.contains("not measured")
        );
        assert!(!summary(true, &slow).contains("not measured"));
    }

    #[test]
    fn preview_shows_the_parsed_command() {
        assert!(preview("  ").is_empty());
        assert_eq!(
            preview(r#"python3 "my app.py" 'a b'"#),
            [
                "Runs: \"python3\"",
                "Argument 1: \"my app.py\"",
                "Argument 2: \"a b\""
            ]
        );
        assert_eq!(preview("python3 'unfinished").len(), 1);
        assert!(preview("python3 'unfinished")[0].contains("unmatched quote"));
        assert!(
            preview("go run .")
                .iter()
                .all(|l| !l.starts_with("Warning"))
        );
        assert!(
            preview("python3 'a|b.py'")
                .iter()
                .all(|l| !l.starts_with("Warning"))
        );
        for c in [
            "cat a | grep b",
            "make && make test",
            "ls ; ls",
            "run > out.txt",
            "run 2>&1",
        ] {
            assert!(preview(c).last().unwrap().starts_with("Warning"), "{c}");
        }
    }
    #[test]
    fn separate_generated_from_observed_coverage() {
        let run = |rec: serde_json::Value| {
            summary(
                true,
                &json!({"stage":"on","cases":1211,"matched":1211,"recording":rec}),
            )
        };
        let warning = "Warning: no workload calls were captured";
        let go = run(json!({"cases":1211,"generated":1211,"threw":0}));
        assert!(go.contains("1211/1211 recorded calls matched."));
        assert!(go.contains("1211 generated inputs · 0 workload calls"));
        assert!(go.contains(warning));
        let py = run(json!({"cases":1211,"generated":211,"captured":1000,"threw":0}));
        assert!(py.contains("211 generated inputs · 1000 workload calls"));
        assert!(!py.contains(warning));
        let observed = run(json!({"cases":1000,"captured":1000,"threw":0}));
        assert!(observed.contains("1000 workload calls") && !observed.contains(warning));
        for rec in [
            json!({"cases":1211,"threw":0}),
            json!({}),
            json!({"generated":"x"}),
        ] {
            let text = run(rec);
            assert!(!text.contains("generated inputs") && !text.contains(warning));
        }
        assert!(!summary(true, &json!({"stage":"on","cases":3,"matched":3})).contains(warning));
    }

    #[test]
    fn require_consent_and_a_complete_command() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join(".git")).unwrap();
        let mut form = Form {
            source: Some(root.path().into()),
            workload: "python3 'unfinished".into(),
            ..Default::default()
        };
        let run = |f: &Form| f.launch(root.path(), Path::new("unused")).unwrap_err();
        assert!(run(&form).contains("Confirm"));
        form.trusted = true;
        assert!(run(&form).contains("quotes"));
        form.reset();
        assert!(!form.trusted);
    }

    #[test]
    fn explain_a_repository_without_a_commit() {
        let root = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .current_dir(root.path())
                    .args([
                        "-c",
                        "user.name=Fixture",
                        "-c",
                        "user.email=fixture@example.invalid"
                    ])
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            )
        };
        git(&["init", "-q"]);
        let form = Form {
            source: Some(root.path().into()),
            workload: "python3 main.py".into(),
            trusted: true,
            ..Default::default()
        };
        let ports = tempfile::tempdir().unwrap();
        let run = || form.launch(ports.path(), Path::new("unused")).unwrap_err();
        assert!(run().contains("no commit yet") && run().contains("git commit -m"));
        fs::write(root.path().join("main.py"), "print(1)\n").unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "First commit"]);
        assert!(!run().contains("no commit yet"));
    }

    #[test]
    #[ignore = "requires Git, Python 3, Cargo and RUST_ANYTHING_BIN"]
    fn real_project() {
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("example with spaces");
        fs::create_dir(&src).unwrap();
        let git = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .current_dir(&src)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            )
        };
        git(&["init", "-q"]);
        fs::write(src.join("calc.py"),"def score(s: str) -> int:\n    total = 0\n    for ch in s:\n        total += ord(ch) % 7\n    return total\n").unwrap();
        fs::write(
            src.join("main app.py"),
            "from calc import score\nfor i in range(20000):\n    score('hello world %d' % i)\n",
        )
        .unwrap();
        git(&["add", "."]);
        git(&[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-qm",
            "fixture",
        ]);
        fs::write(src.join("private.txt"), "untracked").unwrap();
        let mut form = Form {
            source: Some(src.clone()),
            trusted: true,
            workload: "python3 'main app.py'".into(),
            ..Default::default()
        };
        let tool = PathBuf::from(std::env::var_os("RUST_ANYTHING_BIN").unwrap());
        let run = |form: &Form| {
            let dest = root.path().join("ports");
            let result = form.launch(&dest, &tool).unwrap();
            println!("{result}");
            for f in fs::read_dir(dest).unwrap() {
                let p = f.unwrap().path();
                assert!(!p.join("source/private.txt").exists());
                if result.starts_with("No verified") {
                    println!("{}", fs::read_to_string(p.join("run.log")).unwrap());
                }
            }
            result
        };
        assert!(run(&form).starts_with("Task prepared"));
        let agent = root.path().join("agent.py");
        fs::write(&agent,r#"import pathlib, sys, subprocess
assert sys.stdin.read()
pathlib.Path("src/port.rs").write_text("pub fn score(s: String) -> Result<i64, String> { Ok(s.chars().map(|c| (c as i64) % 7).sum()) }\n")
subprocess.run(["cargo","fmt"],check=True)
"#).unwrap();
        form.agent = format!("python3 {}", agent.display());
        let outcome = run(&form);
        assert!(
            outcome.starts_with("Verified")
                || outcome.starts_with("Verification passed")
                || outcome.starts_with("Slower"),
            "{outcome}"
        );
        fs::write(&agent,r#"import sys,pathlib
sys.stdin.read()
pathlib.Path("src/port.rs").write_text("pub fn score(_s: String) -> Result<i64, String> { Ok(0) }\n")
"#).unwrap();
        assert!(run(&form).starts_with("Replay mismatch."));
        assert!(!src.join("rust").exists());
    }

    #[test]
    fn custom_agent_rejects_builtin_opencode() {
        let tmp = tempfile::tempdir().unwrap();
        let form = Form {
            custom: true,
            agent: "opencode".into(),
            ..Default::default()
        };
        let err = form.start(tmp.path(), &mut None).unwrap_err();
        assert!(
            err.contains("select a built-in agent")
                || err.contains("Install Rust Anything"),
            "{err}"
        );
    }
}
