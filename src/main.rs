//! Local desktop frontend for Rust Anything.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod assess;
mod colors;
mod display;
mod evidence;
mod export;
mod preview;
mod remember;
mod resolve;
mod routes;
mod timeout;
mod toolchain;
mod uncovered;
mod version;
mod whole;
use display::{Appearance, Display, Family};
use evidence::{Facts, Report};
use iced::widget::{button, checkbox, column, container, pick_list, row, scrollable, text_input};
use iced::{Alignment, Element, Length::Fill as FILL, Task, Theme};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use uncovered::Uncovered;
use whole::Scope;

fn main() -> iced::Result {
    iced::application(
        || {
            let form = Form {
                display: Display::path()
                    .and_then(|p| Display::load(&p))
                    .unwrap_or_default(),
                found: scan(),
                calm: reduce_motion(),
                tool_file: Display::path().map(|p| p.with_file_name("tool.json")),
                runs_home: load_runs_home(),
                assess: assess::State {
                    key: assess::load_key(),
                    ..Default::default()
                },
                ..Default::default()
            }
            .load_layout()
            .restore_tool()
            .with_runs();
            (
                form,
                Task::batch([
                    background(version::probe, Action::Version),
                    iced::system::theme().map(|mode| Message::Port(Action::SystemTheme(mode))),
                ]),
            )
        },
        Form::update,
        Form::view,
    )
    .title("Rustify")
    .theme(|form: &Form| theme(form.display))
    .subscription(|form: &Form| {
        let events =
            iced::event::listen_with(|event, status, _| match event {
                // Keyboard focus for the port form. Keys a text field used are left alone.
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(named),
                    modifiers,
                    ..
                }) if status == iced::event::Status::Ignored
                    && !modifiers.command()
                    && !modifiers.alt() =>
                {
                    use iced::keyboard::key::Named;
                    match named {
                        Named::Tab => Some(Message::Port(Action::FocusMove(!modifiers.shift()))),
                        Named::Space | Named::Enter if !modifiers.shift() => {
                            Some(Message::Port(Action::Activate))
                        }
                        Named::Escape => Some(Message::Port(Action::ClearFocus)),
                        _ => None,
                    }
                }
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(_)) => {
                    Some(Message::Port(Action::ClearFocus))
                }
                iced::Event::Window(iced::window::Event::FileDropped(path)) => {
                    Some(Message::Port(Action::Folder(Some(path))))
                }
                iced::Event::Window(
                    iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
                ) => Some(Message::Port(Action::WindowWidth(size.width))),
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key, modifiers, ..
                }) if modifiers.command() => shortcut(&key).map(Message::Port),
                _ => None,
            });
        let mut subs = vec![
            events,
            iced::system::theme_changes().map(|mode| Message::Port(Action::SystemTheme(mode))),
            iced::window::close_requests().map(|_| Message::Port(Action::CloseRequested)),
        ];
        if form.drag.is_some() {
            subs.push(iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                    Some(Message::Port(Action::DragTo(position.x)))
                }
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(_)) => {
                    Some(Message::Port(Action::Drag(None)))
                }
                _ => None,
            }));
        }
        if form.busy {
            subs.push(iced::Subscription::run(ticker));
        }
        iced::Subscription::batch(subs)
    })
    .font(include_bytes!("../assets/fonts/MonaSans.ttf").as_slice())
    .font(include_bytes!("../assets/fonts/RustifySans.ttf").as_slice())
    .font(include_bytes!("../assets/fonts/PlexMono.ttf").as_slice())
    .default_font(Font::with_name("Mona Sans"))
    .window(iced::window::Settings {
        size: iced::Size::new(1180., 806.),
        min_size: Some(iced::Size::new(1060., 720.)),
        icon: window_icon(),
        // Rustify decides: an idle window closes at once, an active run asks first.
        exit_on_close_request: false,
        ..Default::default()
    })
    .run()
}

const UNSAVED_TOOL: &str = "Could not save the tool choice. It applies to this session only.";

const TOOLS: [(&str, &str); 6] = [
    ("Rust Anything", "rust-anything"),
    ("Git", "git"),
    ("Cargo", "cargo"),
    ("Claude Code", "claude"),
    ("Codex", "codex"),
    ("OpenCode", "opencode"),
];

/// True when the person asked the system, or this app, for less motion.
/// `RUSTIFY_REDUCE_MOTION=1` forces it on and `=0` forces it off.
fn reduce_motion() -> bool {
    match std::env::var("RUSTIFY_REDUCE_MOTION").as_deref() {
        Ok("1") => return true,
        Ok("0") => return false,
        _ => {}
    }
    system_reduce_motion()
}

#[cfg(windows)]
fn system_reduce_motion() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, value: *mut i32, flags: u32) -> i32;
    }
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    let mut on: i32 = 1;
    // SAFETY: the call writes one BOOL into `on`, which is valid for the call.
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on, 0) };
    ok != 0 && on == 0
}

#[cfg(target_os = "macos")]
fn system_reduce_motion() -> bool {
    Command::new("/usr/bin/defaults")
        .args(["read", "com.apple.universalaccess", "reduceMotion"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "1")
        .unwrap_or(false)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_reduce_motion() -> bool {
    Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "enable-animations"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "false")
        .unwrap_or(false)
}

/// Width share of the bar's gap before the moving segment, 1..=801.
/// A calm bar holds still at the start instead of sweeping.
fn bar_phase(elapsed: std::time::Duration, calm: bool) -> u16 {
    if calm {
        return 1;
    }
    1 + ((1.0 - (elapsed.as_secs_f64() * 2.8).cos()) * 400.) as u16
}

/// What choosing a coding tool does, shown in the picker next to its name.
/// Manual options only write a task for you to share. The others launch a
/// program that can run commands and send code to its provider.
fn tool_kind(id: &str) -> &'static str {
    match id {
        "" | "deepseek" => "Manual: you share the task",
        _ => "Automated: runs commands",
    }
}

/// Arguments that name the coding tool. Manual choices leave `agent` empty,
/// so no provider program is ever launched for them.
fn agent_args(agent: &str, custom: bool) -> Vec<&str> {
    if agent.is_empty() {
        return Vec::new();
    }
    let agent = if !custom && agent == "opencode" {
        "opencode run"
    } else {
        agent
    };
    vec!["--agent", agent]
}

fn scan() -> Vec<(&'static str, PathBuf)> {
    TOOLS
        .iter()
        .filter_map(|(_, bin)| Some((*bin, which(bin)?)))
        .collect()
}

fn dot<'a>(on: bool) -> Element<'a, Message> {
    container(iced::widget::Space::new().width(7).height(7))
        .style(move |t: &Theme| container::Style {
            background: Some(
                if on {
                    colors::of(t).success
                } else {
                    colors::of(t).idle
                }
                .into(),
            ),
            border: Border::default().rounded(4),
            ..Default::default()
        })
        .into()
}

fn card<'a>(
    display: Display,
    n: u8,
    title: &'a str,
    body: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    container(
        column![
            row![
                display
                    .text(n.to_string())
                    .font(Font::with_name("IBM Plex Mono"))
                    .size(display.px(13))
                    .color(display.colors().accent),
                display.label(title)
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            body.into()
        ]
        .spacing(13),
    )
    .padding(18)
    .width(FILL)
    .style(surface)
    .into()
}

fn theme(display: Display) -> Theme {
    let c = display.colors();
    Theme::custom(
        "Rustify",
        iced::theme::Palette {
            background: c.bg,
            text: c.text,
            primary: c.accent,
            success: c.success,
            danger: c.error,
            ..if c.bg == colors::LIGHT.bg {
                Theme::Light
            } else {
                Theme::TokyoNight
            }
            .palette()
        },
    )
}

fn window_icon() -> Option<iced::window::Icon> {
    let img = image::load_from_memory(include_bytes!("../assets/icon-256.png"))
        .ok()?
        .into_rgba8();
    let (w, h) = img.dimensions();
    iced::window::icon::from_rgba(img.into_raw(), w, h).ok()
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
    if let Some(home) = dirs::home_dir() {
        dirs.extend([
            home.join(".cargo").join("bin"),
            home.join(".local").join("bin"),
        ]);
    }
    #[cfg(windows)]
    if let Some(roaming) = dirs::data_dir() {
        dirs.push(roaming.join("npm"));
    }
    #[cfg(target_os = "macos")]
    {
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
    resolve::all(name, path).into_iter().next()
}

fn process(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

use iced::{Border, Color, Font, Length};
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

fn proof(
    display: Display,
    source: &str,
    facts: Option<&Facts>,
    busy: bool,
) -> Element<'static, Message> {
    let c = display.colors();
    let pair = source.lines().find_map(counts);
    let record = pair.map(|(_, n)| n).or_else(|| {
        source
            .lines()
            .find_map(|line| line.strip_suffix(" cases recorded")?.parse::<u64>().ok())
    });
    let red = c.error;
    let stage = facts.map_or("", |f| f.stage.as_str());
    let gate = if busy && source.lines().any(|s| s == "Quality gate passed")
        || !busy && facts.is_some_and(Facts::gate_passed)
    {
        ("pass", c.success)
    } else if !busy && stage == "gate_failed" {
        ("failed", red)
    } else if busy {
        ("pending", c.muted)
    } else {
        ("unconfirmed", c.muted)
    };
    let (diff, color) = match pair {
        Some((m, c)) if m == c => (format!("{m}/{c}"), display.colors().success),
        Some((m, c)) => (format!("{} differ", c - m), red),
        None => ((if busy { "pending" } else { "no result" }).into(), c.muted),
    };
    let tile = |name: &'static str, value: String, color: Color| {
        container(
            column![
                display.text(name).size(display.px(13)).color(c.muted),
                display
                    .text(value)
                    .size(display.px(15))
                    .color(color)
                    .font(Font::with_name("IBM Plex Mono"))
            ]
            .spacing(6),
        )
        .padding([12, 12])
        .width(FILL)
        .style(move |_| container::Style {
            background: Some(c.bg.into()),
            border: Border::default().rounded(10).width(1.).color(c.line),
            ..Default::default()
        })
    };
    row![
        tile(
            "Recorded",
            record
                .map(|n| n.to_string())
                .unwrap_or_else(|| "pending".into()),
            c.text
        ),
        tile("Replay", diff, color),
        if stage == "app_matched" {
            tile("Cutover", "manual".into(), c.muted)
        } else {
            tile("Gate", gate.0.into(), gate.1)
        }
    ]
    .spacing(10)
    .into()
}

/// Text field style with a placeholder that stays readable in both themes.
/// A disabled field keeps its dimmer placeholder, so it still reads as unavailable.
fn field(
    theme: &Theme,
    status: iced::widget::text_input::Status,
) -> iced::widget::text_input::Style {
    let c = colors::of(theme);
    let mut style = iced::widget::text_input::default(theme, status);
    style.placeholder = match status {
        iced::widget::text_input::Status::Disabled => c.faded,
        _ => c.hint,
    };
    if status == iced::widget::text_input::Status::Disabled {
        style.value = c.muted;
    }
    style
}

fn surface(t: &Theme) -> container::Style {
    let c = colors::of(t);
    container::Style {
        background: Some(c.panel.into()),
        border: Border::default().rounded(12),
        ..Default::default()
    }
}
fn key(active: bool, primary: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t, state| {
        let c = colors::of(t);
        let hover = matches!(state, button::Status::Hovered | button::Status::Pressed);
        let disabled = state == button::Status::Disabled;
        let bg = if primary && disabled {
            c.disabled
        } else if primary {
            if hover { c.hot } else { c.accent }
        } else if active {
            c.selected
        } else if hover {
            c.hover
        } else {
            c.panel
        };
        button::Style {
            background: Some(bg.into()),
            text_color: if primary && !disabled {
                c.bg
            } else if active {
                c.accent
            } else if disabled {
                c.muted
            } else {
                c.text
            },
            border: Border::default()
                .rounded(9)
                .width(if primary { 0. } else { 1. })
                .color(if active || hover {
                    c.accent
                } else if disabled {
                    c.hover
                } else {
                    c.border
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
    fn has(&self, bin: &str) -> bool {
        self.found.iter().any(|(b, _)| *b == bin)
    }
    fn hidden(&self, line: &str) -> bool {
        (!self.show_input && line.starts_with("Input: "))
            || (!self.show_duplicates && line.starts_with("Duplicate: "))
            || (!self.show_whitespace
                && whole::WHITESPACE_PREFIXES
                    .iter()
                    .any(|p| line.starts_with(p)))
    }
    /// The report as shown: with more than one failed case, the first-mismatch block is
    /// replaced by the failure being viewed.
    fn report_lines(&self) -> Vec<&str> {
        let lines: Vec<&str> = self.result.lines().collect();
        let at = lines.iter().position(|l| l.starts_with("First mismatch:"));
        let (Some(at), Some(first)) = (at, self.failures.first()) else {
            return lines;
        };
        if self.failures.len() < 2 {
            return lines;
        }
        let end = (at + first.lines().count()).min(lines.len());
        lines[..at]
            .iter()
            .copied()
            .chain(self.failures[self.failure.min(self.failures.len() - 1)].lines())
            .chain(lines[end..].iter().copied())
            .collect()
    }
    fn copy_text(&self) -> String {
        self.report_lines()
            .into_iter()
            .filter(|l| !self.hidden(l))
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn close_banner(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let d = self.display;
        let body: Element<'_, Message> = if self.closing {
            d.text("Stopping the run before closing. Rustify closes when its processes have ended.")
                .size(d.px(15))
                .color(c.text)
                .into()
        } else {
            row![
                d.text("A run is still active. Closing now stops it; its folder and log are kept.")
                    .size(d.px(15))
                    .color(c.text)
                    .width(FILL),
                button(d.text("Keep running").size(d.px(14)))
                    .padding([7, 12])
                    .style(key(true, false))
                    .on_press(Message::Port(Action::StayOpen)),
                button(d.text("Stop and close").size(d.px(14)))
                    .padding([7, 12])
                    .style(key(false, false))
                    .on_press(Message::Port(Action::StopAndClose)),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
        };
        container(body)
            .padding([12, 16])
            .width(FILL)
            .style(surface)
            .into()
    }
    fn view(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let body = match self.page {
            Page::Port => self.port_page(),
            Page::Assess => self.assess_page(),
            Page::Runs => self.runs_page(),
            Page::Tools => self.tools_page(),
            Page::Settings => self.preferences(),
        };
        let mut main = column![self.title_bar()];
        if self.close_prompt || self.closing {
            main = main.push(self.close_banner());
        }
        let main = main
            .push(body)
            .spacing(16)
            .padding([20, 26])
            .width(FILL)
            .height(FILL);
        let mut shell = row![].height(FILL);
        if !self.sidebar_hidden {
            shell = shell.push(self.sidebar()).push(splitter(
                Split::Sidebar,
                5.,
                if self.drag == Some(Split::Sidebar) {
                    c.accent
                } else {
                    c.line
                },
            ));
        }
        column![shell.push(main), self.status_bar()].into()
    }
    fn sidebar(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let d = self.display;
        let hint = |n: &str| {
            d.text(format!(
                "{}{n}",
                if cfg!(target_os = "macos") {
                    "⌘"
                } else {
                    "Ctrl+"
                }
            ))
            .size(d.px(11))
            .color(c.hint)
        };
        let new_port = button(
            row![
                d.text("+").size(d.px(17)).color(c.accent),
                d.text("New port").size(d.px(15)).font(d.bold()).width(FILL),
                if self.busy {
                    d.text(format!(
                        "{:02}:{:02}",
                        self.elapsed.as_secs() / 60,
                        self.elapsed.as_secs() % 60
                    ))
                    .size(d.px(12))
                    .font(Font::with_name("IBM Plex Mono"))
                    .color(c.accent)
                } else {
                    hint("N")
                }
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(FILL)
        .padding([10, 12])
        .style(nav_item(self.page == Page::Port))
        .on_press(Message::Port(Action::Page(Page::Port)));
        let mut nav = column![new_port].spacing(2);
        for (n, page, label) in [
            ("5", Page::Assess, "Assess"),
            ("2", Page::Runs, "Runs"),
            ("3", Page::Tools, "Tools"),
            (",", Page::Settings, "Settings"),
        ] {
            nav = nav.push(
                button(
                    row![d.text(label).size(d.px(15)).width(FILL), hint(n)]
                        .spacing(8)
                        .align_y(Alignment::Center),
                )
                .width(FILL)
                .padding([8, 12])
                .style(nav_item(self.page == page && self.selected.is_none()))
                .on_press(Message::Port(Action::Page(page))),
            );
        }
        let mut recent = column![].spacing(2);
        for run in self.runs.iter().take(12) {
            let color = match run.verdict {
                Some(true) => c.success,
                Some(false) => c.accent,
                None => c.idle,
            };
            let name = if run.project.is_empty() {
                run.dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            } else {
                run.project.clone()
            };
            let selected = self.page == Page::Runs && self.selected.as_ref() == Some(&run.dir);
            recent = recent.push(
                button(
                    row![
                        container(iced::widget::Space::new().width(6).height(6)).style(move |_| {
                            container::Style {
                                background: Some(color.into()),
                                border: Border::default().rounded(3),
                                ..Default::default()
                            }
                        }),
                        d.text(name).size(d.px(14)).width(FILL),
                        d.text(run.age.clone()).size(d.px(11)).color(c.hint)
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(FILL)
                .padding([7, 12])
                .style(nav_item(selected))
                .on_press(Message::Port(Action::ShowRun(run.dir.clone()))),
            );
        }
        let mut side = column![
            row![
                iced::widget::image(iced::widget::image::Handle::from_bytes(
                    include_bytes!("../assets/icon-256.png").as_slice()
                ))
                .width(26)
                .height(26),
                d.text("Rustify").font(d.bold()).size(d.px(17)).width(FILL),
                button(d.text("‹").size(d.px(18)).color(c.muted))
                    .padding([0, 8])
                    .style(nav_item(false))
                    .on_press(Message::Port(Action::ToggleSidebar))
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            iced::widget::Space::new().height(18),
            nav,
        ];
        if !self.runs.is_empty() {
            side = side
                .push(iced::widget::Space::new().height(22))
                .push(container(d.text("Recent").size(d.px(12)).color(c.muted)).padding([0, 12]));
            side = side
                .push(iced::widget::Space::new().height(6))
                .push(scrollable(recent).direction(thin()).height(FILL));
        }
        container(side.padding([18, 12]))
            .width(self.sidebar_width())
            .height(FILL)
            .style(move |_| container::Style {
                background: Some(c.sidebar.into()),
                ..Default::default()
            })
            .into()
    }
    fn status_bar(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let d = self.display;
        let item = |on: bool, label: String| {
            row![
                dot(on),
                d.text(label)
                    .size(d.px(12))
                    .color(if on { c.muted } else { c.accent })
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        };
        let ra = match (&self.ra, self.ra.version()) {
            (version::Status::Missing, _) => item(false, "Rust Anything missing".into()),
            (version::Status::Checking, _) => item(true, "Rust Anything".into()),
            (_, Some(v)) => item(self.ra.warning().is_none(), format!("Rust Anything {v}")),
            _ => item(false, "Rust Anything version unknown".into()),
        };
        let tool = |name: &str, bin: &str| {
            item(
                self.has(bin),
                if self.has(bin) {
                    name.to_string()
                } else {
                    format!("{name} missing")
                },
            )
        };
        let state = if self.busy {
            format!(
                "{}  {:02}:{:02}",
                if self.stopping {
                    "Stopping…"
                } else {
                    self.progress.lines().next().unwrap_or("Working…")
                },
                self.elapsed.as_secs() / 60,
                self.elapsed.as_secs() % 60
            )
        } else if !self.flash.is_empty() {
            self.flash.clone()
        } else if let Some(head) = self.result.lines().next() {
            head.to_string()
        } else {
            "Ready".into()
        };
        let flash = !self.busy && !self.flash.is_empty();
        let toggle = if self.sidebar_hidden {
            "Show sidebar"
        } else {
            "Hide sidebar"
        };
        let busy = self.busy;
        container(
            row![
                button(
                    row![ra, tool("Git", "git"), tool("Cargo", "cargo")]
                        .spacing(18)
                        .align_y(Alignment::Center)
                )
                .padding([0, 6])
                .style(nav_item(false))
                .on_press(Message::Port(Action::Page(Page::Tools))),
                iced::widget::Space::new().width(FILL),
                d.text(state).size(d.px(12)).color(if busy {
                    c.text
                } else if flash {
                    c.success
                } else {
                    c.muted
                }),
                button(
                    d.text(format!(
                        "{toggle} {}B",
                        if cfg!(target_os = "macos") {
                            "⌘"
                        } else {
                            "Ctrl+"
                        }
                    ))
                    .size(d.px(12))
                    .color(c.muted)
                )
                .padding([0, 6])
                .style(nav_item(false))
                .on_press(Message::Port(Action::ToggleSidebar))
            ]
            .spacing(18)
            .align_y(Alignment::Center),
        )
        .padding([5, 14])
        .width(FILL)
        .style(move |_| container::Style {
            background: Some(if busy { c.busy } else { c.sidebar }.into()),
            border: Border {
                color: c.line,
                width: 1.,
                radius: 0.into(),
            },
            ..Default::default()
        })
        .into()
    }
    fn title_bar(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let d = self.display;
        let title = match self.page {
            Page::Port => "New port",
            Page::Assess => "Assess",
            Page::Runs => "Runs",
            Page::Tools => "Tools",
            Page::Settings => "Settings",
        };
        let state: Element<'_, Message> = if self.page == Page::Port {
            iced::widget::Space::new().into()
        } else if self.busy {
            row![
                dot(true),
                d.text(
                    self.progress
                        .lines()
                        .next()
                        .unwrap_or("Working…")
                        .to_string()
                )
                .size(d.px(14))
                .color(c.accent)
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
        } else if let Some(head) = self.result.lines().next() {
            d.text(head.to_string())
                .size(d.px(14))
                .color(c.muted)
                .into()
        } else {
            iced::widget::Space::new().into()
        };
        row![
            d.text(title).font(d.bold()).size(d.px(22)).width(FILL),
            state
        ]
        .align_y(Alignment::Center)
        .into()
    }
    fn port_page(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let mut page = column![].spacing(16).height(FILL);
        if !self.hide_pipeline {
            page = page.push(self.pipeline());
        }
        page.push(
            row![
                column![
                    scrollable(self.controls()).direction(thin()).height(FILL),
                    container(self.action_bar()).padding(iced::Padding {
                        right: 16.,
                        ..iced::Padding::ZERO
                    })
                ]
                .spacing(12)
                .width(Length::FillPortion(3))
                .height(FILL),
                splitter(
                    Split::Report,
                    22.,
                    if self.drag == Some(Split::Report) {
                        c.accent
                    } else {
                        Color::TRANSPARENT
                    }
                ),
                self.receipt()
            ]
            .height(FILL),
        )
        .into()
    }
    fn assess_page(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let d = self.display;
        let a = &self.assess;
        let msg = |x| Message::Port(x);
        let mono = Font::with_name("IBM Plex Mono");
        let idle = !self.busy && !a.measuring && !a.scoring;
        let project = self
            .source
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "No project chosen".into());
        let mut scopes = row![].spacing(4);
        for (scope, title) in [
            ("function", "Hot functions"),
            ("cli", "Whole CLI app"),
            ("http", "HTTP server"),
        ] {
            scopes = scopes.push(
                button(d.text(title))
                    .padding([8, 12])
                    .style(key(
                        a.scope == scope || (a.scope.is_empty() && scope == "function"),
                        false,
                    ))
                    .on_press_maybe(idle.then_some(msg(Action::AssessScope(scope)))),
            );
        }
        let mut page = column![
            column![
                d.label("Is Rust worth it for this project?"),
                d.small("Rustify runs your workload once with rust-anything profile and shows where the time goes. Pro turns that into a verdict, a realistic speedup range and the cost of each plan, based on recorded ports.")
            ]
            .spacing(6),
            row![
                button(d.text("Choose folder"))
                    .padding([11, 16])
                    .style(key(false, false))
                    .on_press_maybe(idle.then_some(msg(Action::Browse))),
                d.text(project)
                    .size(d.px(14))
                    .color(c.muted)
                    .width(FILL)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            ]
            .spacing(14)
            .align_y(Alignment::Center),
            row![
                text_input("python3 main.py", &self.workload)
                    .width(FILL)
                    .font(mono)
                    .size(d.px(14))
                    .padding(13)
                    .style(field)
                    .on_input_maybe(idle.then_some(|s| Message::Port(Action::Workload(s)))),
                text_input("Target 1.3", &a.target)
                    .width(130)
                    .size(d.px(14))
                    .padding(13)
                    .style(field)
                    .on_input_maybe(idle.then_some(|s| Message::Port(Action::Target(s))))
            ]
            .spacing(10),
            d.small("The command should run a realistic workload. The target is how much faster the whole run has to get to be worth it, for example 1.5."),
            scopes,
            row![
                checkbox(self.trusted)
                    .font(d.family.font())
                    .text_size(d.px(15))
                    .label("I trust this project's code")
                    .on_toggle_maybe(idle.then_some(|v| Message::Port(Action::Trust(v)))),
                iced::widget::Space::new().width(FILL),
                button(d.text(if a.measuring { "Measuring…" } else { "Measure" }).font(d.bold()))
                    .padding([10, 18])
                    .style(key(false, true))
                    .on_press_maybe(idle.then_some(msg(Action::Measure)))
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        ]
        .spacing(14);
        if !a.error.is_empty() {
            page = page.push(d.text(&a.error).size(d.px(14)).color(c.accent));
        }
        if let Some(m) = &a.measured {
            let mut table = column![
                d.text(format!(
                    "{:.0} ms in all, {:.0}% of it in this project's own code.",
                    m.total_ms, m.repo_pct
                ))
                .size(d.px(14))
                .color(c.muted)
            ]
            .spacing(8);
            if let Some(w) = &m.whole {
                let mut line = format!("Whole app: {} source files, {} lines.", w.files, w.app_loc);
                if let Some(ms) = w.startup_ms {
                    line.push_str(&format!(" The runtime alone starts in {ms:.0} ms."));
                }
                match (w.peak_rss_mb, w.runtime_rss_mb) {
                    (Some(peak), Some(floor)) => line.push_str(&format!(
                        " Peak memory {peak:.0} MB, of which {floor:.0} MB is the runtime before any project code."
                    )),
                    (Some(peak), None) => line.push_str(&format!(" Peak memory {peak:.0} MB.")),
                    _ => {}
                }
                table = table.push(d.text(line).size(d.px(14)).color(c.muted));
            }
            if m.units.is_empty() {
                table = table.push(d.small("No exported function of this project took a measurable share of the run, so there is nothing worth porting for speed."));
            }
            for u in m.units.iter().take(12) {
                let ceiling = match u.ceiling {
                    Some(c) if c >= 100.0 => "100x+".to_string(),
                    Some(c) => format!("{c:.2}x"),
                    None => "-".into(),
                };
                table = table.push(
                    row![
                        d.text(u.label()).font(mono).size(d.px(13)).width(FILL),
                        d.text(format!("{:.0}%", u.p * 100.0))
                            .size(d.px(14))
                            .width(60),
                        d.text(ceiling).size(d.px(14)).width(80),
                        d.text(if u.portable { "portable" } else { "blocked" })
                            .size(d.px(13))
                            .color(if u.portable { c.success } else { c.accent })
                            .width(80)
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                );
            }
            table = table.push(d.small("Share is the part of the run spent in the function. Ceiling is the most the whole run can speed up if that function took no time at all; a real port lands below it."));
            page = page.push(container(table).padding(18).width(FILL).style(surface));

            let pro: Element<'_, Message> = if a.key.is_empty() {
                column![
                    row![
                        text_input("Pro key (rak_…)", &a.key_draft)
                            .secure(true)
                            .width(FILL)
                            .size(d.px(14))
                            .padding(11)
                            .style(field)
                            .on_input(|s| Message::Port(Action::KeyDraft(s))),
                        button(d.text("Save key")).padding([9, 14]).style(key(false, false)).on_press(msg(Action::SaveKey)),
                        button(d.text("Get Pro")).padding([9, 14]).style(key(false, false)).on_press(msg(Action::GetPro))
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    d.small("Without Pro you keep everything above. Pro adds the verdict, the realistic range and the cost of each plan."),
                ]
                .spacing(8)
                .into()
            } else {
                column![
                    row![
                        button(d.text(if a.scoring { "Scoring…" } else { "Score with Pro" }).font(d.bold()))
                            .padding([10, 18])
                            .style(key(false, true))
                            .on_press_maybe(idle.then_some(msg(Action::Score))),
                        button(d.text(if a.preview { "Hide what is sent" } else { "Show what is sent" }))
                            .padding([9, 14])
                            .style(key(a.preview, false))
                            .on_press(msg(Action::Preview)),
                        iced::widget::Space::new().width(FILL),
                        button(d.text("Forget key")).padding([9, 14]).style(key(false, false)).on_press_maybe(idle.then_some(msg(Action::ForgetKey)))
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    d.small("Only refs (u1, d1…), numbers and public package names are sent. Function and file names stay on this computer."),
                ]
                .spacing(8)
                .into()
            };
            page = page.push(pro);
            if a.preview && !a.key.is_empty() {
                let sent = a
                    .target()
                    .map(|t| {
                        serde_json::to_string_pretty(&assess::request(m, t)).unwrap_or_default()
                    })
                    .unwrap_or_else(|| "Set a valid target first.".into());
                page = page.push(
                    container(d.text(sent).font(mono).size(d.px(12)).color(c.muted))
                        .padding(14)
                        .width(FILL)
                        .style(surface),
                );
            }
            if let Some(v) = &a.scored {
                let names = assess::names(m);
                let (title, color) = match v["verdict"]["value"].as_str().unwrap_or("") {
                    "worth-it" => ("Worth it", c.success),
                    "worth-it-for-parts" => ("Worth it for parts", c.success),
                    "keep-the-original" => ("Keep the original", c.accent),
                    _ => ("Not enough evidence yet", c.text),
                };
                let mut result = column![
                    d.text(title).font(d.bold()).size(d.px(22)).color(color),
                    d.text(
                        assess::with_names(
                            v["verdict"]["why"].as_str().unwrap_or_default(),
                            &names
                        )
                        .replace('`', "")
                    )
                    .size(d.px(15))
                ]
                .spacing(8);
                if let Some(w) = v["whole"].as_object() {
                    let pct = |k: &str| {
                        w.get(k)
                            .and_then(|x| x.as_f64())
                            .map_or("not measured".to_string(), |x| format!("{:.0}%", x * 100.0))
                    };
                    let band = match (
                        w.get("band").and_then(|b| b["lo"].as_f64()),
                        w.get("band").and_then(|b| b["hi"].as_f64()),
                    ) {
                        (Some(lo), Some(hi)) => format!("realistic {lo:.2}x-{hi:.2}x"),
                        _ => "realistic: no estimate yet".into(),
                    };
                    result = result.push(
                        d.text(format!(
                            "Whole port: ceiling {:.2}x, {band}. Runtime startup {} of the run, the project's own code {}.",
                            w.get("ceiling").and_then(|c| c["v"].as_f64()).unwrap_or(1.0),
                            pct("startup_share"),
                            pct("code_share")
                        ))
                        .size(d.px(13))
                        .color(c.muted),
                    );
                }
                for plan in v["plans"].as_array().into_iter().flatten() {
                    let units: Vec<String> = plan["units"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|u| u.as_str())
                        .map(|u| names.get(u).cloned().unwrap_or_else(|| u.to_string()))
                        .collect();
                    let range = |x: &serde_json::Value, unit: &str, digits: usize| match (
                        x["lo"].as_f64().or(x["p10"].as_f64()),
                        x["hi"].as_f64().or(x["p90"].as_f64()),
                    ) {
                        (Some(lo), Some(hi)) => format!("{lo:.digits$}{unit}-{hi:.digits$}{unit}"),
                        _ => "no estimate".into(),
                    };
                    let tokens = match (
                        plan["cost"]["tokens"]["p10"].as_f64(),
                        plan["cost"]["tokens"]["p90"].as_f64(),
                    ) {
                        (Some(lo), Some(hi)) => format!("{:.1}M-{:.1}M tokens", lo / 1e6, hi / 1e6),
                        _ => "cost: no estimate".into(),
                    };
                    result = result.push(
                        column![
                            d.text(units.join(" + ")).font(mono).size(d.px(13)),
                            d.text(format!(
                                "{} of the run, ceiling {:.2}x, realistic {}, {}",
                                assess::share_of_run(plan),
                                plan["ceiling"]["v"].as_f64().unwrap_or(1.0),
                                range(&plan["band"], "x", 2),
                                tokens
                            ))
                            .size(d.px(13))
                            .color(c.muted)
                        ]
                        .spacing(3),
                    );
                }
                result = result.push(
                    row![
                        d.text(format!(
                            "Model {}",
                            v["model"]["version"].as_str().unwrap_or("?")
                        ))
                        .size(d.px(13))
                        .color(c.muted)
                        .width(FILL),
                        button(d.text("Copy report"))
                            .padding([8, 14])
                            .style(key(false, false))
                            .on_press(msg(Action::CopyAssess))
                    ]
                    .align_y(Alignment::Center),
                );
                page = page.push(container(result).padding(18).width(FILL).style(surface));
            }
        }
        scrollable(page.padding(iced::Padding {
            right: 16.,
            ..iced::Padding::ZERO
        }))
        .direction(thin())
        .height(FILL)
        .into()
    }
    fn runs_page(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let d = self.display;
        if self.runs.is_empty() {
            return container(
                column![
                    d.label("No runs yet"),
                    d.small("Each port runs in its own copy of your project. Finished runs, with their logs and reports, are listed here."),
                    button(d.text("Start a new port"))
                        .padding([9, 16])
                        .style(key(true, false))
                        .on_press(Message::Port(Action::Page(Page::Port)))
                ]
                .spacing(14)
                .max_width(560),
            )
            .padding(24)
            .width(FILL)
            .style(surface)
            .into();
        }
        let mut list = column![].spacing(10);
        for run in &self.runs {
            let color = match run.verdict {
                Some(true) => c.success,
                Some(false) => c.accent,
                None => c.muted,
            };
            let mut meta = vec![];
            if !run.project.is_empty() {
                meta.push(run.project.clone());
            }
            if !run.scope.is_empty() {
                meta.push(run.scope.clone());
            }
            if !run.tool.is_empty() {
                meta.push(run.tool.clone());
            }
            if meta.is_empty() {
                meta.push("Run from an older Rustify. Open its folder for run.log.".into());
            }
            let open = self.selected.as_ref() == Some(&run.dir);
            let mut info = column![
                d.text(run.headline.clone()).font(d.bold()).color(color),
                d.text(meta.join(", ")).size(d.px(13)).color(c.muted)
            ]
            .spacing(5)
            .width(FILL);
            if !run.workload.is_empty() {
                info = info.push(
                    d.text(run.workload.clone())
                        .size(d.px(13))
                        .font(Font::with_name("IBM Plex Mono")),
                );
            }
            if open {
                for line in &run.details {
                    info = info.push(d.text(line.clone()).size(d.px(14)).color(c.text));
                }
                if run.retry && run.verdict == Some(false) {
                    info = info.push(
                        button(d.text("Retry with the same settings").size(d.px(14)))
                            .padding([7, 12])
                            .style(key(false, false))
                            .on_press_maybe(
                                (!self.busy).then(|| Message::Port(Action::Retry(run.dir.clone()))),
                            ),
                    );
                }
            }
            if open && whole::latest_build(&run.dir).is_some() {
                if self.confirm_recheck.as_ref() == Some(&run.dir) {
                    info = info.push(
                        column![
                            d.text("Run this run's built app again against its recorded cases? No coding tool is started and the first report is kept.")
                                .size(d.px(14))
                                .color(c.text),
                            row![
                                button(d.text("Replay the build").size(d.px(14)))
                                    .padding([7, 12])
                                    .style(key(true, false))
                                    .on_press_maybe((!self.busy && !self.rechecking).then(|| {
                                        Message::Port(Action::Recheck(run.dir.clone()))
                                    })),
                                button(d.text("Cancel").size(d.px(14)))
                                    .padding([7, 12])
                                    .style(key(false, false))
                                    .on_press(Message::Port(Action::AskRecheck(None))),
                            ]
                            .spacing(8)
                        ]
                        .spacing(8),
                    );
                } else {
                    info = info.push(
                        button(
                            d.text(if self.rechecking {
                                "Replaying…"
                            } else {
                                "Replay this build again…"
                            })
                            .size(d.px(14)),
                        )
                        .padding([7, 12])
                        .style(key(false, false))
                        .on_press_maybe(
                            (!self.busy && !self.rechecking)
                                .then(|| Message::Port(Action::AskRecheck(Some(run.dir.clone())))),
                        ),
                    );
                }
            }
            if open {
                let size = self
                    .sizes
                    .iter()
                    .find(|(p, _)| *p == run.dir)
                    .map(|(_, n)| *n);
                if self.confirm_remove.as_ref() == Some(&run.dir) {
                    info = info.push(
                        column![
                            d.text(format!(
                                "Delete this run folder{}? Its copy, build output, logs and report are removed. This cannot be undone.",
                                size.map(|n| format!(" ({})", bytes(n))).unwrap_or_default()
                            ))
                            .size(d.px(14))
                            .color(c.accent),
                            row![
                                button(d.text("Delete run folder").size(d.px(14)))
                                    .padding([7, 12])
                                    .style(key(true, false))
                                    .on_press_maybe(
                                        (!self.busy)
                                            .then(|| Message::Port(Action::Remove(run.dir.clone())))
                                    ),
                                button(d.text("Keep").size(d.px(14)))
                                    .padding([7, 12])
                                    .style(key(false, false))
                                    .on_press(Message::Port(Action::AskRemove(None))),
                            ]
                            .spacing(8)
                        ]
                        .spacing(8),
                    );
                } else {
                    info =
                        info.push(
                            button(d.text("Remove this copy…").size(d.px(14)))
                                .padding([7, 12])
                                .style(key(false, false))
                                .on_press_maybe((!self.busy).then(|| {
                                    Message::Port(Action::AskRemove(Some(run.dir.clone())))
                                })),
                        );
                }
            }
            let size = self
                .sizes
                .iter()
                .find(|(p, _)| *p == run.dir)
                .map(|(_, n)| bytes(*n))
                .unwrap_or_default();
            let mut buttons = row![
                button(d.text("Open folder").size(d.px(14)))
                    .padding([7, 12])
                    .style(key(false, false))
                    .on_press(Message::Port(Action::OpenRun(run.dir.clone())))
            ]
            .spacing(10);
            if open && run.verdict.is_some() {
                buttons = buttons.push(
                    button(d.text("Save report…").size(d.px(14)))
                        .padding([7, 12])
                        .style(key(false, false))
                        .on_press(Message::Port(Action::SaveReport(run.dir.clone()))),
                );
            }
            let row_body = row![
                info,
                d.text(size).size(d.px(13)).color(c.muted),
                d.text(run.age.clone()).size(d.px(13)).color(c.muted),
                buttons
            ]
            .spacing(16)
            .align_y(Alignment::Center);
            list = list.push(
                button(row_body)
                    .padding([14, 18])
                    .width(FILL)
                    .style(move |t, st| {
                        let mut style = key(open, false)(t, st);
                        style.background = Some(c.panel.into());
                        style.text_color = c.text;
                        style.border = style.border.rounded(12);
                        style
                    })
                    .on_press(Message::Port(if open {
                        Action::Page(Page::Runs)
                    } else {
                        Action::ShowRun(run.dir.clone())
                    })),
            );
        }
        let mut page = column![
            row![
                d.small(&self.runs_note).width(FILL),
                button(
                    d.text(if self.measuring {
                        "Measuring…"
                    } else {
                        "Show disk use"
                    })
                    .size(d.px(14))
                )
                .padding([7, 12])
                .style(key(false, false))
                .on_press_maybe((!self.measuring).then_some(Message::Port(Action::MeasureRuns))),
                button(d.text("Refresh").size(d.px(14)))
                    .padding([7, 12])
                    .style(key(false, false))
                    .on_press(Message::Port(Action::Page(Page::Runs)))
            ]
            .spacing(10)
            .padding(iced::Padding {
                right: 14.,
                ..iced::Padding::ZERO
            })
            .align_y(Alignment::Center),
            scrollable(list.padding(iced::Padding {
                right: 14.,
                ..iced::Padding::ZERO
            }))
            .direction(thin())
            .height(FILL)
        ]
        .spacing(12);
        if !self.note.is_empty() && self.page == Page::Runs {
            page = page.push(d.text(&self.note).size(d.px(14)).color(c.accent));
        }
        page.into()
    }
    fn tools_page(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let d = self.display;
        let mut list = column![].spacing(2);
        for (name, bin) in TOOLS {
            let path = self.found.iter().find(|(b, _)| *b == bin).map(|(_, p)| p);
            let detail: Element<'_, Message> = match path {
                Some(p) => d
                    .text(p.display().to_string())
                    .size(d.px(13))
                    .font(Font::with_name("IBM Plex Mono"))
                    .color(c.muted)
                    .into(),
                None => row![
                    column![
                        d.text("Not found").size(d.px(13)).color(c.accent),
                        d.text(install_hint(bin))
                            .size(d.px(13))
                            .font(Font::with_name("IBM Plex Mono"))
                            .color(c.muted)
                    ]
                    .spacing(4)
                    .width(FILL),
                    button(d.text("Copy command").size(d.px(13)))
                        .padding([6, 10])
                        .style(key(false, false))
                        .on_press(Message::Port(Action::CopyText(install_hint(bin).into())))
                ]
                .spacing(12)
                .align_y(Alignment::Center)
                .into(),
            };
            list = list.push(
                row![
                    dot(path.is_some()),
                    d.text(name).width(170),
                    container(detail).width(FILL)
                ]
                .spacing(12)
                .padding([12, 4])
                .align_y(Alignment::Center),
            );
        }
        let version = match (&self.ra, self.ra.version()) {
            (version::Status::Missing, _) => {
                "Rust Anything was not found on PATH or next to Rustify.".to_string()
            }
            (version::Status::Checking, _) => "Checking the Rust Anything version…".to_string(),
            (_, Some(v)) => format!("Rustify uses Rust Anything {v}."),
            _ => "Rustify could not read the Rust Anything version.".to_string(),
        };
        let warning = self.ra.warning();
        column![
            container(list).padding([8, 18]).width(FILL).style(surface),
            row![
                column![d.text(version).size(d.px(14)).color(c.muted)]
                    .push(warning.map(|w| d.text(w).size(d.px(14)).color(c.accent)))
                    .push(d.small("Checks file availability only. Sign in through each tool. DeepSeek uses manual handoff and needs no API key here."))
                .spacing(6)
                .width(FILL),
                button(d.text("Check again").size(d.px(14)))
                    .padding([8, 14])
                    .style(key(false, false))
                    .on_press(Message::Port(Action::Page(Page::Tools)))
            ]
            .spacing(16)
            .align_y(Alignment::Center)
        ]
        .spacing(14)
        .into()
    }
    fn preferences(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let d = self.display;
        let section =
            |title: &'static str, body: Element<'static, Message>| -> Element<'static, Message> {
                container(column![d.label(title), body].spacing(12))
                    .padding(20)
                    .width(FILL)
                    .style(surface)
                    .into()
            };
        let font = column![
            row![
                d.label("Appearance").width(FILL),
                pick_list(Appearance::ALL, Some(d.appearance), move |appearance| {
                    Message::Port(Action::Display(Display { appearance, ..d }))
                })
                .font(d.family.font())
                .text_size(d.px(15))
                .width(150)
            ]
            .align_y(Alignment::Center),
            row![
                column![
                    d.small("Interface font"),
                    pick_list(Family::ALL, Some(d.family), move |family| {
                        Message::Port(Action::Display(Display { family, ..d }))
                    })
                    .width(FILL)
                    .font(d.family.font())
                    .text_size(d.px(15))
                ]
                .spacing(6)
                .width(FILL),
                column![
                    d.small("Base size (px)"),
                    pick_list(Display::SIZES, Some(d.size), move |size| {
                        Message::Port(Action::Display(Display { size, ..d }))
                    })
                    .width(FILL)
                    .font(d.family.font())
                    .text_size(d.px(15))
                ]
                .spacing(6)
                .width(FILL)
            ]
            .spacing(14),
            row![
                d.small(if self.display_unsaved {
                    "Could not save. Changes apply only to this session."
                } else {
                    "Saved on this device."
                })
                .width(FILL),
                button(d.text("Reset font").size(d.px(14)))
                    .padding([7, 12])
                    .style(key(false, false))
                    .on_press(Message::Port(Action::Display(Display {
                        family: Family::Mona,
                        size: 16,
                        ..d
                    })))
            ]
            .align_y(Alignment::Center)
        ]
        .spacing(12);
        let session = column![
            checkbox(!self.hide_pipeline)
                .font(d.family.font())
                .text_size(d.px(15))
                .label("Show workflow stages")
                .on_toggle(|v| Message::Port(Action::Pipeline(v))),
            checkbox(!self.hide_log)
                .font(d.family.font())
                .text_size(d.px(15))
                .label("Show live log")
                .on_toggle(|v| Message::Port(Action::Log(v))),
            d.small("Saved with your window layout."),
            checkbox(self.remember_tool)
                .font(d.family.font())
                .text_size(d.px(15))
                .label("Remember my coding tool")
                .on_toggle(|v| Message::Port(Action::RememberTool(v))),
            d.small(if self.tool_unsaved {
                UNSAVED_TOOL
            } else {
                "Saves only the name of Task only, Claude Code, Codex, OpenCode or DeepSeek on this device. Approval is asked every time; a local adapter is never saved."
            })
        ]
        .spacing(10);
        let place = self
            .runs_home
            .clone()
            .or_else(ports_dir)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "No local data folder available".into());
        let mut storage_buttons = row![
            button(d.text("Choose folder…").size(d.px(14)))
                .padding([7, 12])
                .style(key(false, false))
                .on_press_maybe((!self.busy).then_some(Message::Port(Action::PickRunsHome))),
        ]
        .spacing(8);
        if self.runs_home.is_some() {
            storage_buttons = storage_buttons.push(
                button(d.text("Use default").size(d.px(14)))
                    .padding([7, 12])
                    .style(key(false, false))
                    .on_press_maybe((!self.busy).then_some(Message::Port(Action::DefaultRunsHome))),
            );
        }
        let mut storage = column![
            d.text(place)
                .size(d.px(14))
                .font(Font::with_name("IBM Plex Mono"))
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            storage_buttons,
            d.small("Each run copies your project and its build output here. Existing runs are not moved."),
        ]
        .spacing(8);
        if !self.runs_note.is_empty() {
            storage = storage.push(
                d.text(self.runs_note.clone())
                    .size(d.px(14))
                    .color(c.accent),
            );
        }
        let languages = column![
            d.text("Python, JavaScript, TypeScript, Go, Java and Ruby")
                .size(d.px(15)),
            d.small("Rust Anything detects the language from your workload command.")
        ]
        .spacing(6);
        scrollable(
            column![
                section("Display", font.into()),
                section("This session", session.into()),
                section("Where new runs are stored", storage.into()),
                section("Source languages", languages.into()),
            ]
            .spacing(12)
            .max_width(640)
            .padding(iced::Padding {
                right: 14.,
                ..iced::Padding::ZERO
            }),
        )
        .height(FILL)
        .into()
    }
    fn pipeline(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let app = self.scope != Scope::Function;
        let stage = self.facts.as_ref().map_or("", |f| f.stage.as_str());
        let task = self.agent.is_empty() && !self.custom;
        let active = if self.busy {
            busy_stage(&self.progress)
        } else {
            match stage {
                "app_matched" | "on" => Some(5),
                "waiting_for_port" => Some(3),
                "app_incomplete" | "gate_failed" | "mismatch" | "slower" | "passed" => Some(4),
                _ => None,
            }
        };
        let mut track = row![].spacing(16).align_y(Alignment::Start);
        for (i, (name, _)) in [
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
            let failed = matches!(stage, "app_incomplete" | "mismatch" | "gate_failed");
            let state = step_state(i, active, failed, task, !self.busy && active == Some(5));
            let current = active == Some(i);
            let red = c.error;
            let bar = match state {
                Step::Done => c.success,
                Step::Failed => red,
                Step::Current => c.accent,
                Step::Skipped | Step::Pending => c.pending,
            };
            let word = state.label().get(4..).unwrap_or_default();
            track = track.push(
                column![
                    container(iced::widget::Space::new().width(FILL).height(3)).style(move |_| {
                        container::Style {
                            background: Some(bar.into()),
                            border: Border::default().rounded(2),
                            ..Default::default()
                        }
                    }),
                    column![
                        self.display
                            .text(name)
                            .font(Font::with_name("IBM Plex Mono"))
                            .size(self.display.px(14))
                            .color(match state {
                                Step::Failed => red,
                                Step::Done => c.text,
                                _ if current => c.accent,
                                Step::Skipped | Step::Pending => c.muted,
                                _ => c.text,
                            })
                            .width(FILL),
                        self.display
                            .text(word)
                            .size(self.display.px(12))
                            .color(c.muted)
                    ]
                    .spacing(2)
                ]
                .spacing(8)
                .width(FILL),
            );
        }
        track.into()
    }
    fn duplicate_list(&self, rows: &[&str]) -> Element<'_, Message> {
        let c = self.display.colors();
        let d = self.display;
        let mut list = column![
            button(d.text(if self.show_duplicates {
                "Hide duplicate cases".to_string()
            } else {
                format!("Show duplicate cases ({})", rows.len())
            }))
            .padding([6, 12])
            .style(key(false, false))
            .on_press(Message::Port(Action::Duplicates))
        ]
        .spacing(6);
        if self.show_duplicates {
            for row in rows {
                let text = match whole::duplicate_pair(row) {
                    (omitted, Some(original)) => {
                        format!("{omitted}: same input as {original}, omitted")
                    }
                    (other, None) => other.to_string(),
                };
                list = list.push(
                    d.text(text)
                        .size(d.px(14))
                        .color(c.text)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                );
            }
        }
        list.into()
    }
    fn task_preview_view(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let d = self.display;
        let mut view = column![
            button(d.text(if self.task_preview.is_some() {
                "Hide TASK.md"
            } else {
                "Preview TASK.md"
            }))
            .padding([9, 14])
            .style(key(false, false))
            .on_press(Message::Port(Action::TaskPreview))
        ]
        .spacing(8);
        match &self.task_preview {
            Some(Ok(task)) => {
                view = view.push(d.small(if task.cut {
                    "Read-only preview. Only the start of TASK.md is shown; open the run folder for the rest."
                } else {
                    "Read-only preview of TASK.md."
                }));
                view = view.push(
                    container(
                        scrollable(
                            d.text(task.text.clone())
                                .size(d.px(14))
                                .color(c.text)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                                .width(FILL),
                        )
                        .direction(thin())
                        .height(iced::Length::Fixed(220.)),
                    )
                    .padding(12)
                    .width(FILL)
                    .style(surface),
                );
            }
            Some(Err(why)) => view = view.push(d.text(why.clone()).size(d.px(15)).color(c.accent)),
            None => {}
        }
        view.into()
    }
    fn receipt(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let mut content = column![].spacing(18);
        // Result actions stay pinned under the report and wrap onto new lines, so large
        // text or a narrow panel never pushes them out of reach.
        let mut actions = None;
        if !self.result.is_empty() {
            let all = self.report_lines();
            let mut lines = all.into_iter();
            let headline = lines.next().unwrap_or("Run report");
            let passed = self.facts.as_ref().is_some_and(Facts::passed);
            content = content.push(self.display.small("Run report")).push(
                self.display
                    .text(headline)
                    .font(self.display.bold())
                    .size(self.display.px(22))
                    .color(if passed { c.success } else { c.accent }),
            );
            if self.result.lines().any(|l| counts(l).is_some()) {
                content = content.push(proof(
                    self.display,
                    &self.result,
                    self.facts.as_ref(),
                    false,
                ));
            }
            let mut info = column![].spacing(12);
            let duplicates: Vec<&str> = self
                .result
                .lines()
                .filter_map(|l| l.strip_prefix("Duplicate: "))
                .collect();
            let mut duplicates_shown = false;
            let mut whitespace_shown = false;
            if self.failures.len() > 1 {
                let at = self.failure.min(self.failures.len() - 1);
                info = info.push(
                    row![
                        button(
                            self.display
                                .text("Previous failure")
                                .size(self.display.px(14))
                        )
                        .padding([6, 12])
                        .style(key(false, false))
                        .on_press_maybe((at > 0).then_some(Message::Port(Action::Failure(at - 1)))),
                        button(self.display.text("Next failure").size(self.display.px(14)))
                            .padding([6, 12])
                            .style(key(false, false))
                            .on_press_maybe(
                                (at + 1 < self.failures.len())
                                    .then_some(Message::Port(Action::Failure(at + 1)))
                            ),
                    ]
                    .spacing(8),
                );
            }
            for line in lines {
                if counts(line).is_some() {
                    continue;
                }
                if line.starts_with("Duplicate: ") {
                    if !duplicates_shown {
                        duplicates_shown = true;
                        info = info.push(self.duplicate_list(&duplicates));
                    }
                    continue;
                }
                if whole::WHITESPACE_PREFIXES
                    .iter()
                    .any(|p| line.starts_with(p))
                {
                    if !whitespace_shown {
                        whitespace_shown = true;
                        info = info.push(
                            button(self.display.text(if self.show_whitespace {
                                "Hide whitespace"
                            } else {
                                "Show whitespace"
                            }))
                            .padding([6, 12])
                            .style(key(false, false))
                            .on_press(Message::Port(Action::Whitespace)),
                        );
                    }
                    if !self.show_whitespace {
                        continue;
                    }
                } else if let Some(input) = line.strip_prefix("Input: ") {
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
                                .color(c.text)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                        );
                    }
                    continue;
                }
                info = info.push(
                    self.display
                        .text(line)
                        .size(self.display.px(15))
                        .color(c.text)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                );
            }
            if let Some(found) = self
                .facts
                .as_ref()
                .and_then(|f| f.uncovered.as_ref())
                .filter(|u| u.has_list())
            {
                info = info.push(self.uncovered_list(found));
            }
            if let Some(times) = self.timeline.line(
                self.scope != Scope::Function,
                self.agent.is_empty() && !self.custom && !self.deepseek,
            ) {
                info = info.push(
                    column![
                        self.display.text(times).size(self.display.px(14)).color(c.text),
                        self.display
                            .text("Wall-clock time of this run on this machine. It is not a speed comparison.")
                            .size(self.display.px(13))
                            .color(c.muted),
                    ]
                    .spacing(4),
                );
            }
            if self.run_dir.is_some() {
                if is_prepared(headline) {
                    info = info.push(self.task_preview_view());
                }
                if !self.note.is_empty() {
                    info = info.push(
                        self.display
                            .text(&self.note)
                            .size(self.display.px(15))
                            .color(c.accent),
                    );
                }
            }
            if self.run_dir.is_some() {
                info = info.push(
                    button(self.display.text(if self.code_loading {
                        "Loading…"
                    } else if self.code.is_some() {
                        "Hide source and port"
                    } else {
                        "Compare source and port"
                    }))
                    .padding([6, 12])
                    .style(key(false, false))
                    .on_press_maybe(
                        (!self.code_loading).then_some(Message::Port(Action::CompareCode)),
                    ),
                );
                if let Some((source, port)) = &self.code {
                    for view in [source, port] {
                        let body: Element<'_, Message> = match &view.text {
                            Ok(text) => scrollable(
                                self.display
                                    .text(text)
                                    .size(self.display.px(13))
                                    .font(Font::with_name("IBM Plex Mono"))
                                    .wrapping(iced::widget::text::Wrapping::None),
                            )
                            .direction(iced::widget::scrollable::Direction::Both {
                                vertical: Default::default(),
                                horizontal: Default::default(),
                            })
                            .height(self.display.px(14) * 18.)
                            .into(),
                            Err(why) => self
                                .display
                                .text(why)
                                .size(self.display.px(14))
                                .color(c.accent)
                                .into(),
                        };
                        info = info.push(
                            column![
                                self.display
                                    .text(&view.name)
                                    .font(self.display.bold())
                                    .size(self.display.px(14)),
                                container(body).padding(10).width(FILL).style(surface),
                            ]
                            .spacing(6),
                        );
                    }
                }
            }
            content = content.push(info);
            let mut bar = row![].spacing(10);
            if self.run_dir.is_some() {
                bar = bar.push(
                    button(self.display.text("Open run folder"))
                        .padding([9, 14])
                        .style(key(true, false))
                        .on_press(Message::Port(Action::Reveal)),
                );
            }
            bar = bar
                .push(
                    button(self.display.text("Copy report"))
                        .padding([9, 16])
                        .style(key(false, false))
                        .on_press(Message::Port(Action::Copy)),
                )
                .push(
                    button(self.display.text("Copy summary"))
                        .padding([9, 16])
                        .style(key(false, false))
                        .on_press(Message::Port(Action::CopySummary)),
                )
                .push(self.run_dir.as_ref().map(|dir| {
                    button(self.display.text("Save report…"))
                        .padding([9, 16])
                        .style(key(false, false))
                        .on_press(Message::Port(Action::SaveReport(dir.clone())))
                }));
            actions = Some(bar.wrap().vertical_spacing(10));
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
                let phase = bar_phase(self.elapsed, self.calm);
                let bar = row![
                    iced::widget::Space::new().width(Length::FillPortion(phase)),
                    container(iced::widget::Space::new())
                        .height(4)
                        .width(Length::FillPortion(200))
                        .style(move |_| container::Style {
                            background: Some(c.accent.into()),
                            ..Default::default()
                        }),
                    iced::widget::Space::new().width(Length::FillPortion(802 - phase))
                ];
                content = content.push(container(bar).style(move |_| container::Style {
                    background: Some(c.pending.into()),
                    ..Default::default()
                }));
                let mut log = self.progress.lines();
                content = content.push(
                    self.display
                        .text(log.next().unwrap_or("Working…"))
                        .color(c.accent)
                        .size(self.display.px(17)),
                );
                if self.scope == Scope::Function {
                    content = content.push(proof(self.display, &self.progress, None, true));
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
                    .width(self.report_width())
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
                            .color(c.accent),
                        column![self.display.label(title), self.display.small(detail)]
                            .spacing(5)
                            .width(FILL)
                    ]
                    .spacing(16),
                );
            }
            content = content.push(self.display.small("Only run trusted code. The copy runs with your permissions and can access other files."));
        }
        let mut body = column![scrollable(content.padding([0, 8])).height(FILL)].spacing(16);
        if let Some(actions) = actions {
            body = body.push(container(actions).padding([0, 8]));
        }
        container(body)
            .style(surface)
            .height(FILL)
            .padding(25)
            .width(self.report_width())
            .into()
    }
    fn uncovered_list(&self, found: &Uncovered) -> Element<'_, Message> {
        let cases = !found.case_lines().is_empty();
        let mut buttons = row![
            button(self.display.text(if self.show_uncovered {
                "Hide what is not covered"
            } else {
                "Show what is not covered"
            }))
            .padding([6, 12])
            .style(key(false, false))
            .on_press(Message::Port(Action::Uncovered))
        ]
        .spacing(10);
        if cases {
            buttons = buttons.push(
                button(self.display.text("Copy case lines"))
                    .padding([6, 12])
                    .style(key(false, false))
                    .on_press(Message::Port(Action::CopyCases)),
            );
        }
        let mut list = column![buttons.wrap()].spacing(8);
        if self.show_uncovered {
            for line in found.list() {
                list = list.push(
                    self.display
                        .text(line)
                        .font(Font::with_name("IBM Plex Mono"))
                        .size(self.display.px(13))
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                );
            }
            list = list.push(self.display.small(
                "The list is read from the source of the whole project and may be incomplete.",
            ));
            if cases {
                list = list.push(self.display.small(
                    "Case lines are starting points. Fill in missing values before adding them to your cases file.",
                ));
            }
        }
        list.into()
    }
    fn report_width(&self) -> Length {
        if self.report_w > 0. {
            Length::Fixed(self.report_w.min(self.report_max()))
        } else {
            Length::FillPortion(2)
        }
    }
    fn report_max(&self) -> f32 {
        let window = if self.window_w > 0. {
            self.window_w
        } else {
            1180.
        };
        let side = if self.sidebar_hidden {
            0.
        } else {
            self.sidebar_width() + 5.
        };
        (window - side - 52. - 22. - 600.).max(320.)
    }
    fn sidebar_width(&self) -> f32 {
        if self.sidebar_w > 0. {
            self.sidebar_w
        } else {
            240.
        }
    }
    /// Where new runs go: the folder chosen in Settings, or the default data folder.
    fn runs_root(&self) -> Option<PathBuf> {
        self.runs_home.clone().or_else(ports_dir)
    }
    fn with_runs(mut self) -> Self {
        self.runs = self.runs_root().map(|d| load_runs(&d)).unwrap_or_default();
        self
    }
    /// Tab order of the port form. Approval and Run come last, so a run is never started
    /// by moving focus alone.
    fn focus_order(&self) -> Vec<Focus> {
        if self.page != Page::Port || self.busy {
            return vec![];
        }
        let mut order = vec![
            Focus::Folder,
            Focus::Scope(Scope::Function),
            Focus::Scope(Scope::Cli),
            Focus::Scope(Scope::Http),
            Focus::Workload,
            Focus::Cases,
        ];
        order.extend(AGENT_IDS.map(Focus::Agent));
        order.extend([Focus::Trust, Focus::Run]);
        order
    }
    fn focused(&self, f: Focus) -> bool {
        self.kbd == Some(f)
    }
    fn save_layout(&self) {
        if cfg!(test) {
            return;
        }
        if let Some(path) = Display::path().map(|p| p.with_file_name("layout.json")) {
            self.save_layout_to(&path);
        }
    }
    fn save_layout_to(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(
            path,
            serde_json::json!({
                "sidebar": self.sidebar_w,
                "report": self.report_w,
                "hidden": self.sidebar_hidden,
                "stages": !self.hide_pipeline,
                "log": !self.hide_log,
            })
            .to_string(),
        );
    }
    fn restore_tool(mut self) -> Self {
        let Some(path) = self.tool_file.clone() else {
            return self;
        };
        let saved = remember::load(&path);
        self.remember_tool = saved.remember;
        if let Some(got) = remember::restore(&saved, |b| self.has(b)) {
            self.deepseek = got.tool == "deepseek";
            self.agent = match got.tool {
                "task" | "deepseek" => String::new(),
                tool => tool.into(),
            };
            self.tool_note = got.note;
        }
        self
    }
    fn save_tool(&mut self) {
        let Some(path) = &self.tool_file else { return };
        if !self.remember_tool && !path.exists() {
            return;
        }
        // A custom adapter is never saved: keep the last built-in choice on disk.
        let name = remember::name(&self.agent, self.deepseek, self.custom)
            .or_else(|| remember::load(path).tool);
        self.tool_unsaved = remember::save(path, self.remember_tool, name).is_err();
    }
    fn load_layout(mut self) -> Self {
        let data: serde_json::Value = Display::path()
            .map(|p| p.with_file_name("layout.json"))
            .and_then(|p| fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        self.sidebar_w = data["sidebar"].as_f64().unwrap_or(0.) as f32;
        self.report_w = data["report"].as_f64().unwrap_or(0.) as f32;
        self.sidebar_hidden = data["hidden"].as_bool().unwrap_or(false);
        self.hide_pipeline = !data["stages"].as_bool().unwrap_or(true);
        self.hide_log = !data["log"].as_bool().unwrap_or(true);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Split {
    Sidebar,
    Report,
}

fn thin() -> iced::widget::scrollable::Direction {
    iced::widget::scrollable::Direction::Vertical(
        iced::widget::scrollable::Scrollbar::new()
            .width(4)
            .scroller_width(4)
            .margin(2),
    )
}

fn splitter<'a>(split: Split, width: f32, line: Color) -> Element<'a, Message> {
    iced::widget::mouse_area(
        container(
            container(iced::widget::Space::new().width(1).height(FILL)).style(move |_| {
                container::Style {
                    background: Some(line.into()),
                    ..Default::default()
                }
            }),
        )
        .center_x(width)
        .height(FILL),
    )
    .on_press(Message::Port(Action::Drag(Some(split))))
    .on_double_click(Message::Port(Action::ResetSplit(split)))
    .interaction(iced::mouse::Interaction::ResizingHorizontally)
    .into()
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Page {
    #[default]
    Port,
    Assess,
    Runs,
    Tools,
    Settings,
}

#[derive(Debug, Clone, Default)]
struct RunEntry {
    dir: PathBuf,
    headline: String,
    details: Vec<String>,
    verdict: Option<bool>,
    project: String,
    scope: String,
    tool: String,
    workload: String,
    age: String,
    retry: bool,
}

fn runs_home_file() -> Option<PathBuf> {
    Display::path().map(|p| p.with_file_name("storage.json"))
}

fn load_runs_home() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let data: serde_json::Value = fs::read(runs_home_file()?)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())?;
    Some(PathBuf::from(data["runs"].as_str()?)).filter(|p| p.is_absolute())
}

/// Saves the chosen location and returns a note for the Runs page.
fn save_runs_home(dir: Option<&Path>) -> String {
    let saved = cfg!(test)
        || runs_home_file().is_some_and(|f| {
            f.parent().is_some_and(|p| fs::create_dir_all(p).is_ok())
                && fs::write(
                    f,
                    serde_json::json!({ "runs": dir.map(|d| d.display().to_string()) }).to_string(),
                )
                .is_ok()
        });
    let place = match dir {
        Some(_) => "New runs go to the chosen folder.",
        None => "New runs go to the default folder.",
    };
    if saved {
        format!("{place} Existing runs stay where they are.")
    } else {
        format!("{place} The choice could not be saved and lasts until you quit.")
    }
}

/// A folder new runs can be written to. Checked when chosen and again before each run.
fn usable_runs_home(dir: &Path) -> Result<PathBuf, String> {
    if !dir.is_absolute() || !dir.is_dir() {
        return Err("The folder for new runs no longer exists. Choose another in Settings.".into());
    }
    tempfile::Builder::new()
        .prefix(".rustify-write-check")
        .tempfile_in(dir)
        .map(drop)
        .map_err(|_| {
            "Rustify cannot write to the folder for new runs. Choose another in Settings."
                .to_string()
        })?;
    Ok(dir.to_path_buf())
}

fn bytes(n: u64) -> String {
    match n {
        n if n >= 1 << 30 => format!("{:.1} GB", n as f64 / f64::from(1u32 << 30)),
        n if n >= 1 << 20 => format!("{:.0} MB", n as f64 / f64::from(1u32 << 20)),
        n if n >= 1 << 10 => format!("{:.0} KB", n as f64 / 1024.),
        n => format!("{n} B"),
    }
}

/// Bytes used under a folder. Links are counted as links, never followed.
fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).into_iter().flatten().flatten() {
            let Ok(meta) = entry.path().symlink_metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                total += meta.len();
            }
        }
    }
    total
}

/// Only a finished run folder made by Rustify, directly inside the runs folder, may be
/// deleted: never a link, another folder, or anything while a run is active.
fn removable_run(root: Option<&Path>, dir: &Path, busy: bool) -> Result<(), &'static str> {
    if busy {
        return Err("Wait for the active run to finish before deleting run folders.");
    }
    let meta = dir
        .symlink_metadata()
        .map_err(|_| "That run folder no longer exists.")?;
    let named = dir
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("port-"));
    let made_here =
        dir.join("rustify-run.json").is_file() || dir.join("source/.git/HEAD").is_file();
    let root = root
        .and_then(|r| r.canonicalize().ok())
        .ok_or("No runs folder is available.")?;
    let parent = dir.parent().and_then(|p| p.canonicalize().ok());
    if !meta.is_dir() || !named || !made_here || parent.as_deref() != Some(root.as_path()) {
        return Err("Only Rustify run folders inside the runs folder can be deleted here.");
    }
    Ok(())
}

fn remove_run(root: Option<&Path>, dir: &Path, busy: bool) -> Result<(), String> {
    removable_run(root, dir, busy)?;
    // remove_dir_all deletes links inside the run, not what they point to.
    fs::remove_dir_all(dir).map_err(|e| format!("Could not delete the run folder: {e}"))
}

fn ports_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|home| home.join("Rustify RA").join("ports"))
}

fn age(modified: std::time::SystemTime, now: std::time::SystemTime) -> String {
    let secs = now
        .duration_since(modified)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    match secs {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..86400 => format!("{} h ago", secs / 3600),
        86400..172800 => "yesterday".into(),
        _ => format!("{} days ago", secs / 86400),
    }
}

fn load_runs(dest: &Path) -> Vec<RunEntry> {
    let now = std::time::SystemTime::now();
    let mut runs: Vec<_> = fs::read_dir(dest)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("port-") && e.path().is_dir())
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    runs.sort_by_key(|r| std::cmp::Reverse(r.0));
    runs.into_iter()
        .take(100)
        .map(|(modified, dir)| {
            let meta: serde_json::Value = fs::read(dir.join("rustify-run.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            let field = |k: &str| meta[k].as_str().unwrap_or_default().to_string();
            let result = field("result");
            let headline = result.lines().next().unwrap_or_default();
            let facts = Facts::load(&meta["report"]);
            let mut details: Vec<_> = result.lines().skip(1).map(String::from).collect();
            if facts.is_none() && evidence::old_pass(headline) {
                details.push(evidence::OLD_RUN.into());
            }
            RunEntry {
                details,
                verdict: (!headline.is_empty()).then(|| {
                    facts
                        .as_ref()
                        .map_or_else(|| evidence::old_pass(headline), Facts::passed)
                }),
                headline: if headline.is_empty() {
                    "Result not saved".into()
                } else if let Some(title) = facts.as_ref().and_then(Facts::title) {
                    title.into()
                } else {
                    evidence::old_title(headline)
                },
                project: Path::new(&field("project"))
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                scope: field("scope"),
                tool: field("tool"),
                workload: field("workload"),
                age: age(modified, now),
                retry: meta["settings"].is_object() && meta["settings"]["project"].is_string(),
                dir,
            }
        })
        .collect()
}

struct Kept {
    dir: PathBuf,
    commit: String,
}

fn save_run(kept: &Kept, form: &Form, report: &Report) -> std::io::Result<()> {
    let scope = match form.scope {
        Scope::Function => "Function",
        Scope::Cli => "Whole CLI app",
        Scope::Http => "HTTP server",
    };
    let tool = if form.deepseek {
        "DeepSeek handoff".to_string()
    } else if form.agent.is_empty() {
        "Task only".to_string()
    } else {
        form.agent.clone()
    };
    let result: Vec<_> = report
        .text
        .lines()
        .filter(|l| {
            !l.starts_with("Input: ")
                && !l.starts_with("Duplicate: ")
                && !whole::WHITESPACE_PREFIXES.iter().any(|p| l.starts_with(p))
        })
        .collect();
    let data = serde_json::json!({
        "project": form.source.as_ref().map(|p| p.display().to_string()),
        "workload": form.workload,
        "scope": scope,
        "tool": tool,
        "result": result.join("\n"),
        "report": report.facts.as_ref().map(Facts::save),
        "rust_anything": form.ra.version().unwrap_or_default(),
        "rustify": env!("CARGO_PKG_VERSION"),
        "finished": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .ok(),
        // What "Retry with the same settings" restores. Never the approval, an adapter
        // path or recorded inputs.
        "settings": {
            "project": form.source.as_ref().map(|p| p.display().to_string()),
            "commit": kept.commit,
            "scope": match form.scope {
                Scope::Function => "function",
                Scope::Cli => "cli",
                Scope::Http => "http",
            },
            "workload": form.workload,
            "function": form.function,
            "inputs": form.inputs,
            "json_by_value": form.json_by_value,
            "single_attempt": form.single_attempt,
            "timeout": form.timeout,
            "subdir": form.subdir,
            "tool": if form.deepseek {
                "deepseek"
            } else if form.custom {
                "custom"
            } else {
                form.agent.as_str()
            },
        },
    });
    fs::write(
        kept.dir.join("rustify-run.json"),
        serde_json::to_vec_pretty(&data)?,
    )
}

/// The failed cases of a finished whole-app run, read from its saved report.
fn load_failures(dir: &Path) -> Vec<String> {
    fs::read(dir.join("report.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .map(|v| whole::all_mismatches(&v))
        .unwrap_or_default()
}

/// What is announced when a run ends: its headline from a fixed list, never paths, logs
/// or inputs. A run the user stopped is not announced.
fn announcement(report: &Report) -> Option<String> {
    let headline = report.text.lines().next().unwrap_or_default();
    if headline.starts_with(STOPPED) {
        return None;
    }
    let title = report
        .facts
        .as_ref()
        .map_or(headline, |f| f.headline())
        .trim_end_matches('.');
    Some(if !evidence::is_title(headline) {
        "Rustify run ended with an error. The details are in the window.".into()
    } else if report.facts.as_ref().is_some_and(Facts::passed) {
        format!("Rustify run finished: {title}")
    } else {
        format!("Rustify run finished without a matching port: {title}")
    })
}

fn announce_command(text: &str) -> Option<(&'static str, Vec<String>)> {
    if cfg!(target_os = "macos") {
        // The text is passed as an argument after `--`, never as part of the script or an option.
        Some((
            "osascript",
            vec![
                "-e".into(),
                "on run argv".into(),
                "-e".into(),
                "display notification (item 1 of argv) with title \"Rustify\"".into(),
                "-e".into(),
                "end run".into(),
                "--".into(),
                text.into(),
            ],
        ))
    } else if cfg!(windows) {
        None
    } else {
        Some((
            "notify-send",
            vec![
                "--app-name=Rustify".into(),
                "--".into(),
                "Rustify".into(),
                text.into(),
            ],
        ))
    }
}

/// Shows a system notification once, which screen readers read out. The toolkit has no
/// accessibility tree yet, so a notification is the only way to reach them.
fn announce(text: &str) {
    if cfg!(test) {
        return;
    }
    let Some((program, args)) = announce_command(text) else {
        return;
    };
    std::thread::spawn(move || {
        let _ = process(program)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

struct RetrySettings {
    project: PathBuf,
    commit: Option<String>,
    scope: Scope,
    workload: String,
    function: String,
    inputs: String,
    json_by_value: bool,
    single_attempt: bool,
    timeout: String,
    subdir: String,
    tool: String,
}

fn retry_settings(dir: &Path) -> Result<RetrySettings, String> {
    let meta: serde_json::Value = fs::read(dir.join("rustify-run.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or("This run has no saved settings to retry.")?;
    let s = &meta["settings"];
    let text = |k: &str| s[k].as_str().unwrap_or_default().to_string();
    let project = PathBuf::from(text("project"));
    if !project.is_absolute() || !project.is_dir() {
        return Err("The project folder of this run no longer exists.".into());
    }
    Ok(RetrySettings {
        project,
        commit: s["commit"]
            .as_str()
            .filter(|c| c.len() >= 7 && c.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(String::from),
        scope: match s["scope"].as_str() {
            Some("cli") => Scope::Cli,
            Some("http") => Scope::Http,
            Some("function") => Scope::Function,
            _ => return Err("This run has no saved settings to retry.".into()),
        },
        workload: text("workload"),
        function: text("function"),
        inputs: text("inputs"),
        json_by_value: s["json_by_value"].as_bool().unwrap_or(false),
        single_attempt: s["single_attempt"].as_bool().unwrap_or(false),
        timeout: text("timeout"),
        subdir: text("subdir"),
        tool: text("tool"),
    })
}

/// One executable name on PATH, without arguments, that is not a built-in agent.
fn adapter_name_ok(name: &str) -> bool {
    resolve::is_plain_name(name) && !matches!(name, "claude" | "codex" | "opencode")
}

const DRY_RUN_TASK: &str = "Rustify adapter dry run. This is a synthetic task in an empty temporary folder, not a migration. Read this text from standard input, optionally write a file named adapter-check.txt in the current folder, and exit with status 0. Do not contact a provider or change anything outside this folder.\n";

/// Force-ends a child's whole process group/tree so no background descendant lingers.
pub(crate) fn kill_tree(pid: u32) {
    #[cfg(unix)]
    let _ = process("kill")
        .args(["-s", "KILL", "--", &format!("-{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    #[cfg(windows)]
    let _ = process("taskkill")
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Starts a local adapter the way a migration does, but on a synthetic task in an empty
/// temporary folder, and reports how it ended. No project file or recorded input is used.
fn adapter_dry_run(name: &str, timeout: std::time::Duration) -> Result<String, String> {
    if !adapter_name_ok(name) {
        return Err("Enter one adapter name on PATH without arguments.".into());
    }
    let exe = which(name).ok_or(format!("{name} was not found on PATH."))?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let started = std::time::Instant::now();
    let mut child = process(&exe)
        .current_dir(dir.path())
        .env("PATH", tool_path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{name} could not be started: {e}"))?;
    let pid = child.id();
    let mut stdin = child.stdin.take().unwrap();
    let (writer_tx, writer_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        use std::io::Write;
        let _ = writer_tx.send(stdin.write_all(DRY_RUN_TASK.as_bytes()).is_ok());
    });
    let read = |pipe: Option<Box<dyn std::io::Read + Send>>| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut out = vec![];
            if let Some(mut p) = pipe {
                use std::io::Read;
                let _ = p.by_ref().take(64 * 1024).read_to_end(&mut out);
                let _ = std::io::copy(&mut p, &mut std::io::sink());
            }
            let _ = tx.send(out);
        });
        rx
    };
    let out_rx = read(child.stdout.take().map(|p| Box::new(p) as _));
    let err_rx = read(child.stderr.take().map(|p| Box::new(p) as _));
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(status);
        }
        if started.elapsed() > timeout {
            // End the adapter's whole process group so no child keeps running.
            kill_tree(pid);
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let took = format!("{:.1}s", started.elapsed().as_secs_f32());
    let collect = |rx: std::sync::mpsc::Receiver<Vec<u8>>| {
        let wait = std::time::Duration::from_millis(200);
        match rx.recv_timeout(wait) {
            Ok(v) => v,
            Err(_) => {
                // A background descendant kept the pipe open after the adapter exited.
                kill_tree(pid);
                rx.recv_timeout(wait).unwrap_or_default()
            }
        }
    };
    let sent = writer_rx
        .recv_timeout(std::time::Duration::from_millis(200))
        .unwrap_or(false);
    let (out, err) = (collect(out_rx), collect(err_rx));
    let mut files: Vec<String> = fs::read_dir(dir.path())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    let first = |b: &[u8]| {
        let text = String::from_utf8_lossy(b);
        let line = text
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or_default();
        line.chars()
            .filter(|c| !c.is_control())
            .take(160)
            .collect::<String>()
    };
    let mut lines = vec![match status {
        Some(s) if s.success() => {
            format!("Adapter test passed: {name} exited with status 0 after {took}.")
        }
        Some(s) => format!(
            "Adapter test failed: {name} exited with {} after {took}.",
            s.code()
                .map_or("a signal".into(), |c| format!("status {c}"))
        ),
        None => format!(
            "Adapter test failed: {name} did not finish within {}s and was stopped.",
            timeout.as_secs()
        ),
    }];
    lines.push(if sent {
        "It accepted the whole task on standard input.".into()
    } else {
        "It closed standard input before taking the whole task.".into()
    });
    if !files.is_empty() {
        lines.push(format!(
            "Files it wrote in the test folder: {}.",
            files.join(", ")
        ));
    }
    for (label, bytes) in [("Output", &out), ("Errors", &err)] {
        let line = first(bytes);
        if !line.is_empty() {
            lines.push(format!("{label}: {line}"));
        }
    }
    Ok(lines.join("\n"))
}

/// A read-only file shown next to another, trimmed so the view stays responsive.
#[derive(Debug, Clone, PartialEq)]
struct CodeView {
    name: String,
    text: Result<String, String>,
}

const CODE_LIMIT: usize = 200 * 1024;
const CODE_LINE: usize = 400;

impl CodeView {
    fn missing(name: &str, why: &str) -> Self {
        CodeView {
            name: name.into(),
            text: Err(why.into()),
        }
    }
    /// Reads a file inside the run folder. Over 200 KB is cut, long lines are shortened.
    fn read(run: &Path, path: &Path, name: &str) -> Self {
        let inside = run
            .canonicalize()
            .ok()
            .zip(path.canonicalize().ok())
            .is_some_and(|(r, p)| p.starts_with(r) && p.is_file());
        if !inside {
            return Self::missing(name, "Not found in the run folder.");
        }
        let Ok(bytes) = fs::read(path) else {
            return Self::missing(name, "Could not be read.");
        };
        let cut = bytes.len() > CODE_LIMIT;
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(CODE_LIMIT)]);
        let mut out: Vec<String> = text
            .lines()
            .map(|l| {
                if l.chars().count() > CODE_LINE {
                    format!(
                        "{}… (line shortened)",
                        l.chars().take(CODE_LINE).collect::<String>()
                    )
                } else {
                    l.to_string()
                }
            })
            .collect();
        if cut {
            out.push(format!(
                "… Only the first {} KB are shown.",
                CODE_LIMIT / 1024
            ));
        }
        CodeView {
            name: name.into(),
            text: Ok(out.join("\n")),
        }
    }
}

/// The original source and the generated Rust of a run, as far as they can be found.
fn code_views(run: &Path, workload: &str, scope: Scope, subdir: &str) -> (CodeView, CodeView) {
    let copy = run.join("source");
    if scope == Scope::Function {
        let report = read_report(&run.join("report.json"), &[]).unwrap_or_default();
        let source = match report["pick"]["file"].as_str() {
            Some(file) => CodeView::read(run, &copy.join(file), file),
            None => CodeView::missing("Original", "The report names no source file."),
        };
        let port = match report["crate_dir"].as_str() {
            Some(dir) => {
                let path = copy.join(dir).join("src/port.rs");
                let name = path
                    .strip_prefix(&copy)
                    .map(|p| {
                        let name = p.display().to_string();
                        if cfg!(windows) {
                            name.replace('\\', "/")
                        } else {
                            name
                        }
                    })
                    .unwrap_or_else(|_| "src/port.rs".into());
                CodeView::read(run, &path, &name)
            }
            None => CodeView::missing("src/port.rs", "No Rust crate was created."),
        };
        return (source, port);
    }
    let copy = copy.join(subdir.trim());
    let entry = shlex::split(workload)
        .unwrap_or_default()
        .into_iter()
        .skip(1)
        .find(|a| !a.starts_with('-') && copy.join(a).is_file());
    let source = match entry {
        Some(file) => CodeView::read(run, &copy.join(&file), &file),
        None => CodeView::missing("Original", "The command names no file in the project."),
    };
    let port = CodeView::read(
        run,
        &run.join("work/rust-port/src/main.rs"),
        "rust-port/src/main.rs",
    );
    (source, port)
}

fn install_hint(bin: &str) -> &'static str {
    match bin {
        "rust-anything" => "cargo install rust-anything",
        "git" => "Install Git from git-scm.com",
        "cargo" => "Install Rust from rustup.rs",
        "claude" => "npm install -g @anthropic-ai/claude-code",
        "codex" => "npm install -g @openai/codex",
        "opencode" => "npm install -g opencode-ai",
        _ => "",
    }
}

/// A control on the port form that Tab can reach.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Focus {
    Folder,
    Scope(Scope),
    Workload,
    Cases,
    Agent(&'static str),
    Trust,
    Run,
}

const AGENT_IDS: [&str; 6] = ["", "claude", "codex", "opencode", "deepseek", "custom"];

fn workload_id() -> iced::widget::Id {
    iced::widget::Id::new("rustify-workload")
}
fn cases_id() -> iced::widget::Id {
    iced::widget::Id::new("rustify-cases")
}

/// Draws a visible ring around the control that has keyboard focus.
fn ring<F: Fn(&Theme, button::Status) -> button::Style>(
    style: F,
    on: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t, st| {
        let mut s = style(t, st);
        if on {
            s.border = Border {
                color: colors::of(t).accent,
                width: 2.,
                radius: s.border.radius,
            };
        }
        s
    }
}

fn shortcut(key: &iced::keyboard::Key) -> Option<Action> {
    use iced::keyboard::{Key, key::Named};
    match key.as_ref() {
        Key::Character("1") | Key::Character("n") => Some(Action::Page(Page::Port)),
        Key::Character("b") => Some(Action::ToggleSidebar),
        Key::Character("2") => Some(Action::Page(Page::Runs)),
        Key::Character("3") => Some(Action::Page(Page::Tools)),
        Key::Character("5") => Some(Action::Page(Page::Assess)),
        Key::Character(",") | Key::Character("4") => Some(Action::Page(Page::Settings)),
        Key::Named(Named::Enter) => Some(Action::Run),
        Key::Character(".") => Some(Action::Stop),
        _ => None,
    }
}

/// A run that stopped after writing TASK.md. The rest of the headline is wording that can change.
fn is_prepared(headline: &str) -> bool {
    headline.starts_with("Task prepared")
}

fn nav_item(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t, state| {
        let c = colors::of(t);
        let hover = matches!(state, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if active {
                Some(c.selected.into())
            } else if hover {
                Some(c.hover.into())
            } else {
                None
            },
            text_color: if active { c.accent } else { c.text },
            border: Border::default().rounded(8),
            ..Default::default()
        }
    }
}

static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static RUNNING: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());
/// Tests that run tracked processes hold this, so the Stop test cannot cancel or kill them.
#[cfg(test)]
static TRACKED: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn stop_requested() -> bool {
    STOP.load(std::sync::atomic::Ordering::SeqCst)
}

fn track(pid: u32, on: bool) {
    let mut list = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    if on {
        list.push(pid);
    } else {
        list.retain(|p| *p != pid);
    }
}

fn stop_all() {
    STOP.store(true, std::sync::atomic::Ordering::SeqCst);
    let list = RUNNING.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for pid in list {
        #[cfg(unix)]
        let _ = process("kill")
            .args(["-s", "TERM", "--", &format!("-{pid}")])
            .status();
        #[cfg(windows)]
        let _ = process("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .status();
    }
}

fn wait_tracked(child: std::process::Child) -> std::io::Result<std::process::Output> {
    let pid = child.id();
    track(pid, true);
    let out = child.wait_with_output();
    track(pid, false);
    if stop_requested() {
        return Err(std::io::Error::other(STOPPED));
    }
    out
}

fn run_tracked(cmd: &mut Command) -> std::io::Result<std::process::Output> {
    if stop_requested() {
        return Err(std::io::Error::other(STOPPED));
    }
    wait_tracked(cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?)
}

const STOPPED: &str = "Run stopped";

#[derive(Debug, Clone)]
enum Action {
    Stop,
    Display(Display),
    SystemTheme(iced::theme::Mode),
    JsonByValue(bool),
    Page(Page),
    ShowRun(PathBuf),
    Failure(usize),
    Retry(PathBuf),
    Subdir(String),
    PickRunsHome,
    RunsHome(Option<PathBuf>),
    DefaultRunsHome,
    MeasureRuns,
    Sizes(Vec<(PathBuf, u64)>),
    AskRemove(Option<PathBuf>),
    Remove(PathBuf),
    AskRecheck(Option<PathBuf>),
    Recheck(PathBuf),
    Rechecked(Result<String, String>),
    CloseRequested,
    StayOpen,
    StopAndClose,
    TestAdapter,
    AdapterTested(String),
    CompareCode,
    Code(Box<(CodeView, CodeView)>),
    FocusMove(bool),
    Activate,
    ClearFocus,
    ToggleSidebar,
    Drag(Option<Split>),
    DragTo(f32),
    ResetSplit(Split),
    WindowWidth(f32),
    OpenRun(PathBuf),
    SaveReport(PathBuf),
    ReportFile(String, Option<PathBuf>),
    CopyText(String),
    Pipeline(bool),
    Log(bool),
    RememberTool(bool),
    Tick,
    Browse,
    BrowseCases,
    CasesFile(Option<PathBuf>),
    SaveStarter,
    StarterPath(Option<PathBuf>),
    Folder(Option<PathBuf>),
    Workload(String),
    Progress(String),
    Function(String),
    Timeout(String),
    Scope(Scope),
    Agent(&'static str),
    Adapter(String),
    SingleAttempt(bool),
    Trust(bool),
    Run,
    Finished(Report, Option<PathBuf>),
    Copy,
    Input,
    Uncovered,
    CopyCases,
    Whitespace,
    Duplicates,
    CopySummary,
    Reveal,
    TaskPreview,
    Target(String),
    AssessScope(&'static str),
    KeyDraft(String),
    SaveKey,
    ForgetKey,
    Measure,
    Measured(Result<assess::Measured, String>),
    Snapshot(Result<(PathBuf, String), String>),
    Preview,
    Score,
    Scored(Result<serde_json::Value, String>),
    Version(Result<version::Status, String>),
    CopyAssess,
    GetPro,
    CaseExamples,
}

#[derive(Default, Clone)]
struct Form {
    display: Display,
    display_unsaved: bool,
    json_by_value: bool,
    page: Page,
    stopping: bool,
    close_prompt: bool,
    closing: bool,
    kbd: Option<Focus>,
    selected: Option<PathBuf>,
    flash: String,
    sidebar_hidden: bool,
    sidebar_w: f32,
    report_w: f32,
    window_w: f32,
    drag: Option<Split>,
    runs: Vec<RunEntry>,
    runs_note: String,
    runs_home: Option<PathBuf>,
    sizes: Vec<(PathBuf, u64)>,
    measuring: bool,
    confirm_remove: Option<PathBuf>,
    confirm_recheck: Option<PathBuf>,
    rechecking: bool,
    hide_pipeline: bool,
    hide_log: bool,
    source: Option<PathBuf>,
    snapshot: String,
    snapshot_pending: bool,
    workload: String,
    function: String,
    scope: Scope,
    inputs: String,
    timeout: String,
    cases_note: String,
    starter_note: String,
    subdir: String,
    progress: String,
    updates: Option<iced::futures::channel::mpsc::UnboundedSender<String>>,
    agent: String,
    custom: bool,
    single_attempt: bool,
    deepseek: bool,
    remember_tool: bool,
    tool_file: Option<PathBuf>,
    tool_note: String,
    tool_unsaved: bool,
    trusted: bool,
    // Set when the trust box is ticked: Some(full commit), or Some("") when there was none.
    approved: Option<String>,
    busy: bool,
    started: Option<std::time::Instant>,
    elapsed: std::time::Duration,
    result: String,
    facts: Option<Facts>,
    show_input: bool,
    show_uncovered: bool,
    show_whitespace: bool,
    show_duplicates: bool,
    failures: Vec<String>,
    failure: usize,
    timeline: Timeline,
    adapter_test: String,
    adapter_testing: bool,
    code: Option<(CodeView, CodeView)>,
    code_loading: bool,
    run_dir: Option<PathBuf>,
    task_preview: Option<Result<preview::TaskPreview, String>>,
    note: String,
    found: Vec<(&'static str, PathBuf)>,
    ra: version::Status,
    calm: bool,
    assess: assess::State,
}

const CASE_EXAMPLES: &str =
    "https://github.com/erkamyaman/rustify/blob/main/docs/rustify.md#write-cli-cases";

/// A picked cases file as a path relative to the project root, with forward slashes.
fn case_path(root: &Path, file: &Path) -> Result<String, String> {
    let outside = || {
        "That file is outside the project. Rustify copies only the project's committed files, so choose a cases file inside the project folder.".to_string()
    };
    let root = root.canonicalize().map_err(|_| outside())?;
    let file = file.canonicalize().map_err(|_| outside())?;
    let rel = file.strip_prefix(&root).map_err(|_| outside())?;
    if rel.as_os_str().is_empty() {
        return Err(outside());
    }
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    Ok(parts.join("/"))
}

const CLI_STARTER: &str = r#"{"name":"help","args":["--help"]}
{"name":"typical","args":["input.txt"]}
{"name":"from-stdin","args":[],"stdin":"first line\nsecond line\n"}
{"name":"bad-option","args":["--no-such-option"]}
"#;
const HTTP_STARTER: &str = r#"{"name":"home","method":"GET","path":"/"}
{"name":"create","method":"POST","path":"/items","headers":{"Content-Type":"application/json"},"body":"{\"name\":\"example\"}"}
{"name":"reject-bad-json","method":"POST","path":"/items","headers":{"Content-Type":"application/json"},"body":"not json"}
{"name":"not-found","method":"GET","path":"/no-such-route"}
"#;

fn starter_cases(scope: Scope) -> Option<&'static str> {
    match scope {
        Scope::Cli => Some(CLI_STARTER),
        Scope::Http => Some(HTTP_STARTER),
        Scope::Function => None,
    }
}

/// Writes the starter for `scope` to a new file and returns its project-relative path.
/// An existing file is never replaced.
fn write_starter(root: &Path, file: &Path, scope: Scope) -> Result<String, String> {
    let body = starter_cases(scope).ok_or("Starter cases are for whole CLI and HTTP apps.")?;
    let parent = file
        .parent()
        .filter(|p| p.is_dir())
        .ok_or("Choose a folder inside the project.")?;
    let inside = parent
        .canonicalize()
        .ok()
        .zip(root.canonicalize().ok())
        .is_some_and(|(p, r)| p.starts_with(r));
    if !inside {
        return Err(
            "Save the starter inside the project folder so the run copy contains it.".into(),
        );
    }
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                format!(
                    "{} already exists and was left unchanged. Choose a new file name.",
                    file.file_name().unwrap_or_default().to_string_lossy()
                )
            } else {
                format!("Could not save the starter. {e}")
            }
        })?;
    std::io::Write::write_all(&mut out, body.as_bytes())
        .map_err(|e| format!("Could not save the starter. {e}"))?;
    let rel = parent
        .canonicalize()
        .map_err(|e| e.to_string())?
        .strip_prefix(root.canonicalize().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?
        .join(file.file_name().unwrap_or_default());
    Ok(rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/"))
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
            Action::SystemTheme(mode) => form.display.system = mode,
            Action::Display(display) => {
                form.display = display;
                form.display_unsaved =
                    Display::path().is_none_or(|path| display.save(&path).is_err());
            }
            Action::ToggleSidebar => {
                form.sidebar_hidden = !form.sidebar_hidden;
                form.save_layout();
            }
            Action::WindowWidth(w) => form.window_w = w,
            Action::Drag(split) => {
                if split.is_none() && form.drag.is_some() {
                    form.save_layout();
                }
                form.drag = split;
            }
            Action::DragTo(x) => match form.drag {
                Some(Split::Sidebar) => form.sidebar_w = x.clamp(190., 380.),
                Some(Split::Report) => {
                    let window = if form.window_w > 0. {
                        form.window_w
                    } else {
                        1180.
                    };
                    form.report_w = (window - x - 26.).clamp(320., form.report_max());
                }
                None => {}
            },
            Action::ResetSplit(split) => {
                match split {
                    Split::Sidebar => form.sidebar_w = 0.,
                    Split::Report => form.report_w = 0.,
                }
                form.save_layout();
            }
            Action::Retry(dir) => {
                if form.busy {
                    return Task::none();
                }
                match retry_settings(&dir) {
                    Ok(saved) => return form.restore_run(saved),
                    Err(e) => form.note = e,
                }
            }
            Action::MeasureRuns => {
                form.measuring = true;
                let dirs: Vec<PathBuf> = form.runs.iter().map(|r| r.dir.clone()).collect();
                return Task::perform(
                    async move {
                        let (tx, rx) = iced::futures::channel::oneshot::channel();
                        std::thread::spawn(move || {
                            let _ = tx.send(
                                dirs.into_iter()
                                    .map(|d| {
                                        let n = dir_size(&d);
                                        (d, n)
                                    })
                                    .collect::<Vec<_>>(),
                            );
                        });
                        rx.await.unwrap_or_default()
                    },
                    |sizes| Message::Port(Action::Sizes(sizes)),
                );
            }
            Action::Sizes(sizes) => {
                form.measuring = false;
                let total: u64 = sizes.iter().map(|(_, n)| n).sum();
                form.runs_note = format!("{} runs use {} in total.", sizes.len(), bytes(total));
                form.sizes = sizes;
            }
            Action::AskRemove(dir) => form.confirm_remove = dir,
            Action::Remove(dir) => {
                form.confirm_remove = None;
                let root = form.runs_root();
                match remove_run(root.as_deref(), &dir, form.busy || form.rechecking) {
                    Ok(()) => {
                        form.note = "Run folder deleted.".into();
                        if form.run_dir.as_ref() == Some(&dir) {
                            form.run_dir = None;
                        }
                        form.selected = None;
                        form.sizes.retain(|(p, _)| *p != dir);
                        form.runs = root.map(|d| load_runs(&d)).unwrap_or_default();
                    }
                    Err(e) => form.note = e,
                }
            }
            Action::AskRecheck(dir) => form.confirm_recheck = dir,
            Action::Recheck(dir) => {
                form.confirm_recheck = None;
                if form.busy || form.rechecking {
                    return Task::none();
                }
                let Some(tool) = which("rust-anything") else {
                    form.note = "Install Rust Anything with cargo install rust-anything, then restart Rustify.".into();
                    return Task::none();
                };
                STOP.store(false, std::sync::atomic::Ordering::SeqCst);
                form.rechecking = true;
                form.note = "Replaying the existing build…".into();
                return Task::perform(
                    async move {
                        let (tx, rx) = iced::futures::channel::oneshot::channel();
                        std::thread::spawn(move || {
                            let _ = tx.send(whole::recheck(&dir, &tool));
                        });
                        rx.await
                            .unwrap_or_else(|_| Err("The replay stopped unexpectedly.".into()))
                    },
                    |r| Message::Port(Action::Rechecked(r)),
                );
            }
            Action::Rechecked(result) => {
                form.rechecking = false;
                form.note = result.unwrap_or_else(|e| format!("Replay failed. {e}"));
            }
            Action::ShowRun(dir) => {
                form.page = Page::Runs;
                form.note.clear();
                form.selected = Some(dir);
            }
            Action::Page(page) => {
                form.page = page;
                form.flash.clear();
                form.selected = None;
                form.note.clear();
                match page {
                    Page::Runs => {
                        form.runs = form.runs_root().map(|d| load_runs(&d)).unwrap_or_default();
                        form.runs_note = match form.runs.len() {
                            0 => String::new(),
                            1 => "1 run, newest first.".into(),
                            n => format!("{n} runs, newest first."),
                        };
                    }
                    Page::Tools => {
                        form.found = scan();
                        return background(version::probe, Action::Version);
                    }
                    _ => {}
                }
            }
            Action::OpenRun(dir) => {
                form.note = match reveal_plan(Some(&dir)) {
                    Ok((program, args)) => match process(program).args(args).spawn() {
                        Ok(_) => String::new(),
                        Err(e) => format!("Could not open the run folder. {e}"),
                    },
                    Err(e) => e,
                };
            }
            Action::SaveReport(dir) => match export::read(&dir) {
                Ok(text) => {
                    form.note.clear();
                    return Task::perform(
                        async {
                            rfd::AsyncFileDialog::new()
                                .set_title("Save the report")
                                .set_file_name(export::FILE_NAME)
                                .add_filter("Markdown", &["md"])
                                .save_file()
                                .await
                                .map(|file| file.path().to_owned())
                        },
                        move |file| Message::Port(Action::ReportFile(text.clone(), file)),
                    );
                }
                Err(e) => form.note = e,
            },
            Action::ReportFile(_, None) => {}
            Action::ReportFile(text, Some(file)) => {
                form.note = match fs::write(file, text) {
                    Ok(()) => {
                        form.flash = "Report saved".into();
                        String::new()
                    }
                    Err(e) => format!("Could not save the report. {e}"),
                };
            }
            Action::Pipeline(show) => {
                form.hide_pipeline = !show;
                form.save_layout();
            }
            Action::Log(show) => {
                form.hide_log = !show;
                form.save_layout();
            }
            Action::Tick => {
                if let Some(start) = form.started {
                    form.elapsed = start.elapsed();
                }
            }
            Action::CloseRequested => {
                if !form.busy {
                    return iced::exit();
                }
                form.close_prompt = true;
            }
            Action::StayOpen => form.close_prompt = false,
            Action::StopAndClose => {
                form.close_prompt = false;
                form.closing = true;
                if form.busy && !form.stopping {
                    form.stopping = true;
                    std::thread::spawn(stop_all);
                }
            }
            Action::FocusMove(forward) => {
                let order = form.focus_order();
                if order.is_empty() {
                    return Task::none();
                }
                let at = form.kbd.and_then(|f| order.iter().position(|o| *o == f));
                let next = match (at, forward) {
                    (None, true) => 0,
                    (None, false) => order.len() - 1,
                    (Some(i), true) => (i + 1) % order.len(),
                    (Some(i), false) => (i + order.len() - 1) % order.len(),
                };
                form.kbd = Some(order[next]);
                return iced::widget::operation::focus(match order[next] {
                    Focus::Workload => workload_id(),
                    Focus::Cases => cases_id(),
                    // No widget has this id, so any focused text field lets go.
                    _ => iced::widget::Id::new("rustify-no-field"),
                });
            }
            Action::ClearFocus => form.kbd = None,
            Action::Activate => {
                let action = match form.kbd {
                    _ if form.page != Page::Port || form.busy => None,
                    Some(Focus::Folder) => Some(Action::Browse),
                    Some(Focus::Scope(m)) => Some(Action::Scope(m)),
                    Some(Focus::Agent(id)) => Some(Action::Agent(id)),
                    Some(Focus::Trust) => Some(Action::Trust(!form.trusted)),
                    Some(Focus::Run) => Some(Action::Run),
                    Some(Focus::Workload | Focus::Cases) | None => None,
                };
                if let Some(action) = action {
                    return form.update(Message::Port(action));
                }
            }
            Action::Stop => {
                if form.busy && !form.stopping {
                    form.stopping = true;
                    std::thread::spawn(stop_all);
                }
            }
            Action::Finished(report, dir) => {
                form.page = Page::Port;
                form.selected = None;
                form.runs = form.runs_root().map(|d| load_runs(&d)).unwrap_or_default();
                form.stopping = false;
                form.busy = false;
                form.started = None;
                form.code = None;
                form.code_loading = false;
                let passed = report.facts.as_ref().is_some_and(Facts::passed)
                    || report.text.starts_with("Task prepared");
                form.timeline.finish(passed, std::time::Instant::now());
                if let Some(text) = announcement(&report) {
                    announce(&text);
                }
                if report.text.contains(REAPPROVE)
                    && let Some(p) = form.source.as_deref()
                {
                    // A refusal from the worker: show the commit the project has now.
                    form.snapshot = snapshot(p);
                }
                form.failures = dir
                    .as_deref()
                    .filter(|_| report.text.contains("\nFirst mismatch:"))
                    .map(load_failures)
                    .unwrap_or_default();
                form.failure = 0;
                form.result = report.text;
                form.facts = report.facts;
                form.run_dir = dir;
                form.task_preview = None;
                form.note.clear();
                form.show_input = false;
                form.show_uncovered = false;
                form.show_whitespace = false;
                form.show_duplicates = false;
            }
            Action::Progress(step) => {
                if let Some(stage) = busy_stage(&step).filter(|_| form.busy) {
                    form.timeline.enter(stage, std::time::Instant::now());
                }
                form.progress = step;
                form.close_prompt = false;
                if form.closing {
                    // The run has stopped and its processes are cleaned up.
                    return iced::exit();
                }
            }
            Action::Measured(result) => {
                form.assess.measuring = false;
                match result {
                    Ok(m) => form.assess.measured = Some(m),
                    Err(e) => form.assess.error = e,
                }
            }
            Action::Version(result) => {
                form.ra = result.unwrap_or_else(version::Status::Failed);
            }
            Action::Scored(result) => {
                form.assess.scoring = false;
                match result {
                    Ok(v) => form.assess.scored = Some(v),
                    Err(e) => form.assess.error = e,
                }
            }
            Action::Target(t) => form.assess.target = t,
            Action::AssessScope(scope) => {
                if form.assess.scope != scope {
                    form.assess.scope = scope;
                    form.assess.measured = None;
                    form.assess.scored = None;
                }
            }
            Action::KeyDraft(k) => form.assess.key_draft = k,
            Action::SaveKey => {
                let key = form.assess.key_draft.trim().to_string();
                form.assess.error = if !key.starts_with("rak_") {
                    "A Rust Anything Pro key starts with rak_.".into()
                } else {
                    match assess::save_key(&key) {
                        Ok(()) => {
                            form.assess.key = key;
                            form.assess.key_draft.clear();
                            form.flash = "Pro key saved".into();
                            String::new()
                        }
                        Err(e) => format!("Could not save the key. {e}"),
                    }
                };
            }
            Action::ForgetKey => {
                form.assess.error = match assess::save_key("") {
                    Ok(()) => {
                        form.assess.key.clear();
                        form.assess.scored = None;
                        form.flash = "Pro key removed".into();
                        String::new()
                    }
                    Err(e) => format!("Could not remove the key. {e}"),
                };
            }
            Action::Preview => form.assess.preview = !form.assess.preview,
            Action::CaseExamples => {
                let (program, args) = open_command(Path::new(CASE_EXAMPLES));
                if let Err(e) = process(program).args(args).spawn() {
                    form.flash = format!("Could not open the case examples. {e}");
                }
            }
            Action::GetPro => {
                let (program, args) = open_command(Path::new(assess::PRO_PAGE));
                if let Err(e) = process(program).args(args).spawn() {
                    form.assess.error = format!("Could not open {}. {e}", assess::PRO_PAGE);
                }
            }
            Action::CopyAssess => {
                if let (Some(m), Some(v)) = (&form.assess.measured, &form.assess.scored) {
                    form.flash = "Report copied".into();
                    let text = assess::with_names(
                        v["markdown"].as_str().unwrap_or_default(),
                        &assess::names(m),
                    );
                    return iced::clipboard::write(text);
                }
            }
            Action::Score => {
                let a = &mut form.assess;
                if a.scoring || a.key.is_empty() {
                    return Task::none();
                }
                let (Some(m), Some(target)) = (&a.measured, a.target()) else {
                    a.error = "Measure first, and set a target between 1.0 and 100.".into();
                    return Task::none();
                };
                let request = assess::request(m, target);
                let key = a.key.clone();
                a.scoring = true;
                a.scored = None;
                a.error.clear();
                return background(move || assess::score(&key, &request), Action::Scored);
            }
            Action::Measure if !form.busy && !form.assess.measuring => {
                let a = &mut form.assess;
                a.error.clear();
                let Some(root) = form.source.clone() else {
                    a.error = "Choose a project folder first.".into();
                    return Task::none();
                };
                if !form.trusted {
                    a.error = "Measuring runs the workload with your permissions. Tick “I trust this project's code” first.".into();
                    return Task::none();
                }
                if a.target().is_none() {
                    a.error = "Set a target between 1.0 and 100, for example 1.5.".into();
                    return Task::none();
                }
                let words = match shlex::split(form.workload.trim()) {
                    Some(w) if !w.is_empty() => w,
                    _ => {
                        a.error = "Enter the command that runs a realistic workload.".into();
                        return Task::none();
                    }
                };
                let Some(tool) = which("rust-anything") else {
                    a.error = "Rust Anything was not found. Install it from the Tools page.".into();
                    return Task::none();
                };
                a.measuring = true;
                a.measured = None;
                a.scored = None;
                a.preview = false;
                let scope = match a.scope {
                    "cli" | "http" => a.scope,
                    _ => "function",
                };
                return background(
                    move || measure(&tool, &root, &words, scope),
                    Action::Measured,
                );
            }
            Action::Snapshot(result) => {
                if let Ok((path, s)) = result
                    && form.source.as_deref() == Some(path.as_path())
                {
                    let approved_other = form.trusted
                        && form
                            .approved
                            .as_deref()
                            .is_some_and(|a| match snapshot_commit(&s) {
                                Some(shown) => !a.starts_with(shown),
                                None => !a.is_empty(),
                            });
                    form.snapshot = s;
                    form.snapshot_pending = false;
                    if approved_other {
                        form.reset();
                        form.result =
                            format!("The project changed while you were approving it. {REAPPROVE}");
                    }
                }
            }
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
            Action::Timeout(value) => {
                form.timeout = value;
                form.reset();
            }
            Action::Subdir(value) => {
                form.subdir = value;
                form.reset();
            }
            Action::Function(value) => {
                if form.scope == Scope::Function {
                    form.function = value;
                } else {
                    form.inputs = value;
                    form.cases_note.clear();
                }
                form.reset();
            }
            Action::PickRunsHome => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Choose where Rustify stores new runs")
                            .pick_folder()
                            .await
                            .map(|p| p.path().to_owned())
                    },
                    |dir| Message::Port(Action::RunsHome(dir)),
                );
            }
            Action::RunsHome(None) => {}
            Action::RunsHome(Some(dir)) => match usable_runs_home(&dir) {
                Ok(dir) => {
                    form.runs_home = Some(dir);
                    form.runs_note = save_runs_home(form.runs_home.as_deref());
                    form.runs = form.runs_root().map(|d| load_runs(&d)).unwrap_or_default();
                }
                Err(e) => form.runs_note = e,
            },
            Action::DefaultRunsHome => {
                form.runs_home = None;
                form.runs_note = save_runs_home(None);
                form.runs = form.runs_root().map(|d| load_runs(&d)).unwrap_or_default();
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
            Action::BrowseCases => {
                if let Some(root) = form.source.clone() {
                    return Task::perform(
                        async move {
                            rfd::AsyncFileDialog::new()
                                .set_title("Choose a committed cases file")
                                .add_filter("JSON Lines", &["jsonl", "ndjson", "json"])
                                .set_directory(&root)
                                .pick_file()
                                .await
                                .map(|f| f.path().to_owned())
                        },
                        |file| Message::Port(Action::CasesFile(file)),
                    );
                }
            }
            Action::CasesFile(None) => {}
            Action::CasesFile(Some(file)) => {
                if let Some(root) = form.source.clone() {
                    match case_path(&root, &file) {
                        Ok(rel) => {
                            form.inputs = rel;
                            form.cases_note.clear();
                            form.reset();
                        }
                        Err(e) => form.cases_note = e,
                    }
                }
            }
            Action::SaveStarter => {
                if let Some(root) = form.source.clone() {
                    return Task::perform(
                        async move {
                            rfd::AsyncFileDialog::new()
                                .set_title("Save a starter cases file")
                                .set_directory(&root)
                                .set_file_name("cases.jsonl")
                                .save_file()
                                .await
                                .map(|f| f.path().to_owned())
                        },
                        |file| Message::Port(Action::StarterPath(file)),
                    );
                }
            }
            Action::StarterPath(None) => {}
            Action::StarterPath(Some(file)) => {
                if let Some(root) = form.source.clone() {
                    form.starter_note = match write_starter(&root, &file, form.scope) {
                        Ok(rel) => {
                            let note = format!(
                                "Saved {rel}. Edit the cases, then commit the file: runs copy committed files only."
                            );
                            form.inputs = rel;
                            form.reset();
                            note
                        }
                        Err(e) => e,
                    };
                }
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
                    snapshot_pending: true,
                    source: Some(path.clone()),
                    display: form.display,
                    display_unsaved: form.display_unsaved,
                    remember_tool: form.remember_tool,
                    tool_file: form.tool_file.take(),
                    tool_unsaved: form.tool_unsaved,
                    agent: if form.remember_tool && !form.custom {
                        form.agent.clone()
                    } else {
                        String::new()
                    },
                    deepseek: form.remember_tool && form.deepseek,
                    hide_pipeline: form.hide_pipeline,
                    hide_log: form.hide_log,
                    single_attempt: form.single_attempt,
                    calm: form.calm,
                    timeout: std::mem::take(&mut form.timeout),
                    found: std::mem::take(&mut form.found),
                    ra: std::mem::take(&mut form.ra),
                    runs_home: form.runs_home.take(),
                    rechecking: form.rechecking,
                    runs: std::mem::take(&mut form.runs),
                    ..Default::default()
                };
                return refresh_snapshot(path);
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
                form.tool_note.clear();
                form.save_tool();
                form.reset();
            }
            Action::RememberTool(value) => {
                form.remember_tool = value;
                form.tool_note.clear();
                form.save_tool();
            }
            Action::TestAdapter => {
                if form.adapter_testing || form.busy {
                    return Task::none();
                }
                form.adapter_testing = true;
                form.adapter_test = "Testing the adapter…".into();
                let name = form.agent.clone();
                return Task::perform(
                    async move {
                        let (tx, rx) = iced::futures::channel::oneshot::channel();
                        std::thread::spawn(move || {
                            let _ = tx.send(
                                adapter_dry_run(&name, std::time::Duration::from_secs(60))
                                    .unwrap_or_else(|e| format!("Adapter test failed: {e}")),
                            );
                        });
                        rx.await.unwrap_or_default()
                    },
                    |r| Message::Port(Action::AdapterTested(r)),
                );
            }
            Action::AdapterTested(text) => {
                form.adapter_testing = false;
                form.adapter_test = text;
            }
            Action::Adapter(value) => {
                form.adapter_test.clear();
                form.agent = value;
                form.reset();
            }
            Action::SingleAttempt(value) => {
                form.single_attempt = value;
                form.reset();
            }
            Action::Trust(value) => {
                form.trusted = value;
                form.approved = None;
                if let Some(p) = form.source.clone().filter(|_| value) {
                    // HEAD is read now; the commit line that arrives with the snapshot must
                    // name the same commit, or the approval is withdrawn (see Snapshot).
                    form.approved = Some(head_commit(&p).unwrap_or_default());
                    form.snapshot_pending = true;
                    return refresh_snapshot(p);
                }
            }
            Action::Reveal => {
                form.note = match reveal_plan(form.run_dir.as_deref()) {
                    Ok((program, args)) => match process(program).args(args).spawn() {
                        Ok(_) => String::new(),
                        Err(e) => format!("Could not open the run folder. {e}"),
                    },
                    Err(e) => e,
                };
            }
            Action::TaskPreview => {
                form.task_preview = match (form.task_preview.take(), form.run_dir.as_deref()) {
                    (None, Some(dir)) => Some(preview::load(dir)),
                    _ => None,
                };
            }
            Action::Input => form.show_input = !form.show_input,
            Action::Uncovered => form.show_uncovered = !form.show_uncovered,
            Action::CopyCases => {
                if let Some(found) = form.facts.as_ref().and_then(|f| f.uncovered.as_ref()) {
                    form.flash = "Case lines copied. Fill in missing values first.".into();
                    return iced::clipboard::write(found.case_lines());
                }
            }
            Action::Whitespace => form.show_whitespace = !form.show_whitespace,
            Action::Duplicates => form.show_duplicates = !form.show_duplicates,
            Action::Failure(i) => {
                if i < form.failures.len() {
                    form.failure = i;
                    form.show_input = false;
                }
            }
            Action::CompareCode => {
                if form.code.take().is_some() || form.code_loading {
                    return Task::none();
                }
                let Some(run) = form.run_dir.clone() else {
                    return Task::none();
                };
                form.code_loading = true;
                let (workload, scope) = (form.workload.clone(), form.scope);
                let subdir = form.subdir.clone();
                return Task::perform(
                    async move {
                        let (tx, rx) = iced::futures::channel::oneshot::channel();
                        std::thread::spawn(move || {
                            let _ = tx.send(code_views(&run, &workload, scope, &subdir));
                        });
                        rx.await.unwrap_or_else(|_| {
                            let gone = CodeView::missing("", "The files could not be read.");
                            (gone.clone(), gone)
                        })
                    },
                    |views| Message::Port(Action::Code(Box::new(views))),
                );
            }
            Action::Code(views) => {
                form.code_loading = false;
                form.code = Some(*views);
            }
            Action::Copy => {
                form.flash = "Report copied".into();
                return iced::clipboard::write(form.copy_text());
            }
            Action::CopyText(text) => {
                form.flash = "Install command copied".into();
                return iced::clipboard::write(text);
            }
            Action::CopySummary => {
                form.flash = "Summary copied".into();
                return iced::clipboard::write(shareable(&form.result, form.facts.as_ref()));
            }
            Action::Run
                if form.trusted
                    && !form.rechecking
                    && form.source.is_some()
                    && !form.snapshot_pending
                    && !form.workload.trim().is_empty() =>
            {
                if let Some(why) = form.revision_changed() {
                    form.reset();
                    form.page = Page::Port;
                    form.result = why;
                    if let Some(p) = form.source.as_deref() {
                        form.snapshot = snapshot(p);
                    }
                    return Task::none();
                }
                STOP.store(false, std::sync::atomic::Ordering::SeqCst);
                let mut request = form.clone();
                form.progress = "Copying the latest commit…".into();
                form.timeline = Timeline::default();
                form.timeline.enter(0, std::time::Instant::now());
                form.page = Page::Port;
                form.busy = true;
                form.started = Some(std::time::Instant::now());
                form.elapsed = Default::default();
                form.reset();
                let dest = match form
                    .runs_root()
                    .ok_or_else(|| "No local data folder available.".to_string())
                    .and_then(|d| {
                        if form.runs_home.is_some() {
                            usable_runs_home(&d)
                        } else {
                            Ok(d)
                        }
                    }) {
                    Ok(dest) => dest,
                    Err(e) => {
                        form.page = Page::Port;
                        form.busy = false;
                        form.started = None;
                        form.result = e;
                        return Task::none();
                    }
                };
                let (tx, rx) = iced::futures::channel::mpsc::unbounded();
                request.updates = Some(tx);
                let (finish, done) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    request.ra = version::probe().unwrap_or_else(version::Status::Failed);
                    let mut kept = None;
                    let report = request
                        .start(&dest, &mut kept)
                        .unwrap_or_else(|e| format!("Stopped. {e}").into());
                    let report = if stop_requested() {
                        Report::from(match &kept {
                            Some(kept) => format!(
                                "{STOPPED}\nYou stopped this run. Partial files and run.log are in {}",
                                kept.dir.display()
                            ),
                            None => format!(
                                "{STOPPED}\nYou stopped this run before it copied the project."
                            ),
                        })
                    } else {
                        report
                    };
                    if let Some(kept) = &kept {
                        let _ = save_run(kept, &request, &report);
                    }
                    let _ = finish.send((report, kept.map(|k| k.dir)));
                });
                use iced::futures::StreamExt;
                let final_report = iced::futures::stream::once(async move {
                    let (report, dir) = done.await.unwrap_or_else(|_| {
                        ("Runner stopped unexpectedly.".to_string().into(), None)
                    });
                    Action::Finished(report, dir)
                });
                return Task::run(rx.map(Action::Progress).chain(final_report), Message::Port);
            }
            Action::Run | Action::Measure => {}
        }
        Task::none()
    }
}

fn ticker() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::StreamExt;
    let (mut tx, rx) = iced::futures::channel::mpsc::channel(1);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(250));
            if let Err(e) = tx.try_send(())
                && e.is_disconnected()
            {
                break;
            }
        }
    });
    rx.map(|()| Message::Port(Action::Tick))
}

fn refresh_snapshot(path: PathBuf) -> Task<Message> {
    background(
        move || {
            let s = snapshot(&path);
            Ok((path, s))
        },
        Action::Snapshot,
    )
}

fn background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
    done: fn(Result<T, String>) -> Action,
) -> Task<Message> {
    let (tx, rx) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    Task::perform(rx, move |r| {
        Message::Port(done(r.unwrap_or_else(|_| {
            Err("The background task stopped unexpectedly.".into())
        })))
    })
}

fn measure(
    tool: &Path,
    root: &Path,
    words: &[String],
    scope: &'static str,
) -> Result<assess::Measured, String> {
    let out = process(tool)
        .current_dir(root)
        .arg("profile")
        .arg("--json")
        .arg(root)
        .arg("--")
        .args(words)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Could not start rust-anything. {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let line = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("no output");
        return Err(format!(
            "rust-anything profile failed: {}",
            line.trim().trim_start_matches("error: ")
        ));
    }
    let report: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("rust-anything profile printed something other than JSON. {e}"))?;
    let mut m = assess::from_profile(&report, root, words)?;
    if scope != "function" {
        m.whole = Some(assess::measure_whole(scope, root, &m.language, words));
    }
    Ok(m)
}

// The short commit named by a snapshot line ("Testing commit abc1234. ..."), if any.
fn snapshot_commit(snapshot: &str) -> Option<&str> {
    snapshot
        .strip_prefix("Testing commit ")?
        .split(['.', ' '])
        .next()
        .filter(|c| !c.is_empty())
}

const REAPPROVE: &str = "Confirm that you trust it again.";

// Slack for run.log, reports and generated files next to the copy.
const COPY_MARGIN: u64 = 16 << 20;

// Disk space is handed out in blocks, so a one-byte file still takes a whole one.
const BLOCK: u64 = 4096;

// Conservative size of one copy: the committed files are written out once for the checkout
// and may take as much again in the object store (packs compress, so this is an upper
// bound), each rounded up to whole blocks. None when Git cannot say, which is not the same
// as an empty project (Some(0)).
fn copy_estimate(source: &Path) -> Option<u64> {
    let out = process("git")
        .current_dir(source)
        .args(["ls-tree", "-r", "-l", "-z", "HEAD"])
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let mut total = 0u64;
    for entry in String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|e| !e.is_empty())
    {
        let (info, _) = entry.split_once('\t')?;
        // "<mode> <type> <sha> <size>", and "-" for a submodule, which is not copied.
        let size = info.split_whitespace().nth(3)?;
        if size != "-" {
            let blocks = size.parse::<u64>().ok()?.div_ceil(BLOCK).max(1);
            total = total.checked_add(blocks.checked_mul(BLOCK)?)?;
        }
    }
    total.checked_mul(2)
}

// Free space on the volume that will hold the run folder: ask the nearest folder that exists.
fn free_space_at(dest: &Path) -> Option<u64> {
    available_space(dest.ancestors().find(|p| p.is_dir())?)
}

#[cfg(unix)]
fn available_space(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs is plain data, so all zero bytes is a valid value to overwrite.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is NUL-terminated and `st` is valid for writes for the call.
    if unsafe { libc::statvfs(path.as_ptr(), &mut st) } != 0 {
        return None;
    }
    // The field types differ between Linux and macOS.
    #[allow(clippy::unnecessary_cast)]
    (st.f_bavail as u64).checked_mul(st.f_frsize as u64)
}

#[cfg(windows)]
fn available_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            dir: *const u16,
            free_to_caller: *mut u64,
            total: *mut u64,
            total_free: *mut u64,
        ) -> i32;
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    // SAFETY: `wide` is NUL-terminated, `free` is valid for writes and the other two
    // outputs may be null.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

#[cfg(not(any(unix, windows)))]
fn available_space(_: &Path) -> Option<u64> {
    None
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

// Unknown is not zero: with no estimate or no free-space reading, the copy goes ahead.
fn check_space(needed: Option<u64>, free: Option<u64>) -> Result<(), String> {
    match (needed, free) {
        (Some(needed), Some(free)) if needed > free => Err(format!(
            "Not enough free space for the copy. It needs about {} and the disk has {} free. Free up space on that disk, or commit the removal of large files the project does not need, then run again.",
            human_size(needed),
            human_size(free)
        )),
        _ => Ok(()),
    }
}

// Submodule folders: a clone leaves them empty, and the project may need their files.
// Read from the index only. Nothing is fetched.
fn missing_submodules(repo: &Path) -> Vec<String> {
    let Some(out) = process("git")
        .current_dir(repo)
        .args(["ls-files", "--stage", "-z"])
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter_map(|entry| {
            let (info, path) = entry.split_once('\t')?;
            info.starts_with("160000 ").then_some(path)
        })
        .filter(|path| {
            fs::read_dir(repo.join(path)).map_or(true, |mut entries| entries.next().is_none())
        })
        .map(str::to_owned)
        .collect()
}

fn submodule_note(repo: &Path) -> String {
    let paths = missing_submodules(repo);
    if paths.is_empty() {
        return String::new();
    }
    let shown: Vec<_> = paths.iter().take(5).map(String::as_str).collect();
    let more = paths.len().saturating_sub(shown.len());
    format!(
        "Warning: {} Git submodule{} empty in the copy: {}{}. The command may need their files. Rustify does not fetch them. To include them, run git submodule update --init in {} yourself, or commit the files into the project.",
        paths.len(),
        if paths.len() == 1 { " is" } else { "s are" },
        shown.join(", "),
        if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        },
        repo.display()
    )
}

fn with_note(text: String, note: &str) -> String {
    if note.is_empty() {
        text
    } else {
        format!("{text}\n{note}")
    }
}

fn noted(report: Report, note: &str) -> Report {
    Report {
        text: with_note(report.text, note),
        ..report
    }
}

// A linked worktree keeps a `.git` file instead of a folder. Cloning it copies the
// commit that worktree has checked out, not the commit of the repository it belongs to.
fn clone_project(source: &Path, repo: &Path) -> Result<(), String> {
    let output = process("git")
        .args(["clone", "--no-local", "--depth=1", "--no-tags", "--"])
        .arg(source)
        .arg(repo)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Git clone failed. {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

// A `.git` file also belongs to submodules and to repositories with a separate Git folder.
// Only a linked worktree points into `<repo>/.git/worktrees/<name>`.
fn is_linked_worktree(dir: &Path) -> bool {
    fs::read_to_string(dir.join(".git"))
        .ok()
        .and_then(|text| {
            text.lines().find_map(|l| {
                l.strip_prefix("gitdir:")
                    .map(|p| p.trim().replace('\\', "/"))
            })
        })
        .is_some_and(|gitdir| {
            // Exactly `<repo>/.git/worktrees/<name>`: a submodule inside a worktree
            // continues with `/modules/...` after the name.
            let parts: Vec<_> = gitdir.trim_end_matches('/').split('/').collect();
            parts
                .rchunks(3)
                .next()
                .is_some_and(|w| w.len() == 3 && w[0] == ".git" && w[1] == "worktrees")
        })
}

fn head_commit(dir: &Path) -> Option<String> {
    process("git")
        .current_dir(dir)
        .args(["rev-parse", "--verify", "-q", "HEAD"])
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| s.len() >= 7 && s.chars().all(|c| c.is_ascii_hexdigit()))
}

fn head_exists(dir: &Path) -> bool {
    process("git")
        .current_dir(dir)
        .args(["rev-parse", "--verify", "-q", "HEAD"])
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|o| o.status.success())
}

fn snapshot(dir: &Path) -> String {
    let git = |args: &[&str]| {
        process("git")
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

// Windows canonicalize returns \\?\ paths, which git clone reads as a host name.
// None when the path without the prefix would name another file: Windows trims a
// trailing dot or space from each name and reads CON, NUL, COM1 and so on as devices.
fn plain_path(path: PathBuf) -> Option<PathBuf> {
    let Some(s) = path.to_str() else {
        return Some(path);
    };
    let (head, rest) = if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        (r"\\", rest)
    } else if let Some(rest) = s
        .strip_prefix(r"\\?\")
        .filter(|r| r.as_bytes().get(1) == Some(&b':') && r.as_bytes()[0].is_ascii_alphabetic())
    {
        ("", rest)
    } else {
        return Some(path);
    };
    let device = |name: &str| {
        let stem = name
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end_matches(' ')
            .to_ascii_uppercase();
        let (port, digit) = if stem.is_char_boundary(3) {
            stem.split_at(3)
        } else {
            ("", "")
        };
        matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (matches!(port, "COM" | "LPT")
                && matches!(
                    digit,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                ))
    };
    if rest
        .split('\\')
        .any(|c| c.ends_with(['.', ' ']) || device(c))
    {
        return None;
    }
    Some(PathBuf::from(format!("{head}{rest}")))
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
    /// A CLI with no cases file is recorded with a single default invocation.
    fn coverage_warning(&self) -> Option<&'static str> {
        (self.scope == Scope::Cli && self.inputs.trim().is_empty()).then_some(
            "No cases file: Rustify records one run of the command as entered, which can miss most of the CLI's branches. Add committed JSONL cases with the arguments and stdin you rely on.",
        )
    }

    /// Fills the form from a saved run. The approval stays off, so the next run needs a
    /// fresh confirmation and gets its own folder.
    fn restore_run(&mut self, saved: RetrySettings) -> Task<Message> {
        let path = saved.project.clone();
        let _ = self.update(Message::Port(Action::Folder(Some(path.clone()))));
        self.scope = saved.scope;
        self.workload = saved.workload;
        self.function = saved.function;
        self.inputs = saved.inputs;
        self.json_by_value = saved.json_by_value;
        self.single_attempt = saved.single_attempt;
        self.timeout = saved.timeout;
        self.subdir = saved.subdir;
        self.agent.clear();
        self.deepseek = false;
        self.custom = false;
        let missing = !self.select_saved_tool(&saved.tool);
        self.trusted = false;
        self.page = Page::Port;
        let now = head_commit(&path);
        self.note = match (&saved.commit, &now) {
            (Some(was), Some(now)) if was != now => format!(
                "Settings restored. The project has moved from commit {} to {} since that run.",
                &was[..7],
                &now[..7]
            ),
            _ => "Settings restored. Review them and confirm to start a new run.".into(),
        };
        if missing {
            self.note
                .push_str(" Its coding tool is not saved or no longer installed. Choose one.");
        }
        refresh_snapshot(path)
    }

    /// Selects a saved built-in tool. Returns false when it is no longer installed.
    fn select_saved_tool(&mut self, tool: &str) -> bool {
        match tool {
            "deepseek" => self.deepseek = true,
            "claude" | "codex" | "opencode" if self.has(tool) => {
                self.agent = tool.into();
            }
            "claude" | "codex" | "opencode" | "custom" => return false,
            _ => {}
        }
        true
    }

    fn reset(&mut self) {
        self.trusted = false;
        self.approved = None;
        self.result.clear();
        self.facts = None;
        self.run_dir = None;
        self.task_preview = None;
        self.note.clear();
    }

    // The commit shown when the trust box was ticked is the one that was approved. HEAD
    // can move before the copy is made (a checkout, a commit), so say so and ask again.
    fn revision_changed(&self) -> Option<String> {
        let now = head_commit(self.source.as_deref()?);
        self.moved_from_approval(now.as_deref())
    }

    // None means the commit is the approved one (or no approval was recorded, which only
    // happens outside the form). A missing commit on either side never counts as a match.
    fn moved_from_approval(&self, now: Option<&str>) -> Option<String> {
        let approved = self.approved.as_deref()?;
        let short = |s: &str| s.chars().take(7).collect::<String>();
        Some(match (approved, now) {
            ("", _) => format!(
                "The project had no commit when you approved it, so nothing was copied. Commit your source first. {REAPPROVE}"
            ),
            (_, None) => format!(
                "Could not read the project's current commit, so nothing was copied. {REAPPROVE}"
            ),
            (a, Some(n)) if a == n => return None,
            (a, Some(n)) => format!(
                "The project moved from commit {} to {} after you approved it, so nothing was copied. Check the new commit under the project. {REAPPROVE}",
                short(a),
                short(n)
            ),
        })
    }

    fn controls(&self) -> Element<'_, Message> {
        let c = self.display.colors();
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
            .style(ring(key(false, false), self.focused(Focus::Folder)))
            .on_press_maybe((!self.busy).then_some(msg(Action::Browse))),
            self.display
                .text(path)
                .size(self.display.px(14))
                .color(c.muted)
                .width(FILL)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        ]
        .align_y(Alignment::Center)
        .spacing(14);
        let folder = column![
            folder,
            self.display.small(if self.snapshot_pending {
                "Checking git status…"
            } else {
                &self.snapshot
            })
        ]
        .spacing(6);
        let app = self.scope != Scope::Function;
        let mut modes = row![].spacing(4);
        for (mode, title) in [
            (Scope::Function, "Function"),
            (Scope::Cli, "Whole CLI app"),
            (Scope::Http, "HTTP server"),
        ] {
            modes = modes.push(
                button(self.display.text(title))
                    .padding([8, 12])
                    .style(ring(
                        key(mode == self.scope, false),
                        self.focused(Focus::Scope(mode)),
                    ))
                    .on_press_maybe((!self.busy).then_some(msg(Action::Scope(mode)))),
            );
        }
        let inputs = row![
            text_input("python3 main.py", &self.workload)
                .id(workload_id())
                .width(Length::FillPortion(3))
                .font(Font::with_name("IBM Plex Mono"))
                .size(self.display.px(14))
                .padding(13)
                .style(field)
                .on_input_maybe((!self.busy).then_some(|s| Message::Port(Action::Workload(s)))),
            text_input(
                if app {
                    "Cases.jsonl (optional)"
                } else {
                    "Function (optional)"
                },
                if app { &self.inputs } else { &self.function }
            )
            .id(cases_id())
            .padding(13)
            .style(field)
            .size(self.display.px(14))
            .font(self.display.family.font())
            .width(Length::FillPortion(2))
            .on_input_maybe((!self.busy).then_some(|s| Message::Port(Action::Function(s))))
        ]
        .spacing(10);
        let inputs = if app {
            inputs.push(
                button(self.display.text("Browse…"))
                    .padding(13)
                    .style(key(false, false))
                    .on_press_maybe(
                        (!self.busy && self.source.is_some()).then_some(msg(Action::BrowseCases)),
                    ),
            )
        } else {
            inputs
        };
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
                        .width(20)
                        .height(20),
                );
            }
            face = face.push(
                column![
                    self.display.text(name).size(self.display.px(14)),
                    self.display
                        .text(tool_kind(id))
                        .size(self.display.px(11))
                        .color(if active { c.accent } else { c.muted })
                ]
                .width(FILL),
            );
            if matches!(id, "claude" | "codex" | "opencode") {
                face = face.push(dot(self.has(id)));
            }
            let choice = button(face)
                .width(FILL)
                .style(ring(key(active, false), self.focused(Focus::Agent(id))))
                .padding([7, 10])
                .on_press_maybe((!self.busy).then_some(msg(Action::Agent(id))));
            if matches!(id, "opencode" | "deepseek" | "custom") {
                second = second.push(choice);
            } else {
                agents = agents.push(choice);
            }
        }
        let mut tools = column![agents, second].spacing(8);
        if self.custom {
            tools = tools.push(
                text_input("Adapter executable on PATH", &self.agent)
                    .font(self.display.family.font())
                    .size(self.display.px(16))
                    .padding(11)
                    .style(field)
                    .on_input_maybe((!self.busy).then_some(|s| Message::Port(Action::Adapter(s)))),
            );
            tools = tools.push(
                row![
                    button(self.display.text("Test adapter").size(self.display.px(14)))
                        .padding([7, 12])
                        .style(key(false, false))
                        .on_press_maybe(
                            (!self.busy && !self.adapter_testing && !self.agent.is_empty())
                                .then_some(Message::Port(Action::TestAdapter)),
                        ),
                    self.display
                        .small("Sends a synthetic task in an empty temporary folder. No project files or recorded inputs.")
                        .width(FILL),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
            if !self.adapter_test.is_empty() {
                tools = tools.push(
                    self.display
                        .text(&self.adapter_test)
                        .size(self.display.px(14))
                        .color(if self.adapter_test.starts_with("Adapter test passed") {
                            c.success
                        } else {
                            c.text
                        })
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                );
            }
        }
        if !self.deepseek {
            for line in resolve::preview(&self.agent, &tool_path()) {
                let warn = !line.starts_with("Launches");
                tools = tools.push(
                    self.display
                        .text(line)
                        .size(self.display.px(14))
                        .font(Font::with_name("IBM Plex Mono"))
                        .color(if warn { c.accent } else { c.text }),
                );
            }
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
        if !self.tool_note.is_empty() {
            tools = tools.push(self.display.small(&self.tool_note).color(c.accent));
        }
        if self.tool_unsaved {
            tools = tools.push(self.display.small(UNSAVED_TOOL).color(c.accent));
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
        let d = self.display;
        column![
            card(d, 1, "Project", folder),
            card(
                d,
                2,
                "What to port",
                column![
                modes,
                column([
                Some(Element::from(inputs)),
                self.coverage_warning().map(|w| {
                    Element::from(
                        column![
                            self.display.text(w).size(self.display.px(14)).color(c.accent),
                            button(self.display.text("See case file examples"))
                                .padding([6, 12])
                                .style(key(false, false))
                                .on_press(msg(Action::CaseExamples)),
                        ]
                        .spacing(6),
                    )
                }),
                (app && !self.cases_note.is_empty()).then(|| {
                    Element::from(
                        self.display
                            .text(&self.cases_note)
                            .size(self.display.px(14))
                            .color(c.accent),
                    )
                }),
                app.then(|| {
                    Element::from(
                        row![
                            button(self.display.text(if self.scope == Scope::Http {
                                "Save starter HTTP cases…"
                            } else {
                                "Save starter CLI cases…"
                            }))
                            .padding([6, 12])
                            .style(key(false, false))
                            .on_press_maybe(
                                (!self.busy && self.source.is_some())
                                    .then_some(msg(Action::SaveStarter)),
                            ),
                            self.display.small(&self.starter_note),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                }),
                app.then(|| {
                    Element::from(
                        row![
                            text_input("Run in folder (optional), e.g. packages/api", &self.subdir)
                                .padding(11)
                                .size(self.display.px(14))
                                .font(Font::with_name("IBM Plex Mono"))
                                .style(field)
                                .width(Length::FillPortion(3))
                                .on_input_maybe(
                                    (!self.busy).then_some(|s| Message::Port(Action::Subdir(s))),
                                ),
                            text_input("Timeout s (30)", &self.timeout)
                                .padding(11)
                                .size(self.display.px(14))
                                .font(self.display.family.font())
                                .style(field)
                                .width(Length::FillPortion(1))
                                .on_input_maybe(
                                    (!self.busy).then_some(|s| Message::Port(Action::Timeout(s))),
                                ),
                        ]
                        .spacing(10),
                    )
                }),
                ].into_iter().flatten()).spacing(11),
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
                                .color(c.muted)
                        ),
                        Some(Err(e)) =>
                            Some(self.display.text(e).size(self.display.px(14)).color(c.accent)),
                        None => None,
                    }
                    .map(Element::from)
                ),
            preview(&self.workload)
                .into_iter()
                .fold(column![].spacing(4), |c, l| {
                    let warn = l.starts_with("Warning");
                    c.push(
                        self.display
                            .text(l)
                            .size(self.display.px(14))
                            .font(Font::with_name("IBM Plex Mono"))
                            .color(if warn { self.display.colors().accent } else { self.display.colors().text }),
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
            ]
                .spacing(11)
            ),
            card(d, 3, "Coding tool", tools),
        ]
        .padding(iced::Padding {
            right: 16.,
            bottom: 20.,
            ..iced::Padding::ZERO
        })
        .spacing(12)
        .into()
    }
    fn action_bar(&self) -> Element<'_, Message> {
        let c = self.display.colors();
        let msg = Message::Port;
        let prepare = self.agent.is_empty() && !self.custom;
        let app = self.scope != Scope::Function;
        let valid = self.trusted
            && self.source.is_some()
            && !self.workload.trim().is_empty()
            && !self.busy
            && !self.rechecking
            && !self.snapshot_pending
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
                        "Port and check"
                    }
                })
                .size(self.display.px(16))
                .font(self.display.bold())
                .center(),
        )
        .padding([12, 22])
        .style(ring(key(false, true), self.focused(Focus::Run)))
        .on_press_maybe(valid.then_some(msg(Action::Run)));
        let missing = if self.busy {
            ""
        } else if self.source.is_none() {
            "Choose a project folder to continue."
        } else if self.workload.trim().is_empty() {
            "Enter the command that runs your workload."
        } else if self.custom && self.agent.is_empty() {
            "Enter the adapter name."
        } else if !self.trusted {
            "Confirm that you trust this project to run."
        } else {
            ""
        };
        let d = self.display;
        let action: Element<'_, Message> = if self.busy {
            button(d.text("Stop run").size(d.px(16)).font(d.bold()))
                .padding([12, 22])
                .style(key(false, false))
                .on_press_maybe((!self.stopping).then_some(msg(Action::Stop)))
                .into()
        } else {
            column![
                run,
                d.text(if cfg!(target_os = "macos") {
                    "⌘ Enter"
                } else {
                    "Ctrl+Enter"
                })
                .size(d.px(12))
                .color(c.muted)
            ]
            .spacing(4)
            .align_x(Alignment::Center)
            .into()
        };
        let left: Element<'_, Message> = if self.busy {
            d.text(if self.stopping {
                "Stopping. Waiting for the current step to exit…"
            } else {
                "Stopping ends the current step. Files so far stay in the run folder."
            })
            .size(d.px(14))
            .color(c.muted)
            .into()
        } else {
            column![
                container(
                    checkbox(self.trusted)
                        .font(d.family.font())
                        .label("I trust this project and approve the command and tool.")
                        .text_size(d.px(14))
                        .on_toggle(|v| Message::Port(Action::Trust(v)))
                )
                .padding(3)
                .style({
                    let on = self.focused(Focus::Trust);
                    move |_: &Theme| container::Style {
                        border: Border {
                            color: if on { c.accent } else { Color::TRANSPARENT },
                            width: 2.,
                            radius: 6.into(),
                        },
                        ..Default::default()
                    }
                }),
                column(
                    (!missing.is_empty())
                        .then(|| Element::from(d.text(missing).size(d.px(14)).color(c.accent)))
                ),
            ]
            .spacing(6)
            .into()
        };
        // With large text the approval and the run button stack, so neither is squeezed.
        let content: Element<'_, Message> = if d.size >= 20 {
            column![left, action].spacing(12).into()
        } else {
            row![container(left).width(FILL), action]
                .spacing(16)
                .align_y(Alignment::Center)
                .into()
        };
        container(content)
            .padding([14, 18])
            .align_y(Alignment::Center)
            .width(FILL)
            .style(surface)
            .into()
    }
    // Preparing a task (no coding tool selected) never compiles.
    fn compiles(&self) -> bool {
        !self.agent.is_empty() || self.custom
    }
    fn start(&self, dest: &Path, kept: &mut Option<Kept>) -> Result<Report, String> {
        let tool = which("rust-anything").ok_or(
            "Install Rust Anything with cargo install rust-anything, then restart Rustify.",
        )?;
        if self.custom && !adapter_name_ok(&self.agent) {
            return Err(
                "Enter one adapter name on PATH without arguments, or select a built-in agent."
                    .into(),
            );
        }
        if !self.agent.is_empty() && which(&self.agent).is_none() {
            return Err(format!("Install {} and sign in first.", self.agent));
        }
        if self.compiles() {
            fs::create_dir_all(dest).map_err(|e| e.to_string())?;
            toolchain::check(&tool_path(), dest)?;
        }
        self.launch_kept(dest, &tool, kept)
    }

    #[cfg(test)]
    fn launch(&self, dest: &Path, tool: &Path) -> Result<String, String> {
        self.launch_kept(dest, tool, &mut None).map(|r| r.text)
    }

    fn launch_kept(
        &self,
        dest: &Path,
        tool: &Path,
        kept: &mut Option<Kept>,
    ) -> Result<Report, String> {
        if !self.trusted {
            return Err("Confirm the workload first.".into());
        }
        let source = self
            .source
            .as_ref()
            .ok_or("Choose a project.")?
            .canonicalize()
            .map_err(|e| e.to_string())
            .map(plain_path)?
            .ok_or("Rename the folders in this path whose names end in a dot or space or are device names such as CON, then choose it again.")?;
        if !source.is_dir() || !source.join(".git").exists() {
            return Err("Choose the root of a local Git project with a commit.".into());
        }
        let args = shlex::split(&self.workload)
            .filter(|a| a.first().is_some_and(|s| !s.is_empty()))
            .ok_or("Check the command and its quotes.")?;
        if let Some(Err(e)) = runtime_note(&self.workload, &tool_path()) {
            return Err(e);
        }
        if self.scope != Scope::Function {
            timeout::parse(&self.timeout)?;
        }
        if self.scope != Scope::Function {
            whole::app_dir(&source, &self.subdir)?;
        }
        if process("git")
            .current_dir(&source)
            .args(["rev-parse", "--verify", "-q", "HEAD"])
            .output()
            .is_ok_and(|o| o.status.code() == Some(1))
        {
            return Err("This repository has no commit yet. Run git add -A, then git commit -m \"First commit\", and choose it again.".into());
        }
        if source.join(".git").is_file() && !head_exists(&source) {
            return Err(if is_linked_worktree(&source) {
                "Git cannot read this linked worktree. Its main repository may have moved or been removed. Run git worktree repair there, or choose another folder."
            } else {
                "Git cannot read this project. Its Git folder, named in the .git file, may have moved or been removed. Repair it or choose another folder."
            }
            .into());
        }
        if let Some(why) = self.revision_changed() {
            return Err(why);
        }
        let copies = if self.scope == Scope::Function { 1 } else { 2 };
        check_space(
            copy_estimate(&source)
                .map(|bytes| bytes.saturating_mul(copies).saturating_add(COPY_MARGIN)),
            free_space_at(dest),
        )?;
        fs::create_dir_all(dest).map_err(|e| e.to_string())?;
        let dir = tempfile::Builder::new()
            .prefix("port-")
            .tempdir_in(dest)
            .map_err(|e| e.to_string())?;
        let repo = dir.path().join("source");
        clone_project(&source, &repo)?;
        if !repo.join(".git/HEAD").is_file() {
            return Err("Commit your source before running.".into());
        }
        let Some(commit) = head_commit(&repo) else {
            return Err("Commit your source before running.".into());
        };
        if let Some(why) = self.moved_from_approval(Some(&commit)) {
            return Err(why);
        }
        let note = submodule_note(&repo);
        if self.scope != Scope::Function {
            let root = dir.keep();
            *kept = Some(Kept {
                dir: root.clone(),
                commit,
            });
            return whole::run(self, root, tool, &args)
                .map(|r| noted(r, &note))
                .map_err(|e| with_note(e, &note));
        }
        // Errors carry the submodule warning too: it was computed before anything could fail.
        let function_run = || -> Result<Report, String> {
            let log = fs::File::create(dir.path().join("run.log")).map_err(|e| e.to_string())?;
            let report =
                fs::File::create(dir.path().join("report.json")).map_err(|e| e.to_string())?;
            let mut cmd = process(tool);
            cmd.env("PATH", tool_path())
                .current_dir(&repo)
                .args(["go", "--json"]);
            if !self.function.trim().is_empty() {
                cmd.args(["--function", self.function.trim()]);
            }
            cmd.args(agent_args(&self.agent, self.custom));
            let started = std::time::SystemTime::now();
            let mut child = cmd
                .arg("--")
                .args(args)
                .stdin(Stdio::null())
                .stderr(log)
                .stdout(report)
                .spawn()
                .map_err(|e| format!("Could not start Rust Anything. {e}"))?;
            let folder = dir.keep();
            *kept = Some(Kept {
                dir: folder.clone(),
                commit,
            });
            track(child.id(), true);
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
            let status = child.wait();
            track(child.id(), false);
            let status = status.map_err(|e| format!("{e} in {}", folder.display()))?;
            let report = read_run(
                status.success(),
                &folder.join("report.json"),
                &folder.join("source"),
                started,
            );
            Ok(noted(
                report,
                &format!("Files and run.log in {}", folder.display()),
            ))
        };
        function_run()
            .map(|r| noted(r, &note))
            .map_err(|e| with_note(e, &note))
    }
}

fn read_run(ok: bool, path: &Path, repo: &Path, started: std::time::SystemTime) -> Report {
    match read_report(path, &["stage"]) {
        Ok(mut data) => {
            if let Some(gate) = last_gate(&data, repo, started) {
                for key in ["answer", "claims", "held_out"] {
                    if data[key].is_null() {
                        data[key] = gate[key].clone();
                    }
                }
                if gate["passed"] == false {
                    data["answer"] = "not_ready".into();
                }
            }
            Report {
                text: summary(ok, &data),
                facts: Some(Facts::read(ok, &data)),
            }
        }
        Err(why) => format!("No result. {why}").into(),
    }
}

fn last_gate(
    data: &serde_json::Value,
    repo: &Path,
    started: std::time::SystemTime,
) -> Option<serde_json::Value> {
    if !matches!(data["stage"].as_str()?, "on" | "passed" | "slower") {
        return None;
    }
    let dir = repo
        .join(data["crate_dir"].as_str()?)
        .canonicalize()
        .ok()
        .filter(|d| repo.canonicalize().is_ok_and(|r| d.starts_with(r)))?;
    let path = dir
        .join(".rust-anything/last-gate.json")
        .canonicalize()
        .ok()
        .filter(|p| p.starts_with(&dir))?;
    if fs::metadata(&path).ok()?.modified().ok()? < started {
        return None;
    }
    read_report(&path, &["passed"])
        .ok()
        .filter(|gate| gate["passed"].is_boolean())
}

fn read_report(path: &Path, need: &[&str]) -> Result<serde_json::Value, String> {
    let bytes = fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "The report was not written. Check run.log.".to_string(),
        _ => format!("The report could not be read: {e}. Check run.log."),
    })?;
    parse_report(&bytes, need)
}

fn parse_report(bytes: &[u8], need: &[&str]) -> Result<serde_json::Value, String> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let data: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|e| format!("The report is malformed or cut off ({e}). Check run.log."))?;
    let missing: Vec<_> = need
        .iter()
        .copied()
        .filter(|k| data.get(k).is_none())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "The report is incomplete, missing {}. Check run.log.",
            missing.join(", ")
        ));
    }
    if !data.is_object() {
        return Err("The report is incomplete, expected a JSON object. Check run.log.".into());
    }
    Ok(data)
}

fn summary(ok: bool, data: &serde_json::Value) -> String {
    let facts = Facts::read(ok, data);
    let Some(title) = facts.title() else {
        return if evidence::unconfirmed(data) {
            evidence::UNCONFIRMED.into()
        } else {
            evidence::NO_RESULT.into()
        };
    };
    let mut lines = vec![title.to_string()];
    if let Some(name) = data["pick"]["function"].as_str() {
        lines.push(format!("Function: {name}"));
    }
    if let (Some(m), Some(c)) = (facts.matched, facts.cases) {
        lines.push(format!("{m}/{c} recorded calls matched."));
    }
    if let Some(tried) = &facts.new_inputs {
        lines.push(format!("New inputs: {tried}"));
    }
    if let Some(recording) = data["recording"].as_object() {
        let count = |k: &str| recording.get(k).and_then(|v| v.as_u64());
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
        Some(x) if x < 1.0 && (facts.passed() || facts.stage == "slower") => {
            lines.push(format!("Slower than the original in this run: {x:.2}×"))
        }
        Some(x) if facts.passed() => lines.push(format!("Function speedup in this run: {x:.2}×")),
        None if facts.passed() => lines.push(
            "Performance was not measured. Matching outputs do not show it is faster.".into(),
        ),
        _ => {}
    }
    lines.extend(evidence::lines(data, &facts));
    for key in ["task", "next"] {
        if let Some(s) = data[key].as_str() {
            lines.push(s.to_string());
        }
    }
    lines.join("\n")
}

fn shareable(report: &str, facts: Option<&Facts>) -> String {
    let mut lines = Vec::new();
    if let Some(title) = report.lines().next().filter(|t| evidence::is_title(t)) {
        lines.push(title.to_string());
    }
    if let Some((m, c)) = report.lines().find_map(counts) {
        lines.push(format!("{m}/{c} recorded calls matched."));
    }
    if let Some(tried) = facts.and_then(|f| f.new_inputs.as_ref()) {
        lines.push(format!("New inputs: {tried}"));
    }
    if let Some(found) = facts.and_then(|f| f.uncovered.as_ref()) {
        lines.push(found.counts());
    }
    let speed = report.lines().find_map(|l| {
        [
            "Function speedup in this run: ",
            "Slower than the original in this run: ",
        ]
        .into_iter()
        .find_map(|prefix| {
            let val = l
                .strip_prefix(prefix)?
                .strip_suffix('×')?
                .parse::<f64>()
                .ok()?;
            (val.is_finite() && val > 0.0).then_some((prefix, val))
        })
    });
    if let Some((prefix, speed)) = speed {
        lines.push(format!("{prefix}{speed:.2}×"));
    }
    lines.join("\n")
}

/// Which pipeline stage a progress message belongs to.
fn busy_stage(progress: &str) -> Option<usize> {
    match progress.lines().next().unwrap_or_default() {
        "Mapping the application…" | "Building the bridge…" => Some(1),
        "Recording original behavior…" => Some(2),
        "Preparing the port…" | "Writing and building the Rust port…" => Some(3),
        "Replaying the Rust app…"
        | "Checking replay and quality gates…"
        | "Benchmarking the port…" => Some(4),
        "Profiling the workload…" | "Copying the latest commit…" => Some(0),
        _ => None,
    }
}

fn stage_name(i: usize, app: bool, task: bool) -> &'static str {
    match (i, app) {
        (0, true) => "Clone project",
        (0, false) => "Find a hot path",
        (1, true) => "Map the app",
        (1, false) => "Create a crate",
        (2, _) => "Save inputs",
        (3, _) if task => "Write TASK.md",
        (3, _) => "Write Rust",
        (4, true) => "Compare cases",
        (4, false) => "Compare outputs",
        _ => "Finish",
    }
}

fn span(d: std::time::Duration) -> String {
    let s = d.as_secs();
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m {}s", s / 60, s % 60)
    } else {
        format!("{}h {}m", s / 3600, s % 3600 / 60)
    }
}

/// Time spent in each stage of one run, in the order they ran.
#[derive(Debug, Default, Clone)]
struct Timeline {
    done: Vec<(usize, std::time::Duration)>,
    current: Option<(usize, std::time::Instant)>,
    unfinished: Option<(usize, std::time::Duration)>,
}

impl Timeline {
    fn enter(&mut self, stage: usize, now: std::time::Instant) {
        if self.current.is_some_and(|(i, _)| i == stage) {
            return;
        }
        if let Some((i, at)) = self.current.take() {
            self.done.push((i, now - at));
        }
        self.current = Some((stage, now));
    }
    /// Ends the run. The stage still running counts as complete only if the run passed.
    fn finish(&mut self, passed: bool, now: std::time::Instant) {
        if let Some((i, at)) = self.current.take() {
            if passed {
                self.done.push((i, now - at));
            } else {
                self.unfinished = Some((i, now - at));
            }
        }
    }
    fn line(&self, app: bool, task: bool) -> Option<String> {
        let mut parts: Vec<_> = self
            .done
            .iter()
            .map(|(i, d)| format!("{} {}", stage_name(*i, app, task), span(*d)))
            .collect();
        if let Some((i, d)) = self.unfinished {
            parts.push(format!(
                "{} {} (did not finish)",
                stage_name(i, app, task),
                span(d)
            ));
        }
        (!parts.is_empty()).then(|| format!("Stage times: {}", parts.join(" · ")))
    }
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
            let o = process("git")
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
    fn fixture_git(dir: &Path, args: &[&str]) -> String {
        let o = process("git")
            .current_dir(dir)
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "protocol.file.allow=always",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8(o.stdout).unwrap()
    }

    fn approved_form(dir: &Path) -> Form {
        let mut form = Form {
            source: Some(dir.into()),
            workload: "fixture-workload".into(),
            ..Default::default()
        };
        let _ = form.update(Message::Port(Action::Trust(true)));
        let _ = form.update(Message::Port(Action::Snapshot(Ok((
            dir.into(),
            snapshot(dir),
        )))));
        form
    }

    #[test]
    fn a_snapshot_of_another_commit_withdraws_the_approval() {
        let root = tempfile::tempdir().unwrap();
        let d = root.path();
        fixture_git(d, &["init", "-q"]);
        fixture_git(d, &["commit", "-q", "--allow-empty", "-m", "one"]);
        let mut form = approved_form(d);
        assert!(form.trusted && !form.snapshot_pending);
        fixture_git(d, &["commit", "-q", "--allow-empty", "-m", "two"]);
        let _ = form.update(Message::Port(Action::Trust(true)));
        fixture_git(d, &["commit", "-q", "--allow-empty", "-m", "three"]);
        let _ = form.update(Message::Port(Action::Snapshot(Ok((d.into(), snapshot(d))))));
        assert!(!form.trusted && form.approved.is_none());
        assert!(form.result.contains(REAPPROVE));
        assert_eq!(
            snapshot_commit("Testing commit abc1234. No uncommitted changes."),
            Some("abc1234")
        );
        assert_eq!(snapshot_commit(""), None);
    }

    #[test]
    fn a_new_commit_after_approval_asks_again() {
        let root = tempfile::tempdir().unwrap();
        let d = root.path();
        fixture_git(d, &["init", "-q"]);
        fixture_git(d, &["commit", "-q", "--allow-empty", "-m", "one"]);
        let form = approved_form(d);
        assert!(form.trusted && form.approved.as_ref().is_some_and(|a| a.len() == 40));
        assert!(form.revision_changed().is_none());
        let first = form.approved.clone().unwrap();
        fixture_git(d, &["commit", "-q", "--allow-empty", "-m", "two"]);
        let why = form.revision_changed().unwrap();
        assert!(
            why.contains(&first[..7]) && why.contains(REAPPROVE),
            "{why}"
        );
        let err = form
            .launch(&d.join("ports"), Path::new("unused"))
            .unwrap_err();
        assert_eq!(err, why);
        assert!(!d.join("ports").exists());
    }

    #[test]
    fn approving_before_the_first_commit_does_not_approve_a_later_one() {
        let root = tempfile::tempdir().unwrap();
        let d = root.path();
        fixture_git(d, &["init", "-q"]);
        let form = approved_form(d);
        assert_eq!(form.approved.as_deref(), Some(""));
        fixture_git(d, &["commit", "-q", "--allow-empty", "-m", "first"]);
        let why = form.revision_changed().unwrap();
        assert!(
            why.contains("no commit") && why.contains(REAPPROVE),
            "{why}"
        );
        let err = form
            .launch(&d.join("ports"), Path::new("unused"))
            .unwrap_err();
        assert_eq!(err, why);
    }

    #[test]
    fn a_branch_switch_after_approval_asks_again() {
        let root = tempfile::tempdir().unwrap();
        let d = root.path();
        fixture_git(d, &["init", "-q"]);
        fixture_git(d, &["commit", "-q", "--allow-empty", "-m", "one"]);
        fixture_git(d, &["switch", "-q", "-c", "feature"]);
        fixture_git(d, &["commit", "-q", "--allow-empty", "-m", "feature work"]);
        let form = approved_form(d);
        assert!(form.revision_changed().is_none());
        fixture_git(d, &["switch", "-q", "-"]);
        assert!(form.revision_changed().is_some());
        let mut ui = form.clone();
        let _ = ui.update(Message::Port(Action::Run));
        assert!(!ui.trusted && !ui.busy && ui.approved.is_none());
        assert!(ui.result.contains(REAPPROVE), "{}", ui.result);
        assert!(ui.snapshot.starts_with("Testing commit"));
    }

    #[test]
    fn the_copy_must_be_the_approved_commit() {
        let root = tempfile::tempdir().unwrap();
        let d = root.path().join("src");
        fs::create_dir(&d).unwrap();
        fixture_git(&d, &["init", "-q"]);
        fixture_git(&d, &["commit", "-q", "--allow-empty", "-m", "one"]);
        let form = approved_form(&d);
        let now = head_commit(&d).unwrap();
        assert!(form.moved_from_approval(Some(&now)).is_none());
        assert!(form.moved_from_approval(None).is_some());
        fixture_git(&d, &["commit", "-q", "--allow-empty", "-m", "two"]);
        assert!(
            form.moved_from_approval(head_commit(&d).as_deref())
                .is_some()
        );
        let unapproved = Form::default();
        assert!(unapproved.moved_from_approval(Some(&now)).is_none());
        assert!(unapproved.moved_from_approval(None).is_none());
    }

    #[test]
    fn linked_worktree_supplies_the_run_copy() {
        let root = tempfile::tempdir().unwrap();
        let main = root.path().join("main");
        fs::create_dir(&main).unwrap();
        fixture_git(&main, &["init", "-q"]);
        fs::write(main.join("a.txt"), "a").unwrap();
        fixture_git(&main, &["add", "."]);
        fixture_git(&main, &["commit", "-qm", "parent commit"]);
        let linked = root.path().join("linked");
        fixture_git(
            &main,
            &[
                "worktree",
                "add",
                "-q",
                linked.to_str().unwrap(),
                "-b",
                "other",
            ],
        );
        fs::write(linked.join("b.txt"), "b").unwrap();
        fixture_git(&linked, &["add", "."]);
        fixture_git(&linked, &["commit", "-qm", "linked commit"]);
        assert!(linked.join(".git").is_file());
        let short = |dir: &Path| fixture_git(dir, &["rev-parse", "--short", "HEAD"]);
        assert_ne!(short(&main), short(&linked));
        assert!(
            snapshot(&linked).starts_with(&format!("Testing commit {}.", short(&linked).trim()))
        );
        let copy = root.path().join("copy");
        clone_project(&linked, &copy).unwrap();
        assert!(copy.join("b.txt").is_file());
        assert_eq!(
            fixture_git(&copy, &["log", "-1", "--format=%s"]).trim(),
            "linked commit"
        );
        let form = Form {
            source: Some(linked.clone()),
            workload: "fixture-workload".into(),
            trusted: true,
            ..Default::default()
        };
        let ports = root.path().join("ports");
        assert!(is_linked_worktree(&linked));
        fs::remove_dir_all(&main).unwrap();
        let err = form
            .launch(&ports, &root.path().join("no-such-tool"))
            .unwrap_err();
        assert!(err.contains("linked worktree"), "{err}");
    }

    #[test]
    fn a_broken_git_file_that_is_not_a_worktree_gets_a_generic_message() {
        let root = tempfile::tempdir().unwrap();
        let moved = root.path().join("gone");
        fs::write(
            root.path().join(".git"),
            format!("gitdir: {}\n", moved.join("modules/lib").display()),
        )
        .unwrap();
        assert!(!is_linked_worktree(root.path()));
        for (gitdir, linked) in [
            ("C:/repo/.git/worktrees/wt", true),
            ("C:\\repo\\.git\\worktrees\\wt\\", true),
            ("../main/.git/worktrees/linked/modules/lib", false),
            ("C:/repo/.git/modules/lib", false),
            ("C:/repo/.git/worktrees", false),
        ] {
            fs::write(root.path().join(".git"), format!("gitdir: {gitdir}\n")).unwrap();
            assert_eq!(is_linked_worktree(root.path()), linked, "{gitdir}");
        }
        fs::write(
            root.path().join(".git"),
            format!("gitdir: {}\n", moved.join("modules/lib").display()),
        )
        .unwrap();
        let form = Form {
            source: Some(root.path().into()),
            workload: "fixture-workload".into(),
            trusted: true,
            ..Default::default()
        };
        let err = form
            .launch(&root.path().join("ports"), Path::new("unused"))
            .unwrap_err();
        assert!(err.starts_with("Git cannot read this project"), "{err}");
        assert!(!err.contains("worktree"), "{err}");
    }

    #[test]
    fn compare_the_estimate_with_free_space() {
        assert!(check_space(Some(100), Some(100)).is_ok());
        let err = check_space(Some(2_500_000_000), Some(1_200_000)).unwrap_err();
        assert!(err.contains("2.5 GB") && err.contains("1.2 MB"), "{err}");
        assert!(check_space(Some(101), Some(100)).is_err());
        // Zero bytes is a real answer. An unknown estimate or reading never blocks.
        assert!(check_space(Some(0), Some(0)).is_ok());
        assert!(check_space(None, Some(0)).is_ok());
        assert!(check_space(Some(u64::MAX), None).is_ok());
        assert_eq!(human_size(999), "999 B");
        assert_eq!(human_size(1_500), "1.5 KB");
    }

    #[test]
    fn estimate_a_copy_from_the_committed_files() {
        let root = tempfile::tempdir().unwrap();
        let d = root.path();
        assert_eq!(copy_estimate(d), None);
        fixture_git(d, &["init", "-q"]);
        assert_eq!(copy_estimate(d), None);
        fixture_git(d, &["commit", "-q", "--allow-empty", "-m", "empty"]);
        assert_eq!(copy_estimate(d), Some(0));
        fs::create_dir(d.join("sub dir")).unwrap();
        fs::write(d.join("sub dir/a.bin"), vec![1u8; 1000]).unwrap();
        fs::write(d.join("b.txt"), vec![2u8; 500]).unwrap();
        fs::write(d.join("untracked.bin"), vec![3u8; 9999]).unwrap();
        fixture_git(d, &["add", "sub dir", "b.txt"]);
        fixture_git(d, &["commit", "-qm", "files"]);
        // Two files of under one block each: one block apiece, twice.
        assert_eq!(copy_estimate(d), Some(4 * BLOCK));
    }

    #[test]
    fn read_free_space_of_the_destination_volume() {
        let root = tempfile::tempdir().unwrap();
        assert!(free_space_at(root.path()).is_some_and(|n| n > 0));
        // A folder that does not exist yet is measured through its nearest parent.
        assert!(free_space_at(&root.path().join("ports/not/yet")).is_some());
    }

    #[test]
    fn name_submodules_that_are_empty_in_the_copy() {
        let root = tempfile::tempdir().unwrap();
        let lib = root.path().join("lib");
        fs::create_dir(&lib).unwrap();
        fixture_git(&lib, &["init", "-q"]);
        fs::write(lib.join("data.txt"), "x").unwrap();
        fixture_git(&lib, &["add", "."]);
        fixture_git(&lib, &["commit", "-qm", "lib"]);
        let main = root.path().join("main");
        fs::create_dir(&main).unwrap();
        fixture_git(&main, &["init", "-q"]);
        fs::write(main.join("a.txt"), "a").unwrap();
        fixture_git(&main, &["add", "."]);
        fixture_git(
            &main,
            &[
                "submodule",
                "add",
                "-q",
                lib.to_str().unwrap(),
                "vendor/my lib",
            ],
        );
        fixture_git(&main, &["commit", "-qm", "with submodule"]);
        assert!(missing_submodules(&main).is_empty());
        assert!(submodule_note(&main).is_empty());
        let copy = root.path().join("copy");
        fixture_git(
            root.path(),
            &[
                "clone",
                "-q",
                "--no-local",
                "--depth=1",
                "--",
                main.to_str().unwrap(),
                copy.to_str().unwrap(),
            ],
        );
        assert_eq!(missing_submodules(&copy), ["vendor/my lib"]);
        let note = submodule_note(&copy);
        assert!(note.contains("1 Git submodule is empty") && note.contains("vendor/my lib"));
        assert!(note.contains("does not fetch"), "{note}");
        assert!(!copy.join("vendor/my lib/data.txt").exists());
        fixture_git(&copy, &["submodule", "update", "--init", "-q"]);
        assert!(missing_submodules(&copy).is_empty());
        assert_eq!(with_note("Done".into(), ""), "Done");
        assert_eq!(with_note("Done".into(), "Warning"), "Done\nWarning");
    }

    #[test]
    #[cfg(unix)]
    fn a_function_run_that_cannot_start_still_shows_the_submodule_warning() {
        let root = tempfile::tempdir().unwrap();
        let lib = root.path().join("lib");
        fs::create_dir(&lib).unwrap();
        fixture_git(&lib, &["init", "-q"]);
        fs::write(lib.join("data.txt"), "x").unwrap();
        fixture_git(&lib, &["add", "."]);
        fixture_git(&lib, &["commit", "-qm", "lib"]);
        let main = root.path().join("main");
        fs::create_dir(&main).unwrap();
        fixture_git(&main, &["init", "-q"]);
        fs::write(main.join("a.txt"), "a").unwrap();
        fixture_git(&main, &["add", "."]);
        fixture_git(
            &main,
            &["submodule", "add", "-q", lib.to_str().unwrap(), "vendor"],
        );
        fixture_git(&main, &["commit", "-qm", "with submodule"]);
        let form = Form {
            source: Some(main),
            workload: "fixture-workload".into(),
            scope: Scope::Function,
            trusted: true,
            ..Default::default()
        };
        let err = form
            .launch(
                &root.path().join("ports"),
                &root.path().join("no-such-tool"),
            )
            .unwrap_err();
        assert!(err.starts_with("Could not start Rust Anything."), "{err}");
        assert!(err.contains("1 Git submodule is empty"), "{err}");
    }

    #[test]
    fn a_project_without_submodules_gets_no_note() {
        let root = tempfile::tempdir().unwrap();
        fixture_git(root.path(), &["init", "-q"]);
        fs::write(root.path().join("a.txt"), "a").unwrap();
        fixture_git(root.path(), &["add", "."]);
        fixture_git(root.path(), &["commit", "-qm", "one"]);
        assert!(missing_submodules(root.path()).is_empty());
        assert!(missing_submodules(&root.path().join("missing")).is_empty());
    }

    #[test]
    fn shareable_summary_preserves_slower_speed_line() {
        let data = json!({
            "stage": "on", "cases": 4, "matched": 4, "speedup": 0.75,
        });
        let report = summary(true, &data);
        let out = shareable(&report, None);
        assert!(
            out.contains("Slower than the original in this run: 0.75×"),
            "{out}"
        );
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
        let out = shareable(&report, Some(&Facts::read(true, &data)));
        assert_eq!(
            out,
            "Matched and switched on in the copy\n22/22 recorded calls matched.\nNew inputs: unknown, Rust Anything did not report them.\nFunction speedup in this run: 3.50×"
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
        let failed = "Build failed after three attempts. See run.log.\nCompiler: error[E0425]: cannot find value `x`\nLocation: rust-port/src/main.rs:12:5\nRun folder: C:/x";
        assert_eq!(shareable(failed, None), "");
        let odd = "Prompt: /Users/example/x\n3/4 cases matched\nAPI_KEY=dummy-value";
        assert_eq!(shareable(odd, None), "3/4 recorded calls matched.");
        assert_eq!(shareable("", None), "");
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
    #[ignore = "writes PNG snapshots to RUSTIFY_SNAPSHOTS"]
    fn render_screens() {
        let out = PathBuf::from(std::env::var("RUSTIFY_SNAPSHOTS").unwrap());
        let history = vec![
            RunEntry {
                dir: PathBuf::from("/tmp/port-1"),
                headline: "Matched and switched on in the copy".into(),
                details: vec![
                    "Function: calc.score".into(),
                    "412/412 recorded calls matched.".into(),
                    "Speed: 6.2x faster than the original".into(),
                ],
                verdict: Some(true),
                project: "score-app".into(),
                scope: "Function".into(),
                tool: "claude".into(),
                workload: "python3 main.py".into(),
                age: "12 min ago".into(),
                retry: false,
            },
            RunEntry {
                dir: PathBuf::from("/tmp/port-2"),
                headline: "Replay mismatch.".into(),
                verdict: Some(false),
                project: "json-tools".into(),
                scope: "Whole CLI app".into(),
                tool: "codex".into(),
                workload: "node cli.js --pretty".into(),
                age: "yesterday".into(),
                retry: false,
                ..Default::default()
            },
            RunEntry {
                dir: PathBuf::from("/tmp/port-3"),
                headline: "Result not saved".into(),
                age: "4 days ago".into(),
                retry: false,
                ..Default::default()
            },
        ];
        let base = Form {
            runs_home: Some(PathBuf::from("/Users/you/Ports")),
            found: scan(),
            ra: version::parse("rust-anything 6.2.0"),
            runs: history,
            ..Default::default()
        };
        let filled = Form {
            source: Some(PathBuf::from("/Users/you/code/score-app")),
            snapshot: "Commit a642a6e, no uncommitted changes".into(),
            workload: "python3 main.py".into(),
            agent: "claude".into(),
            trusted: true,
            ..base.clone()
        };
        let sample = json!({
            "stage": "passed", "cases": 412, "matched": 412, "speedup": 6.2,
            "pick": {"function": "Score", "file": "calc/score.go"},
            "claims": [
                {"id":"behavior","against":"original","outcome":"passed","level":"tested",
                 "scope":"all exports","inputs":{"count":412},"rests_on":["float-tolerance:1e-9"]},
                {"id":"held-out","against":"original","outcome":"unsupported","level":"unknown",
                 "scope":"new inputs","reason":"not tried for Go"},
                {"id":"budgets","against":"original","outcome":"not_run","level":"unknown",
                 "scope":"bench budgets for 1 function","reason":"not timed"}
            ]
        });
        let done = Form {
            result: summary(true, &sample),
            facts: Some(Facts::read(true, &sample)),
            run_dir: Some(PathBuf::from("/tmp")),
            ..filled.clone()
        };
        let gaps = {
            let entry = |id: &str, family: &str, state: &str, note: &str, case: &str| json!({"id":id,"family":family,"state":state,"note":note,"candidate":case});
            let data = json!({"schema":"rust-anything/evidence@1","sources":{"cli_cases":11},"entries":[
                entry("command:main.py#hello", "command", "matched", "", ""),
                entry("command:main.py#bye", "command", "uncovered", "no recorded case runs `bye`", "{\"args\":[\"bye\"]}"),
                entry("flag:main.py#bye/--quiet", "flag", "uncovered", "no recorded case passes it", "{\"args\":[\"bye\",\"--quiet\"]}"),
                entry("flag:main.py#hello/--shout", "flag", "uncovered", "no recorded case passes it", "{\"args\":[\"hello\",\"--shout\"]}"),
                entry("flag:main.py#hello/<name>", "flag", "uncovered", "a positional argument is not linked automatically: bind a case", ""),
                entry("env:GREETING", "env", "uncovered", "no recorded CLI case sets `GREETING`", "{\"args\":[],\"env\":{\"GREETING\":\"<value>\"}}"),
            ]});
            Uncovered::read(data.to_string().as_bytes(), false, 11)
        };
        let whole = Form {
            scope: Scope::Cli,
            result: format!(
                "Recorded cases matched\n11/11 cases matched\nNew inputs: not tried for whole apps.\n{}\nPerformance was not measured. Matching outputs do not show it is faster.",
                gaps.summary()
            ),
            facts: Some(Facts {
                stage: "app_matched".into(),
                matched: Some(11),
                cases: Some(11),
                new_inputs: Some("not tried for whole apps.".into()),
                uncovered: Some(gaps),
                ..Default::default()
            }),
            run_dir: Some(PathBuf::from("/tmp")),
            ..filled.clone()
        };
        let whole_list = Form {
            show_uncovered: true,
            ..whole.clone()
        };
        let busy = Form {
            busy: true,
            elapsed: std::time::Duration::from_secs(83),
            progress: "Recording original behavior…\n120 cases recorded".into(),
            ..filled.clone()
        };
        let runs = Form {
            page: Page::Runs,
            runs_note: "3 runs, newest first.".into(),
            selected: Some(PathBuf::from("/tmp/port-1")),
            ..base.clone()
        };
        let tools = Form {
            page: Page::Tools,
            ..base.clone()
        };
        let settings = Form {
            page: Page::Settings,
            ..base.clone()
        };
        let unit = |id: &str, name: &str, line: u64, p: f64, ceiling: f64| assess::Unit {
            id: id.into(),
            name: name.into(),
            file: "textkit.py".into(),
            line,
            p,
            portable: true,
            ceiling: Some(ceiling),
            ..Default::default()
        };
        let assess = Form {
            page: Page::Assess,
            source: Some(PathBuf::from("/Users/me/code/textkit")),
            workload: "python3 bench.py".into(),
            trusted: true,
            assess: assess::State {
                target: "1.15".into(),
                key: "rak_example".into(),
                measured: Some(assess::Measured {
                    language: "python".into(),
                    total_ms: 953.,
                    repo_pct: 75.,
                    units: vec![
                        unit("u1", "title_case", 4, 0.22, 1.29),
                        unit("u2", "parse_kv", 30, 0.12, 1.14),
                        unit("u3", "format_number", 16, 0.08, 1.08),
                    ],
                    deps: vec![],
                    whole: None,
                }),
                scored: Some(serde_json::json!({
                    "verdict": { "value": "not-enough-evidence", "why": "Porting {{u1}} lands at 1.04-1.16x, which straddles the 1.15x target. Measure on your real workload, or port the first unit and compare." },
                    "model": { "version": "wi-2026.12.12" },
                    "plans": [
                        { "units": ["u1"], "p": 0.22, "ceiling": { "v": 1.29 }, "band": { "lo": 1.04, "hi": 1.16 },
                          "cost": { "tokens": { "p10": 370000.0, "p90": 4300000.0 } } },
                        { "units": ["u1", "u2"], "p": 0.34, "ceiling": { "v": 1.52 }, "band": { "lo": 1.07, "hi": 1.28 },
                          "cost": { "tokens": { "p10": 730000.0, "p90": 8700000.0 } } }
                    ]
                })),
                ..Default::default()
            },
            ..base.clone()
        };
        let mut tour_measured = assess.clone();
        tour_measured.assess.scored = None;
        tour_measured.assess.target = "1.3".into();
        let mut tour_scored = tour_measured.clone();
        tour_scored.assess.scored = Some(serde_json::json!({
            "verdict": { "value": "worth-it", "why": "Porting {{u1}} + {{u2}} is expected to reach 1.17-1.45x end to end, at or above the 1.15x target." },
            "model": { "version": "wi-2026.12.32" },
            "plans": [
                { "units": ["u1"], "p": 0.22, "ceiling": { "v": 1.29 }, "band": { "lo": 1.1, "hi": 1.24 },
                  "cost": { "tokens": { "p10": 370000.0, "p90": 4300000.0 } } },
                { "units": ["u1", "u2"], "p": 0.34, "ceiling": { "v": 1.52 }, "band": { "lo": 1.17, "hi": 1.45 },
                  "cost": { "tokens": { "p10": 730000.0, "p90": 8700000.0 } } }
            ]
        }));
        tour_scored.assess.target = "1.15".into();
        let mut tour_whole = tour_measured.clone();
        tour_whole.assess.scope = "cli";
        if let Some(m) = tour_whole.assess.measured.as_mut() {
            m.whole = Some(assess::Whole {
                scope: "cli",
                files: 3,
                app_loc: 107,
                startup_ms: Some(18.7),
                runtime_rss_mb: Some(9.5),
                peak_rss_mb: Some(11.5),
            });
        }
        tour_whole.assess.scored = Some(serde_json::json!({
            "verdict": { "value": "not-enough-evidence", "why": "The ceiling allows 4.37x (runtime startup is 2% of the run and the project's own code 75%), but there are fewer than 5 recorded whole CLI app ports in this language to estimate a realistic speedup or cost." },
            "model": { "version": "wi-2026.12.32" },
            "whole": { "scope": "cli", "ceiling": { "v": 4.37 }, "startup_share": 0.02, "code_share": 0.75 },
            "plans": []
        }));
        let wide = Form {
            sidebar_w: 300.,
            report_w: 520.,
            ..done.clone()
        };
        let focus = Form {
            sidebar_hidden: true,
            ..done.clone()
        };
        let prepared = Form {
            result: "Task prepared. No port verified yet.\n12 cases recorded. Review work/TASK.md and work/RUSTIFY-PLAN.md.".into(),
            run_dir: Some(PathBuf::from("/tmp")),
            scope: Scope::Cli,
            agent: String::new(),
            ..filled.clone()
        };
        let task_shown = Form {
            task_preview: Some(Ok(preview::TaskPreview {
                text: "Port the entire application behind this entry point [\"node\",\"cli.js\"] to a standalone Rust CLI. Match arguments, stdin, stdout, stderr and exit status. Read RUSTIFY-PLAN.md and the implementation, including dependencies and edge cases.".into(),
                cut: false,
            })),
            ..prepared.clone()
        };
        let task_missing = Form {
            task_preview: Some(Err("TASK.md was not found in the run folder.".into())),
            ..prepared
        };
        for (name, mut form) in [
            ("empty", base),
            ("filled", filled),
            ("done", done),
            ("whole", whole),
            ("whole-list", whole_list),
            ("busy", busy),
            ("runs", runs),
            ("tools", tools),
            ("settings", settings),
            ("assess", assess),
            ("tour-1-measured", tour_measured),
            ("tour-2-scored", tour_scored),
            ("tour-3-whole", tour_whole),
            ("wide", wide),
            ("focus", focus),
            ("task-preview", task_shown),
            ("task-missing", task_missing),
        ] {
            if std::env::var_os("RUSTIFY_LIGHT").is_some() {
                form.display.appearance = Appearance::Light;
            }
            let settings = iced::Settings {
                fonts: vec![
                    include_bytes!("../assets/fonts/MonaSans.ttf")
                        .as_slice()
                        .into(),
                    include_bytes!("../assets/fonts/RustifySans.ttf")
                        .as_slice()
                        .into(),
                    include_bytes!("../assets/fonts/PlexMono.ttf")
                        .as_slice()
                        .into(),
                ],
                default_font: Font::with_name("Mona Sans"),
                ..Default::default()
            };
            let mut ui = iced_test::simulator::Simulator::with_size(
                settings,
                iced::Size::new(
                    1180.,
                    if name.starts_with("tour") {
                        1240.
                    } else {
                        806.
                    },
                ),
                form.view(),
            );
            let snap = ui.snapshot(&theme(form.display)).unwrap();
            assert!(snap.matches_image(out.join(name)).unwrap());
        }
    }
    #[test]
    fn prepared_runs_are_found_by_how_the_headline_starts() {
        assert!(is_prepared("Task prepared. No port verified yet."));
        assert!(is_prepared("Task prepared. No port checked yet."));
        assert!(!is_prepared("Verified and enabled in the copy"));
        assert!(!is_prepared(""));
    }
    #[test]
    fn task_preview_toggles_and_reports_a_missing_file() {
        let run = tempfile::tempdir().unwrap();
        let mut f = Form {
            run_dir: Some(run.path().to_path_buf()),
            ..Default::default()
        };
        let _ = f.update(Message::Port(Action::TaskPreview));
        assert_eq!(
            f.task_preview,
            Some(Err("TASK.md was not found in the run folder.".into()))
        );
        fs::create_dir(run.path().join("work")).unwrap();
        fs::write(run.path().join("work/TASK.md"), "Port it.").unwrap();
        let _ = f.update(Message::Port(Action::TaskPreview));
        assert!(f.task_preview.is_none());
        let _ = f.update(Message::Port(Action::TaskPreview));
        assert_eq!(
            f.task_preview.as_ref().unwrap().as_ref().unwrap().text,
            "Port it."
        );
        f.reset();
        assert!(f.task_preview.is_none());
        let _ = f.update(Message::Port(Action::TaskPreview));
        assert!(f.task_preview.is_none(), "no run folder, nothing to show");
    }
    #[test]
    fn the_tool_is_kept_only_when_asked_and_only_by_name() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("prefs/tool.json");
        let fresh = || Form {
            tool_file: Some(file.clone()),
            found: vec![
                ("claude", PathBuf::from("claude")),
                ("codex", PathBuf::from("codex")),
            ],
            ..Default::default()
        };
        let mut f = fresh();
        let _ = f.update(Message::Port(Action::Agent("claude")));
        assert!(!file.exists(), "nothing is saved until the user opts in");
        let _ = f.update(Message::Port(Action::RememberTool(true)));
        assert_eq!(remember::load(&file).tool, Some("claude"));
        let _ = f.update(Message::Port(Action::Agent("codex")));
        f.trusted = true;
        let _ = f.update(Message::Port(Action::Adapter("x".into())));
        let _ = f.update(Message::Port(Action::Agent("custom")));
        let _ = f.update(Message::Port(Action::Adapter(
            "./my-adapter --key=secret".into(),
        )));
        let text = fs::read_to_string(&file).unwrap();
        assert!(!text.contains("secret") && !text.contains("adapter") && !text.contains("trusted"));
        assert_eq!(remember::load(&file).tool, Some("codex"));
        let again = fresh().restore_tool();
        assert!(
            (again.remember_tool, again.agent.as_str(), again.trusted) == (true, "codex", false)
        );
        let _ = f.update(Message::Port(Action::RememberTool(false)));
        let off = fresh().restore_tool();
        assert!(!off.remember_tool && off.agent.is_empty());
    }
    #[test]
    fn choosing_a_folder_keeps_the_remembered_tool_and_setting() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("tool.json");
        let mut f = Form {
            tool_file: Some(file.clone()),
            ..Default::default()
        };
        let _ = f.update(Message::Port(Action::Agent("deepseek")));
        let _ = f.update(Message::Port(Action::RememberTool(true)));
        f.trusted = true;
        let _ = f.update(Message::Port(Action::Folder(Some(PathBuf::from("demo")))));
        assert!(f.deepseek && f.remember_tool && !f.trusted && f.tool_file.is_some());
        let _ = f.update(Message::Port(Action::RememberTool(false)));
        assert!(
            !remember::load(&file).remember,
            "turning it off still reaches the file"
        );
        // Without the setting a new folder starts from Task only, as before.
        let _ = f.update(Message::Port(Action::Folder(Some(PathBuf::from("demo2")))));
        assert!(!f.deepseek && f.agent.is_empty());
    }
    #[test]
    fn the_opt_in_is_saved_with_a_local_adapter_and_failures_are_flagged() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("tool.json");
        let mut f = Form {
            tool_file: Some(file.clone()),
            ..Default::default()
        };
        let _ = f.update(Message::Port(Action::Agent("custom")));
        let _ = f.update(Message::Port(Action::Adapter("./mine --key=k".into())));
        let _ = f.update(Message::Port(Action::RememberTool(true)));
        assert_eq!(
            remember::load(&file),
            remember::Saved {
                remember: true,
                tool: None
            }
        );
        assert!(!fs::read_to_string(&file).unwrap().contains("mine"));
        // A settings path whose parent is a file cannot be written.
        let blocked = tmp.path().join("plain");
        fs::write(&blocked, "x").unwrap();
        f.tool_file = Some(blocked.join("tool.json"));
        let _ = f.update(Message::Port(Action::Agent("claude")));
        assert!(f.tool_unsaved);
        f.tool_file = Some(file);
        let _ = f.update(Message::Port(Action::Agent("codex")));
        assert!(!f.tool_unsaved);
    }
    #[test]
    fn a_saved_tool_that_is_gone_falls_back_with_a_note() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("tool.json");
        remember::save(&file, true, Some("opencode")).unwrap();
        let f = Form {
            tool_file: Some(file),
            found: vec![("claude", PathBuf::from("claude"))],
            ..Default::default()
        }
        .restore_tool();
        assert!(f.agent.is_empty() && !f.deepseek && !f.custom);
        assert!(f.tool_note.contains("opencode"));
    }
    #[test]
    fn result_actions_stay_reachable_with_large_text_in_a_small_window() {
        let run = tempfile::tempdir().unwrap();
        let settings = iced::Settings {
            fonts: vec![
                include_bytes!("../assets/fonts/MonaSans.ttf")
                    .as_slice()
                    .into(),
                include_bytes!("../assets/fonts/RustifySans.ttf")
                    .as_slice()
                    .into(),
                include_bytes!("../assets/fonts/PlexMono.ttf")
                    .as_slice()
                    .into(),
            ],
            default_font: Font::with_name("Mona Sans"),
            ..Default::default()
        };
        // 24 px is 150% of the default 16 px; 1060 x 720 is the smallest window.
        for size in [16, 24] {
            let mut form = Form {
                display: Display {
                    size,
                    ..Display::default()
                },
                scope: Scope::Cli,
                source: Some(PathBuf::from(
                    "/home/someone/projects/a-rather-long-project-name/with/nested/folders",
                )),
                workload: "python3 a_long_entry_point_name.py --with --several --arguments".into(),
                ..Default::default()
            };
            let _ = form.update(Message::Port(Action::Finished(
                "App replay incomplete\n4 of 12 matched. Review report.json before using this port.\nFirst mismatch: a-case-with-a-long-name, stdout, line 1, column 1\nExpected: Hello, a fairly long expected line of output that keeps going\nActual: hello, a fairly long actual line of output that keeps going\nInput: secret".to_string().into(),
                Some(run.path().to_path_buf()),
            )));
            for label in [
                "Copy report",
                "Copy summary",
                "Open run folder",
                "Confirm that you trust this project to run.",
            ] {
                let mut ui = iced_test::simulator::Simulator::with_size(
                    settings.clone(),
                    iced::Size::new(1060., 720.),
                    form.view(),
                );
                assert!(
                    ui.click(label).is_ok(),
                    "{label} is not reachable at {size}px"
                );
            }
        }
    }
    #[test]
    fn shortcuts_switch_pages_and_run() {
        use iced::keyboard::{Key, key::Named};
        let page = |c: &str| match shortcut(&Key::Character(c.into())) {
            Some(Action::Page(p)) => Some(p),
            _ => None,
        };
        assert_eq!(page("1"), Some(Page::Port));
        assert_eq!(page("2"), Some(Page::Runs));
        assert_eq!(page("3"), Some(Page::Tools));
        assert_eq!(page(","), Some(Page::Settings));
        assert_eq!(page("5"), Some(Page::Assess));
        assert!(matches!(
            shortcut(&Key::Named(Named::Enter)),
            Some(Action::Run)
        ));
        assert!(shortcut(&Key::Character("x".into())).is_none());
        let mut f = Form::default();
        let _ = f.update(Message::Port(Action::Run));
        assert!(!f.busy);
    }
    fn lum(c: Color) -> f32 {
        let f = |v: f32| {
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    }
    fn ratio(a: Color, b: Color) -> f32 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }
    fn flat(background: Option<iced::Background>) -> Color {
        match background {
            Some(iced::Background::Color(c)) => c,
            _ => panic!("expected a flat background"),
        }
    }
    #[test]
    fn text_meets_wcag_aa_on_every_surface() {
        use iced::widget::text_input::Status as Field;
        for appearance in [Appearance::Dark, Appearance::Light] {
            let display = Display {
                appearance,
                ..Default::default()
            };
            let t = theme(display);
            let c = display.colors();
            let side = c.sidebar;
            let active = c.selected;
            let busy = c.busy;
            let input = field(&t, Field::Active);
            let input_bg = flat(Some(input.background));
            let mut text = vec![
                ("c.muted on panel", c.muted, c.panel),
                ("c.muted on ink", c.muted, c.bg),
                ("c.muted on sidebar", c.muted, side),
                ("c.hint on sidebar", c.hint, side),
                ("c.hint on panel", c.hint, c.panel),
                ("c.text on panel", c.text, c.panel),
                ("c.text on busy bar", c.text, busy),
                ("c.accent on panel", c.accent, c.panel),
                ("c.accent on ink", c.accent, c.bg),
                ("c.accent on selected row", c.accent, active),
                ("c.bg on c.accent button", c.bg, c.accent),
                ("c.success on ink", c.success, c.bg),
                ("red on ink", c.error, c.bg),
                ("field value", input.value, input_bg),
                ("field placeholder", input.placeholder, input_bg),
            ];
            for status in [Field::Focused { is_hovered: false }, Field::Hovered] {
                let s = field(&t, status);
                text.push((
                    "field placeholder (state)",
                    s.placeholder,
                    flat(Some(s.background)),
                ));
            }
            for (name, fg, bg) in text {
                let r = ratio(fg, bg);
                assert!(r >= 4.5, "{name}: {r:.2}:1 is under 4.5:1");
            }
        }
    }
    #[test]
    fn disabled_controls_stay_readable_but_distinct() {
        use iced::widget::text_input::Status as Field;
        for appearance in [Appearance::Dark, Appearance::Light] {
            let display = Display {
                appearance,
                ..Default::default()
            };
            let t = theme(display);
            let on = field(&t, Field::Active);
            let off = field(&t, Field::Disabled);
            let bg = flat(Some(off.background));
            assert!(ratio(off.placeholder, bg) >= 3.0);
            assert!(ratio(off.value, bg) >= 4.5);
            assert_ne!(off.placeholder, on.placeholder);
            assert!(ratio(off.placeholder, bg) < ratio(on.placeholder, bg));
            for primary in [true, false] {
                let enabled = key(false, primary)(&t, button::Status::Active);
                let disabled = key(false, primary)(&t, button::Status::Disabled);
                let (fg, bg) = (disabled.text_color, flat(disabled.background));
                assert!(ratio(fg, bg) >= 3.0, "primary={primary}");
                assert_ne!(fg, enabled.text_color, "primary={primary}");
                assert!(
                    bg != flat(enabled.background) || disabled.border.color != enabled.border.color,
                    "primary={primary}"
                );
            }
        }
    }
    #[test]
    fn running_bar_holds_still_when_motion_is_reduced() {
        let at = |s: u64| std::time::Duration::from_millis(s);
        let moving: std::collections::HashSet<u16> =
            (0..40).map(|i| bar_phase(at(i * 100), false)).collect();
        assert!(moving.len() > 10, "the normal bar should sweep");
        let still: std::collections::HashSet<u16> =
            (0..40).map(|i| bar_phase(at(i * 100), true)).collect();
        assert_eq!(still.len(), 1);
    }
    #[test]
    fn reduced_motion_can_be_forced_either_way() {
        // Only this test touches the variable.
        unsafe { std::env::set_var("RUSTIFY_REDUCE_MOTION", "1") };
        assert!(reduce_motion());
        unsafe { std::env::set_var("RUSTIFY_REDUCE_MOTION", "0") };
        assert!(!reduce_motion());
        unsafe { std::env::remove_var("RUSTIFY_REDUCE_MOTION") };
    }
    #[cfg(unix)]
    #[test]
    fn stop_ends_a_running_step() {
        let _guard = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
        let started = std::time::Instant::now();
        let worker = std::thread::spawn(|| run_tracked(process("sleep").arg("30")));
        while RUNNING.lock().unwrap().is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        stop_all();
        let result = worker.join().unwrap();
        STOP.store(false, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(result.unwrap_err().to_string(), STOPPED);
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }
    #[test]
    fn panes_resize_within_limits_and_reset() {
        let mut f = Form {
            window_w: 1600.,
            ..Default::default()
        };
        for a in [
            Action::Drag(Some(Split::Sidebar)),
            Action::DragTo(20.),
            Action::Drag(None),
        ] {
            let _ = f.update(Message::Port(a));
        }
        assert_eq!(f.sidebar_width(), 190.);
        assert!(f.drag.is_none());
        for a in [Action::Drag(Some(Split::Report)), Action::DragTo(1100.)] {
            let _ = f.update(Message::Port(a));
        }
        assert_eq!(f.report_w, 474.);
        let _ = f.update(Message::Port(Action::DragTo(1590.)));
        assert_eq!(f.report_w, 320.);
        let _ = f.update(Message::Port(Action::DragTo(200.)));
        assert_eq!(f.report_w, f.report_max());
        assert!(f.report_max() < 1600. - 190. - 600.);
        let _ = f.update(Message::Port(Action::ResetSplit(Split::Report)));
        assert_eq!(f.report_width(), Length::FillPortion(2));
        let _ = f.update(Message::Port(Action::ToggleSidebar));
        assert!(f.sidebar_hidden);
    }
    #[test]
    fn runs_list_saved_results_newest_first() {
        let dest = tempfile::tempdir().unwrap();
        let old = dest.path().join("port-old");
        let new = dest.path().join("port-new");
        fs::create_dir(&old).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::create_dir(&new).unwrap();
        fs::create_dir(dest.path().join("not-a-run")).unwrap();
        let form = Form {
            source: Some(PathBuf::from("/code/score-app")),
            workload: "python3 main.py".into(),
            agent: "claude".into(),
            ..Default::default()
        };
        save_run(
            &kept(&new),
            &form,
            &Report {
                text: "Matched and switched on in the copy\nInput: secret\n3/3 cases matched"
                    .into(),
                facts: Some(Facts {
                    stage: "on".into(),
                    matched: Some(3),
                    cases: Some(3),
                    ..Default::default()
                }),
            },
        )
        .unwrap();
        let saved = fs::read_to_string(new.join("rustify-run.json")).unwrap();
        assert!(!saved.contains("secret"));
        let runs = load_runs(dest.path());
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].dir, new);
        assert_eq!(runs[0].headline, "Matched and switched on in the copy");
        assert_eq!(runs[0].verdict, Some(true));
        assert_eq!(runs[0].project, "score-app");
        assert_eq!(runs[0].tool, "claude");
        assert_eq!(runs[1].headline, "Result not saved");
        assert_eq!(runs[1].verdict, None);
        let now = std::time::SystemTime::now();
        let ago = |s| now - std::time::Duration::from_secs(s);
        assert_eq!(age(ago(5), now), "just now");
        assert_eq!(age(ago(7200), now), "2 h ago");
        assert_eq!(age(ago(3 * 86400), now), "3 days ago");
    }
    #[cfg(unix)]
    #[test]
    fn adapter_dry_run_uses_a_synthetic_task_in_an_empty_folder() {
        use std::os::unix::fs::PermissionsExt;
        let bin = tempfile::tempdir().unwrap();
        let script = |name: &str, body: &str| {
            let p = bin.path().join(name);
            fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        };
        script(
            "good-adapter",
            "cat > task.txt; ls -A > adapter-check.txt; echo done reading",
        );
        script("bad-adapter", "echo nope >&2; exit 3");
        script(
            "chatty-adapter",
            "cat >/dev/null; head -c 300000 /dev/zero | tr '\\0' x; exit 0",
        );
        script("slow-adapter", "sleep 30");
        script("bg-adapter", "sleep 30 &\nexit 0");
        let old = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![bin.path().to_path_buf()];
        paths.extend(std::env::split_paths(&old));
        // SAFETY: the variable is restored below; other tests only read PATH.
        unsafe { std::env::set_var("PATH", std::env::join_paths(paths).unwrap()) };
        let t = std::time::Duration::from_secs(10);
        let good = adapter_dry_run("good-adapter", t).unwrap();
        let slow = adapter_dry_run("slow-adapter", std::time::Duration::from_millis(300)).unwrap();
        let bad = adapter_dry_run("bad-adapter", t).unwrap();
        let chatty = adapter_dry_run("chatty-adapter", t).unwrap();
        let bg_start = std::time::Instant::now();
        let bg = adapter_dry_run("bg-adapter", std::time::Duration::from_secs(2)).unwrap();
        let bg_elapsed = bg_start.elapsed();
        unsafe { std::env::set_var("PATH", old) };
        assert!(
            good.starts_with("Adapter test passed: good-adapter exited with status 0"),
            "{good}"
        );
        assert!(good.contains("accepted the whole task"));
        assert!(good.contains("Files it wrote in the test folder: adapter-check.txt, task.txt."));
        assert!(good.contains("Output: done reading"));
        assert!(
            bad.starts_with("Adapter test failed: bad-adapter exited with status 3"),
            "{bad}"
        );
        assert!(bad.contains("Errors: nope"));
        assert!(chatty.starts_with("Adapter test passed"), "{chatty}");
        assert!(
            slow.contains("did not finish within 0s and was stopped"),
            "{slow}"
        );
        assert!(
            bg.starts_with("Adapter test passed: bg-adapter exited with status 0"),
            "{bg}"
        );
        assert!(
            bg_elapsed < std::time::Duration::from_secs(5),
            "background descendant held pipes open for {bg_elapsed:?}"
        );
        assert!(adapter_dry_run("claude", t).is_err());
        assert!(adapter_dry_run("x --flag", t).is_err());
    }

    #[test]
    fn announce_command_terminates_options_before_message_text() {
        let cmd = announce_command("-e 'do shell script \"id\"'");
        #[cfg(not(windows))]
        {
            let (_program, args) = cmd.expect("unix announce command");
            let sep = args
                .iter()
                .position(|a| a == "--")
                .expect("expected -- option terminator");
            let msg = args
                .iter()
                .position(|a| a == "-e 'do shell script \"id\"'")
                .expect("expected message arg");
            assert!(sep < msg, "-- must precede message text: {args:?}");
        }
        #[cfg(windows)]
        assert!(cmd.is_none());
    }
    #[test]
    #[ignore = "needs RUST_ANYTHING_BIN"]
    fn a_project_under_turkish_and_emoji_paths_records_replays_and_reopens() {
        let _guard = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("Çalışma Ğüşöç 🦀").join("İş projesi");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("ana.py"),
            "import sys\nprint('merhaba', *sys.argv[1:])\n",
        )
        .unwrap();
        fs::write(
            src.join("örnekler.jsonl"),
            "{\"name\":\"şehir\",\"args\":[\"İstanbul\", \"🦀\"]}\n",
        )
        .unwrap();
        for args in [
            &["init", "-q"][..],
            &["add", "."],
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "-qm",
                "ilk",
            ],
        ] {
            assert!(
                process("git")
                    .current_dir(&src)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let tool = PathBuf::from(std::env::var_os("RUST_ANYTHING_BIN").unwrap());
        let runs = tmp.path().join("Çıktılar 🦀");
        fs::create_dir(&runs).unwrap();
        let form = Form {
            scope: Scope::Cli,
            trusted: true,
            workload: "python3 ana.py".into(),
            inputs: "örnekler.jsonl".into(),
            source: Some(src.clone()),
            ..Default::default()
        };
        // Task only: records the cases and replays the original against them.
        let mut saved = None;
        let report = form.launch_kept(&runs, &tool, &mut saved).unwrap();
        assert!(report.text.starts_with("Task prepared"), "{}", report.text);
        let run = fs::read_dir(&runs).unwrap().next().unwrap().unwrap().path();
        assert!(run.join("baseline.json").is_file());
        // The pinned engine keeps only ASCII in case file names ("şehir" becomes "ehir"),
        // while the arguments themselves are stored unchanged.
        let case = fs::read_to_string(run.join("source/rust/app-cases/ehir.toml")).unwrap();
        assert!(case.contains("İstanbul") && case.contains("🦀"), "{case}");
        save_run(&saved.unwrap(), &form, &report).unwrap();
        let listed = load_runs(&runs);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].project, "İş projesi");
        assert_eq!(listed[0].headline, "Task prepared. No port checked yet.");
        let (_, args) = reveal_plan(Some(&run)).unwrap();
        assert_eq!(args, vec![run.clone().into_os_string()]);
    }
    #[test]
    fn the_result_view_moves_through_every_failure_with_inputs_hidden() {
        let run = tempfile::tempdir().unwrap();
        fs::write(
            run.path().join("report.json"),
            r#"{"failures":[
                {"case":"one","args":["a"],"problems":[{"field":"stdout","detail":"- A\n+ a\n"}]},
                {"case":"two","args":["private"],"problems":[{"field":"exit_code","detail":"- 2\n+ 0\n"}]}]}"#,
        )
        .unwrap();
        let mut f = Form::default();
        let report = "App replay incomplete\n0 of 2 matched. Review report.json before using this port.\nFirst mismatch: one, stdout\nExpected: A\nActual: a\nInput: a";
        let _ = f.update(Message::Port(Action::Finished(
            format!("{report}\nGit submodules left empty: lib").into(),
            Some(run.path().to_path_buf()),
        )));
        assert_eq!(f.failures.len(), 2);
        assert!(f.copy_text().contains("Mismatch 1 of 2: one, stdout"));
        let _ = f.update(Message::Port(Action::Input));
        let _ = f.update(Message::Port(Action::Failure(1)));
        assert!(!f.show_input);
        let text = f.copy_text();
        assert!(text.starts_with("App replay incomplete\n0 of 2 matched."));
        assert!(text.contains("Mismatch 2 of 2: two, exit_code\nExpected: 2\nActual: 0"));
        assert!(!text.contains("private") && !text.contains("one, stdout"));
        assert!(text.ends_with("Git submodules left empty: lib"), "{text}");
        let _ = f.update(Message::Port(Action::Failure(9)));
        assert_eq!(f.failure, 1);
        let _ = f.update(Message::Port(Action::Finished(
            "Recorded cases matched".to_string().into(),
            Some(run.path().to_path_buf()),
        )));
        assert!(f.failures.is_empty());
    }
    #[test]
    fn announcements_name_only_the_outcome() {
        let matched = Report {
            text: "Recorded cases matched\n3/3 cases matched\nRun folder: /home/me/secret".into(),
            facts: Some(Facts {
                stage: "app_matched".into(),
                matched: Some(3),
                cases: Some(3),
                ..Default::default()
            }),
        };
        assert_eq!(
            announcement(&matched).as_deref(),
            Some("Rustify run finished: Recorded cases matched")
        );
        let plain = |text: &str| announcement(&text.to_string().into());
        assert_eq!(
            plain("App replay incomplete\nFirst mismatch: a\nInput: private").unwrap(),
            "Rustify run finished without a matching port: App replay incomplete"
        );
        let mut unconfirmed = matched;
        unconfirmed.facts.as_mut().unwrap().matched = Some(2);
        assert_eq!(
            announcement(&unconfirmed).unwrap(),
            "Rustify run finished without a matching port: No confirmed match"
        );
        let odd = plain("Could not start Rust Anything. /home/me/bin missing").unwrap();
        assert!(!odd.contains("/home") && odd.contains("error"));
        let none = plain(evidence::NO_RESULT).unwrap();
        assert!(none.starts_with("Rustify run finished without a matching port: No result."));
        assert_eq!(plain(&format!("{STOPPED}\nYou stopped this run.")), None);
    }
    #[test]
    fn the_timeline_records_each_stage_and_marks_the_unfinished_one() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let mut t = Timeline::default();
        t.enter(0, t0);
        t.enter(1, t0 + Duration::from_secs(2));
        t.enter(1, t0 + Duration::from_secs(3));
        t.enter(2, t0 + Duration::from_secs(5));
        t.enter(3, t0 + Duration::from_secs(9));
        let mut failed = t.clone();
        failed.finish(false, t0 + Duration::from_secs(95));
        assert_eq!(
            failed.line(true, false).unwrap(),
            "Stage times: Clone project 2s · Map the app 3s · Save inputs 4s · Write Rust 1m 26s (did not finish)"
        );
        t.finish(true, t0 + Duration::from_secs(10));
        let line = t.line(true, true).unwrap();
        assert!(line.ends_with("Write TASK.md 1s"), "{line}");
        assert!(!line.contains("faster") && !line.contains("did not finish"));
        assert_eq!(Timeline::default().line(true, false), None);
        assert_eq!(
            busy_stage("Recording original behavior…\n12 cases"),
            Some(2)
        );
        assert_eq!(span(Duration::from_secs(3725)), "1h 2m");
    }
    #[test]
    fn a_failed_run_can_be_retried_with_its_settings_and_no_approval() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("my app");
        fs::create_dir(&project).unwrap();
        fs::write(project.join("main.py"), "print(1)\n").unwrap();
        let git = |args: &[&str]| {
            assert!(
                process("git")
                    .current_dir(&project)
                    .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            )
        };
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&["commit", "-qm", "one"]);
        let runs = tmp.path().join("runs");
        let run = runs.join("port-a");
        fs::create_dir_all(&run).unwrap();
        let form = Form {
            source: Some(project.clone()),
            scope: Scope::Cli,
            workload: "python3 main.py".into(),
            inputs: "cases.jsonl".into(),
            json_by_value: true,
            single_attempt: true,
            timeout: "12".into(),
            subdir: "packages/api".into(),
            agent: "codex".into(),
            trusted: true,
            ..Default::default()
        };
        let saved_run = Kept {
            dir: run.clone(),
            commit: head_commit(&project).unwrap(),
        };
        let report = "Recorded cases differ\nInput: secret".to_string().into();
        save_run(&saved_run, &form, &report).unwrap();
        let saved = fs::read_to_string(run.join("rustify-run.json")).unwrap();
        assert!(!saved.contains("secret") && !saved.contains("trusted"));
        let entry = &load_runs(&runs)[0];
        assert!(entry.retry && entry.verdict == Some(false));

        fs::write(project.join("main.py"), "print(2)\n").unwrap();
        git(&["commit", "-qam", "two"]);
        let mut next = Form {
            found: vec![("codex", PathBuf::from("/bin/codex"))],
            workload: "something else".into(),
            ..Default::default()
        };
        let _ = next.update(Message::Port(Action::Retry(run.clone())));
        assert_eq!(next.source.as_deref(), Some(project.as_path()));
        assert_eq!(next.scope, Scope::Cli);
        assert_eq!(next.workload, "python3 main.py");
        assert_eq!(next.inputs, "cases.jsonl");
        assert!(next.json_by_value && next.single_attempt);
        assert_eq!(next.timeout, "12");
        assert_eq!(next.subdir, "packages/api");
        assert_eq!(next.agent, "codex");
        assert!(!next.trusted);
        assert!(next.note.contains("has moved from commit"), "{}", next.note);

        let mut gone = Form::default();
        let _ = gone.update(Message::Port(Action::Retry(run.clone())));
        assert!(gone.note.contains("no longer installed"), "{}", gone.note);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while let Err(e) = fs::remove_dir_all(&project) {
            assert!(std::time::Instant::now() < deadline, "{e}");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let mut missing = Form::default();
        let _ = missing.update(Message::Port(Action::Retry(run)));
        assert_eq!(
            missing.note,
            "The project folder of this run no longer exists."
        );
        assert!(missing.source.is_none());
    }
    #[test]
    fn new_runs_go_to_a_checked_folder_and_old_ones_stay() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("big disk");
        fs::create_dir(&home).unwrap();
        fs::create_dir(home.join("port-old")).unwrap();
        let mut f = Form::default();
        let _ = f.update(Message::Port(Action::RunsHome(Some(home.clone()))));
        assert_eq!(f.runs_home.as_deref(), Some(home.as_path()));
        assert_eq!(f.runs_root().as_deref(), Some(home.as_path()));
        assert_eq!(f.runs.len(), 1);
        assert!(f.runs_note.contains("Existing runs stay where they are."));
        assert_eq!(fs::read_dir(&home).unwrap().count(), 1);

        let _ = f.update(Message::Port(Action::RunsHome(Some(
            tmp.path().join("missing"),
        ))));
        assert_eq!(f.runs_home.as_deref(), Some(home.as_path()));
        assert!(f.runs_note.contains("no longer exists"));

        #[cfg(unix)]
        if !nix_root() {
            use std::os::unix::fs::PermissionsExt;
            let locked = tmp.path().join("read only");
            fs::create_dir(&locked).unwrap();
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
            assert!(
                usable_runs_home(&locked)
                    .unwrap_err()
                    .contains("cannot write")
            );
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        }

        let _ = f.update(Message::Port(Action::Folder(Some(
            tmp.path().to_path_buf(),
        ))));
        assert_eq!(f.runs_home.as_deref(), Some(home.as_path()));
        let _ = f.update(Message::Port(Action::DefaultRunsHome));
        assert!(f.runs_home.is_none());
        assert_eq!(f.runs_root(), ports_dir());
        assert!(home.join("port-old").is_dir());
    }

    #[cfg(unix)]
    fn nix_root() -> bool {
        // Permission bits do not stop root, so the read-only case cannot be checked there.
        process("id")
            .arg("-u")
            .output()
            .is_ok_and(|o| o.stdout.starts_with(b"0\n"))
    }
    #[test]
    fn only_inactive_managed_run_folders_can_be_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ports");
        let run = root.join("port-abc");
        fs::create_dir_all(run.join("work/target")).unwrap();
        fs::write(run.join("work/target/big.bin"), vec![0u8; 3000]).unwrap();
        fs::write(run.join("run.log"), "log").unwrap();
        fs::create_dir_all(run.join("source/.git")).unwrap();
        fs::write(run.join("source/.git/HEAD"), "").unwrap();
        let own_project = root.join("port-forwarder");
        fs::create_dir_all(own_project.join("src")).unwrap();
        fs::write(own_project.join("run.log"), "mine").unwrap();
        let elsewhere = tmp.path().join("my project");
        fs::create_dir(&elsewhere).unwrap();
        fs::write(elsewhere.join("keep.txt"), vec![1u8; 500]).unwrap();
        let unrelated = root.join("notes");
        fs::create_dir(&unrelated).unwrap();
        let outside_named = tmp.path().join("port-outside");
        fs::create_dir(&outside_named).unwrap();

        #[cfg(unix)]
        {
            let link = root.join("port-link");
            std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
            std::os::unix::fs::symlink(&elsewhere, run.join("work/linked")).unwrap();
            assert!(removable_run(Some(&root), &link, false).is_err());
        }
        assert_eq!(
            dir_size(&run),
            3003 + if cfg!(unix) {
                elsewhere.as_os_str().len() as u64
            } else {
                0
            }
        );
        assert_eq!(bytes(3 * 1024 * 1024), "3 MB");
        assert!(removable_run(Some(&root), &unrelated, false).is_err());
        assert!(remove_run(Some(&root), &own_project, false).is_err());
        assert!(own_project.is_dir());
        assert!(removable_run(Some(&root), &outside_named, false).is_err());
        assert!(
            removable_run(Some(&root), &run, true)
                .unwrap_err()
                .contains("active run")
        );
        assert!(removable_run(None, &run, false).is_err());
        assert_eq!(removable_run(Some(&root), &run, false), Ok(()));

        let mut f = Form::default();
        let _ = f.update(Message::Port(Action::AskRemove(Some(run.clone()))));
        assert_eq!(f.confirm_remove.as_ref(), Some(&run));
        let _ = f.update(Message::Port(Action::AskRemove(None)));
        assert!(f.confirm_remove.is_none() && run.is_dir());
        // The form only deletes inside its own runs folder, so a fixture elsewhere stays.
        let _ = f.update(Message::Port(Action::Remove(run.clone())));
        assert!(run.is_dir());
        assert!(f.note.contains("inside the runs folder") || f.note.contains("No runs folder"));
        assert_eq!(remove_run(Some(&root), &run, false), Ok(()));
        assert!(!run.exists() && unrelated.is_dir());
        assert!(elsewhere.join("keep.txt").is_file());
        assert!(
            remove_run(Some(&root), &run, false)
                .unwrap_err()
                .contains("no longer exists")
        );
    }
    #[test]
    fn a_recheck_needs_confirmation_and_a_built_app() {
        let run = tempfile::tempdir().unwrap();
        assert!(whole::latest_build(run.path()).is_none());
        fs::create_dir_all(run.path().join("replay-1/rust/app-cases")).unwrap();
        fs::write(
            run.path()
                .join("replay-1/rust/app-cases/rust-anything.json"),
            "{}",
        )
        .unwrap();
        assert!(whole::latest_build(run.path()).is_none());
        fs::write(
            run.path()
                .join("replay-1")
                .join(format!("rustify-app{}", std::env::consts::EXE_SUFFIX)),
            "",
        )
        .unwrap();
        assert_eq!(whole::latest_build(run.path()).unwrap().0, 1);
        let mut f = Form::default();
        let _ = f.update(Message::Port(Action::AskRecheck(Some(
            run.path().to_path_buf(),
        ))));
        assert_eq!(f.confirm_recheck.as_deref(), Some(run.path()));
        let _ = f.update(Message::Port(Action::AskRecheck(None)));
        assert!(f.confirm_recheck.is_none() && !f.rechecking);
        let _ = f.update(Message::Port(Action::Rechecked(Err("x".into()))));
        assert_eq!(f.note, "Replay failed. x");
    }
    #[test]
    fn closing_asks_only_during_a_run_and_waits_for_cleanup() {
        let mut f = Form::default();
        let _ = f.update(Message::Port(Action::CloseRequested));
        assert!(!f.close_prompt && !f.closing);

        f.busy = true;
        let _ = f.update(Message::Port(Action::CloseRequested));
        assert!(f.close_prompt);
        let _ = f.update(Message::Port(Action::StayOpen));
        assert!(!f.close_prompt && !f.closing && !f.stopping && f.busy);

        let _ = f.update(Message::Port(Action::CloseRequested));
        // Stop was already sent, so this test starts no global stop that other tests share.
        f.stopping = true;
        let _ = f.update(Message::Port(Action::StopAndClose));
        assert!(f.closing && f.stopping && f.busy && !f.close_prompt);
        let _ = f.update(Message::Port(Action::Finished(
            "Stopped.".to_string().into(),
            None,
        )));
        assert!(!f.busy && f.closing);
    }
    #[test]
    fn source_and_port_views_read_only_files_inside_the_run() {
        let run = tempfile::tempdir().unwrap();
        let r = run.path();
        fs::create_dir_all(r.join("source/lib dir")).unwrap();
        fs::create_dir_all(r.join("work/rust-port/src")).unwrap();
        fs::write(r.join("source/lib dir/main app.py"), "print('hi')\n").unwrap();
        let long = "x".repeat(5000);
        fs::write(
            r.join("work/rust-port/src/main.rs"),
            format!("fn main() {{}}\n// {long}\n"),
        )
        .unwrap();
        let (src, port) = code_views(r, "python3 -u 'lib dir/main app.py' arg", Scope::Cli, "");
        assert_eq!(src.name, "lib dir/main app.py");
        assert_eq!(src.text.unwrap(), "print('hi')");
        let port_text = port.text.unwrap();
        assert!(port_text.starts_with("fn main() {}\n// xxx"));
        assert!(port_text.ends_with("… (line shortened)"));
        assert!(port_text.len() < 600);

        fs::remove_file(r.join("work/rust-port/src/main.rs")).unwrap();
        let (_, gone) = code_views(r, "python3 'lib dir/main app.py'", Scope::Http, "");
        assert_eq!(gone.text.unwrap_err(), "Not found in the run folder.");
        let (nested, _) = code_views(r, "python3 'main app.py'", Scope::Cli, "lib dir");
        assert_eq!(nested.text.unwrap(), "print('hi')");
        let (none, _) = code_views(r, "go run .", Scope::Cli, "");
        assert!(none.text.is_err());

        let big = "a\n".repeat(CODE_LIMIT);
        fs::write(r.join("source/big.py"), &big).unwrap();
        let view = CodeView::read(r, &r.join("source/big.py"), "big.py");
        assert!(
            view.text
                .unwrap()
                .ends_with("Only the first 200 KB are shown.")
        );
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("secret.py"), "x").unwrap();
        assert!(
            CodeView::read(r, &outside.path().join("secret.py"), "secret.py")
                .text
                .is_err()
        );
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path().join("secret.py"), r.join("source/link.py"))
                .unwrap();
            assert!(
                CodeView::read(r, &r.join("source/link.py"), "link.py")
                    .text
                    .is_err()
            );
        }

        fs::create_dir_all(r.join("source/rust/score-rs/src")).unwrap();
        fs::write(r.join("source/calc.py"), "def score(s): return 1\n").unwrap();
        fs::write(
            r.join("source/rust/score-rs/src/port.rs"),
            "pub fn score() {}\n",
        )
        .unwrap();
        fs::write(
            r.join("report.json"),
            serde_json::json!({"stage": "done", "pick": {"file": "calc.py"}, "crate_dir": r.join("source/rust/score-rs")}).to_string(),
        )
        .unwrap();
        let (src, port) = code_views(r, "python3 main.py", Scope::Function, "");
        assert_eq!(src.name, "calc.py");
        assert_eq!(port.name, "rust/score-rs/src/port.rs");
        assert_eq!(port.text.unwrap(), "pub fn score() {}");
    }
    #[test]
    fn the_port_form_works_from_the_keyboard_with_explicit_approval() {
        let tmp = tempfile::tempdir().unwrap();
        let mut f = Form {
            found: vec![("codex", PathBuf::from("/bin/codex"))],
            source: Some(tmp.path().to_path_buf()),
            workload: "python3 main.py".into(),
            ..Default::default()
        };
        let order = f.focus_order();
        assert_eq!(order.first(), Some(&Focus::Folder));
        assert_eq!(&order[order.len() - 2..], &[Focus::Trust, Focus::Run]);
        let _ = f.update(Message::Port(Action::FocusMove(false)));
        assert_eq!(f.kbd, Some(Focus::Run));
        let _ = f.update(Message::Port(Action::FocusMove(true)));
        assert_eq!(f.kbd, Some(Focus::Folder));
        for _ in 0..2 {
            let _ = f.update(Message::Port(Action::FocusMove(true)));
        }
        assert_eq!(f.kbd, Some(Focus::Scope(Scope::Cli)));
        let _ = f.update(Message::Port(Action::Activate));
        assert_eq!(f.scope, Scope::Cli);
        while f.kbd != Some(Focus::Agent("codex")) {
            let _ = f.update(Message::Port(Action::FocusMove(true)));
        }
        let _ = f.update(Message::Port(Action::Activate));
        assert_eq!(f.agent, "codex");
        // Moving through Trust and Run approves and starts nothing.
        while f.kbd != Some(Focus::Run) {
            let _ = f.update(Message::Port(Action::FocusMove(true)));
        }
        assert!(!f.trusted && !f.busy);
        let _ = f.update(Message::Port(Action::Activate));
        assert!(!f.busy, "Run without approval does nothing");
        let _ = f.update(Message::Port(Action::FocusMove(false)));
        assert_eq!(f.kbd, Some(Focus::Trust));
        let _ = f.update(Message::Port(Action::Activate));
        assert!(f.trusted);
        let _ = f.update(Message::Port(Action::ClearFocus));
        assert!(f.kbd.is_none());
        f.page = Page::Runs;
        assert!(f.focus_order().is_empty());
    }
    #[test]
    fn which_finds_npm_launchers() {
        let bin = tempfile::tempdir().unwrap();
        let path = std::env::join_paths([bin.path()]).unwrap();
        let launcher = if cfg!(windows) {
            "claude.cmd"
        } else {
            "claude"
        };
        fs::write(bin.path().join(launcher), "").unwrap();
        assert_eq!(which_in("claude", &path), Some(bin.path().join(launcher)));
        assert_eq!(which_in("codex", &path), None);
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
    fn only_building_runs_need_a_toolchain() {
        let mut f = Form::default();
        assert!(!f.compiles());
        f.agent = "claude".into();
        assert!(f.compiles());
        f.agent.clear();
        f.custom = true;
        assert!(f.compiles());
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
            ..Display::default()
        };
        let mut f = Form {
            display,
            scope: Scope::Cli,
            json_by_value: true,
            calm: true,
            ..Default::default()
        };
        for a in [
            Action::Page(Page::Settings),
            Action::Pipeline(false),
            Action::Log(false),
            Action::Page(Page::Tools),
            Action::Folder(Some(PathBuf::from("demo"))),
        ] {
            let _ = f.update(Message::Port(a));
        }
        assert_eq!(f.display, display);
        assert!(f.calm);
        assert!(!f.json_by_value);
        assert!(f.page == Page::Port && f.hide_pipeline && f.hide_log && !f.trusted);
    }
    #[test]
    fn choosing_a_folder_reads_git_in_the_background_and_ignores_a_stale_answer() {
        let mut f = Form {
            trusted: true,
            ..Default::default()
        };
        let _ = f.update(Message::Port(Action::Folder(Some(PathBuf::from("b")))));
        f.trusted = true;
        f.workload = "python3 app.py".into();
        assert!(f.snapshot_pending && f.snapshot.is_empty());
        let _ = f.update(Message::Port(Action::Run));
        assert!(!f.busy);
        let _ = f.update(Message::Port(Action::Snapshot(Ok((
            PathBuf::from("a"),
            "old folder".into(),
        )))));
        assert!(f.snapshot_pending && f.snapshot.is_empty());
        let _ = f.update(Message::Port(Action::Snapshot(Ok((
            PathBuf::from("b"),
            "Commit a642a6e, no uncommitted changes".into(),
        )))));
        assert!(!f.snapshot_pending);
        assert_eq!(f.snapshot, "Commit a642a6e, no uncommitted changes");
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
    fn duplicate_cases_stay_out_of_copies_until_shown() {
        let report = "Task prepared. No port verified yet.\n3 cases recorded. Review work/TASK.md and work/RUSTIFY-PLAN.md.\n1 duplicate input omitted. See record.json for details.\nDuplicate: private-alias (words)";
        let mut f = Form {
            result: report.into(),
            ..Default::default()
        };
        assert!(!f.copy_text().contains("private-alias"));
        assert!(!shareable(report, None).contains("private-alias"));
        let _ = f.update(Message::Port(Action::Duplicates));
        assert!(f.copy_text().ends_with("Duplicate: private-alias (words)"));
        assert!(!shareable(report, None).contains("words"));
        let _ = f.update(Message::Port(Action::Finished(
            "done".to_string().into(),
            None,
        )));
        assert!(!f.show_duplicates);
    }
    #[test]
    fn a_cli_without_cases_warns_until_a_file_is_entered() {
        let mut f = Form {
            scope: Scope::Cli,
            ..Default::default()
        };
        assert!(f.coverage_warning().is_some_and(|w| w.contains("one run")));
        let _ = f.update(Message::Port(Action::Function("cases.jsonl".into())));
        assert_eq!(f.coverage_warning(), None);
        let _ = f.update(Message::Port(Action::Function("  ".into())));
        assert!(f.coverage_warning().is_some());
        for scope in [Scope::Http, Scope::Function] {
            let f = Form {
                scope,
                ..Default::default()
            };
            assert_eq!(f.coverage_warning(), None);
        }
    }
    #[test]
    fn a_picked_cases_file_becomes_a_project_relative_path() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("my project");
        fs::create_dir_all(root.join("tests/cases")).unwrap();
        fs::write(root.join("tests/cases/cli.jsonl"), "{}").unwrap();
        fs::write(tmp.path().join("outside.jsonl"), "{}").unwrap();
        assert_eq!(
            case_path(&root, &root.join("tests/cases/cli.jsonl")).as_deref(),
            Ok("tests/cases/cli.jsonl")
        );
        assert!(
            case_path(&root, &tmp.path().join("outside.jsonl"))
                .unwrap_err()
                .contains("outside the project")
        );
        assert!(case_path(&root, &root.join("tests/../../outside.jsonl")).is_err());

        let mut f = Form {
            scope: Scope::Cli,
            inputs: "old.jsonl".into(),
            source: Some(root.clone()),
            ..Default::default()
        };
        let _ = f.update(Message::Port(Action::CasesFile(None)));
        assert_eq!(f.inputs, "old.jsonl");
        let _ = f.update(Message::Port(Action::CasesFile(Some(
            tmp.path().join("outside.jsonl"),
        ))));
        assert_eq!(f.inputs, "old.jsonl");
        assert!(f.cases_note.contains("outside the project"));
        let _ = f.update(Message::Port(Action::CasesFile(Some(
            root.join("tests/cases/cli.jsonl"),
        ))));
        assert_eq!(f.inputs, "tests/cases/cli.jsonl");
        assert!(f.cases_note.is_empty());
    }
    #[test]
    fn starter_cases_are_valid_rows_for_their_mode() {
        let cli = ["args", "stdin", "env", "files", "remove", "name"];
        let http = [
            "method",
            "path",
            "headers",
            "body",
            "body_base64",
            "body_file",
            "name",
        ];
        for (scope, allowed) in [(Scope::Cli, &cli[..]), (Scope::Http, &http[..])] {
            let body = starter_cases(scope).unwrap();
            let mut names = std::collections::HashSet::new();
            for line in body.lines() {
                let row: serde_json::Value = serde_json::from_str(line).unwrap();
                let obj = row.as_object().unwrap();
                assert!(obj.keys().all(|k| allowed.contains(&k.as_str())), "{line}");
                assert!(names.insert(obj["name"].as_str().unwrap().to_string()));
            }
            assert!(names.len() >= 3);
        }
        assert!(starter_cases(Scope::Function).is_none());
    }
    #[test]
    fn a_starter_never_replaces_an_existing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("app");
        fs::create_dir_all(root.join("tests")).unwrap();
        let rel = write_starter(&root, &root.join("tests/cases.jsonl"), Scope::Http).unwrap();
        assert_eq!(rel, "tests/cases.jsonl");
        assert_eq!(
            fs::read_to_string(root.join("tests/cases.jsonl")).unwrap(),
            HTTP_STARTER
        );
        fs::write(root.join("mine.jsonl"), "keep me").unwrap();
        let err = write_starter(&root, &root.join("mine.jsonl"), Scope::Cli).unwrap_err();
        assert!(err.contains("left unchanged"));
        assert_eq!(
            fs::read_to_string(root.join("mine.jsonl")).unwrap(),
            "keep me"
        );
        assert!(
            write_starter(&root, &tmp.path().join("out.jsonl"), Scope::Cli)
                .unwrap_err()
                .contains("inside the project")
        );
        assert!(!tmp.path().join("out.jsonl").exists());

        let mut f = Form {
            scope: Scope::Cli,
            source: Some(root.clone()),
            ..Default::default()
        };
        let _ = f.update(Message::Port(Action::StarterPath(None)));
        assert!(f.inputs.is_empty() && f.starter_note.is_empty());
        let _ = f.update(Message::Port(Action::StarterPath(Some(
            root.join("cli.jsonl"),
        ))));
        assert_eq!(f.inputs, "cli.jsonl");
        assert!(f.starter_note.contains("commit"));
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
        let _ = f.update(Message::Port(Action::Finished(
            "done".to_string().into(),
            None,
        )));
        assert!(!f.show_input);
    }
    #[test]
    fn a_match_keeps_its_color_and_the_summary_counts_what_has_no_case() {
        let data = json!({"schema":"rust-anything/evidence@1","sources":{"cli_cases":3},"entries":[
            {"id":"command:main.py#bye","family":"command","state":"uncovered",
             "note":"no recorded case runs `bye`","candidate":"{\"args\":[\"bye\"]}"}]});
        let found = Uncovered::read(data.to_string().as_bytes(), false, 3);
        let facts = Facts {
            stage: "app_matched".into(),
            matched: Some(3),
            cases: Some(3),
            uncovered: Some(found.clone()),
            ..Default::default()
        };
        assert!(facts.passed());
        let text = format!(
            "Recorded cases matched\n3/3 cases matched\n{}",
            found.summary()
        );
        assert_eq!(
            shareable(&text, Some(&facts)),
            "Recorded cases matched\n3/3 recorded calls matched.\nNo successful recorded case for 1 command."
        );
        let mut f = Form {
            result: text,
            facts: Some(facts),
            ..Default::default()
        };
        assert!(f.copy_text().contains("1 command (bye)"));
        let _ = f.update(Message::Port(Action::Uncovered));
        assert!(f.show_uncovered);
        let _ = f.update(Message::Port(Action::CopyCases));
        assert!(f.flash.contains("Fill in missing values first"));
        let _ = f.update(Message::Port(Action::Finished(
            "done".to_string().into(),
            None,
        )));
        assert!(!f.show_uncovered);
    }
    #[test]
    fn whitespace_marks_stay_hidden_until_toggled() {
        let mut f = Form {
            result: "App replay incomplete\nFirst mismatch: one, stdout\nWhitespace expected: a→b␍\nWhitespace actual: a b␍\nFinal newline: expected present, actual missing\nInput: x".into(),
            ..Default::default()
        };
        assert_eq!(
            f.copy_text(),
            "App replay incomplete\nFirst mismatch: one, stdout"
        );
        let _ = f.update(Message::Port(Action::Whitespace));
        assert!(f.show_whitespace);
        assert!(f.copy_text().contains("Whitespace expected: a→b␍"));
        assert!(f.copy_text().contains("Final newline: expected present"));
        assert!(!f.copy_text().contains("Input: x"));
        let _ = f.update(Message::Port(Action::Finished(
            "done".to_string().into(),
            None,
        )));
        assert!(!f.show_whitespace);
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
        let _ = form.update(Message::Port(Action::Agent("deepseek")));
        assert!(agent_args(&form.agent, form.custom).is_empty());
        let _ = form.update(Message::Port(Action::Agent("")));
        assert!(agent_args(&form.agent, form.custom).is_empty());
        assert_eq!(agent_args("claude", false), ["--agent", "claude"]);
        assert_eq!(agent_args("opencode", false), ["--agent", "opencode run"]);
    }
    #[test]
    fn picker_labels_manual_and_automated_tools() {
        for id in ["", "deepseek"] {
            assert!(tool_kind(id).starts_with("Manual"), "{id}");
        }
        for id in ["claude", "codex", "opencode", "custom"] {
            assert!(tool_kind(id).starts_with("Automated"), "{id}");
        }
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
            let read = |ok| read_run(ok, p, dir.path(), std::time::UNIX_EPOCH);
            let shown = read(true);
            assert_eq!(shown, read(false));
            assert_eq!(shown.facts, None);
            let shown = shown.text;
            assert!(shown.starts_with("No result. "), "{shown}");
            assert!(!shown.contains("erif"));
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
        assert!(summary(false, &data).starts_with("No result."));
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
            assert!(summary(true, &data).starts_with("No result."));
        }
        let valid = json!({"stage":"on","cases":22,"matched":22});
        assert!(summary(false, &valid).starts_with("No result."));
        assert!(summary(true, &valid).contains("22/22"));
        assert!(summary(true, &json!({"stage":"waiting_for_port"})).starts_with("Task prepared"));
    }
    #[test]
    fn a_match_never_claims_more_than_the_inputs_that_were_tried() {
        for stage in ["on", "passed", "slower"] {
            for (file, language) in [
                ("calc/score.go", "Go"),
                ("src/Calc.java", "Java"),
                ("lib/text.rb", "Ruby"),
            ] {
                let data = json!({"stage":stage,"cases":900,"matched":900,"pick":{"function":"score","file":file}});
                let text = summary(true, &data);
                assert!(text.contains("900/900 recorded calls matched."), "{text}");
                assert!(
                    text.lines()
                        .any(|l| l == format!("New inputs: not tried for {language}.")),
                    "{text}"
                );
                assert!(
                    shareable(&text, Some(&Facts::read(true, &data)))
                        .contains(&format!("New inputs: not tried for {language}.")),
                    "{text}"
                );
                for word in ["erif", "guarantee", "roven", "quivalent"] {
                    assert!(!text.contains(word), "{word}: {text}");
                }
            }
        }
    }
    #[test]
    fn runs_saved_by_an_older_rustify_still_load() {
        let dest = tempfile::tempdir().unwrap();
        let verdict = |result: &str| {
            let dir = dest.path().join("port-old");
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir(&dir).unwrap();
            fs::write(
                dir.join("rustify-run.json"),
                json!({"project":"/code/app","workload":"go run .","scope":"Function","tool":"claude","result":result}).to_string(),
            )
            .unwrap();
            let run = load_runs(dest.path()).remove(0);
            assert_eq!(run.project, "app");
            assert!(!run.headline.contains("erif"), "{}", run.headline);
            (run.headline, run.verdict, run.details)
        };
        let (headline, matched, details) =
            verdict("Verification passed\nFunction: score\n3/3 recorded calls matched.");
        assert_eq!(headline, "Recorded calls matched");
        assert_eq!(matched, Some(true));
        assert_eq!(
            details,
            [
                "Function: score",
                "3/3 recorded calls matched.",
                "New inputs: unknown. This run was saved by an older Rustify."
            ]
        );
        assert_eq!(
            verdict("Verified and enabled in the copy\n3/3 recorded calls matched.").0,
            "Matched and switched on in the copy"
        );
        assert_eq!(
            verdict("Recorded cases matched\n3/3 cases matched").1,
            Some(true)
        );
        for old in [
            "Task prepared. No port verified yet.",
            "Replay mismatch.\n2/3 recorded calls matched.",
            "No verified result. The report was not written. Check run.log.",
            "Stopped. Commit your source before running.",
        ] {
            let (_, matched, details) = verdict(old);
            assert_eq!(matched, Some(false), "{old}");
            assert!(
                !details.iter().any(|l| l.starts_with("New inputs")),
                "{old}"
            );
        }
    }
    #[test]
    fn a_claim_that_contradicts_the_stage_is_not_a_match() {
        let text = summary(
            true,
            &json!({"stage":"on","cases":9,"matched":9,"claims":[
                {"id":"held-out","against":"original","outcome":"failed","level":"tested"}]}),
        );
        assert!(text.starts_with("No result."), "{text}");
    }
    #[test]
    fn saved_runs_are_judged_by_their_fields_and_not_by_their_headline() {
        let dest = tempfile::tempdir().unwrap();
        let dir = dest.path().join("port-new");
        fs::create_dir(&dir).unwrap();
        let load = |headline: &str, report: serde_json::Value| {
            fs::write(
                dir.join("rustify-run.json"),
                json!({"result":format!("{headline}\nFunction: score"),"report":report})
                    .to_string(),
            )
            .unwrap();
            let run = load_runs(dest.path()).remove(0);
            (run.headline, run.verdict)
        };
        let good = json!({"stage":"passed","matched":3,"cases":3});
        assert_eq!(
            load("A headline from a later release", good),
            ("Recorded calls matched".into(), Some(true))
        );
        for report in [
            json!({"stage":"passed","matched":2,"cases":3}),
            json!({"stage":"passed","matched":0,"cases":0}),
            json!({"stage":"passed"}),
            json!({"stage":"mismatch","matched":3,"cases":3}),
            json!({"stage":"a later stage","matched":3,"cases":3}),
            json!({}),
        ] {
            let shown = report.to_string();
            assert_eq!(
                load("Verification passed", report).1,
                Some(false),
                "{shown}"
            );
        }
    }
    const COMMIT: &str = "b26eec4d0a1f00112233445566778899aabbccdd";
    fn kept(dir: &Path) -> Kept {
        Kept {
            dir: dir.into(),
            commit: COMMIT.into(),
        }
    }
    #[test]
    fn a_failed_check_stays_failed_after_saving() {
        let data = json!({"stage":"gate_failed","cases":9,"matched":9,"claims":[
            {"id":"behavior","against":"original","outcome":"passed","level":"tested","inputs":{"count":9}},
            {"id":"canary /Users/x","against":"original","outcome":"failed","level":"tested"}]});
        let facts = Facts::read(false, &data);
        let mut saved = facts.save();
        assert_eq!(Facts::load(&saved), Some(facts));
        assert!(!saved.to_string().contains("/Users"));
        saved["stage"] = json!("passed");
        assert!(!Facts::load(&saved).unwrap().passed());
    }
    #[test]
    fn saving_a_report_writes_it_or_says_why_not() {
        let dir = tempfile::tempdir().unwrap();
        let mut f = Form::default();
        let _ = f.update(Message::Port(Action::SaveReport(dir.path().into())));
        assert!(f.note.starts_with("This run has no saved result."));
        let file = dir.path().join("report.md");
        let _ = f.update(Message::Port(Action::ReportFile(
            "# x".into(),
            Some(file.clone()),
        )));
        assert_eq!(fs::read_to_string(file).unwrap(), "# x");
        assert!(f.note.is_empty() && f.flash == "Report saved");
        let _ = f.update(Message::Port(Action::ReportFile(
            "# x".into(),
            Some(dir.path().join("no/folder.md")),
        )));
        assert!(f.note.starts_with("Could not save the report."));
    }
    #[test]
    fn a_finished_run_is_saved_with_its_fields() {
        let form = Form {
            ra: version::parse("rust-anything 6.3.0"),
            ..Default::default()
        };
        let dest = tempfile::tempdir().unwrap();
        let dir = dest.path().join("port-go");
        fs::create_dir(&dir).unwrap();
        let data = json!({"stage":"passed","cases":9,"matched":9,"pick":{"file":"a.go"}});
        let report = Report {
            text: summary(true, &data),
            facts: Some(Facts::read(true, &data)),
        };
        save_run(&kept(&dir), &form, &report).unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("rustify-run.json")).unwrap()).unwrap();
        assert_eq!(
            saved["report"],
            json!({"stage":"passed","matched":9,"cases":9,"new_inputs":"not tried for Go."})
        );
        assert_eq!(saved["settings"]["commit"], COMMIT);
        assert_eq!(saved["settings"]["json_by_value"], false);
        assert_eq!(saved["settings"]["scope"], "function");
        assert!(saved["settings"]["project"].is_null());
        let run = load_runs(dest.path()).remove(0);
        assert_eq!(run.verdict, Some(true));
        assert!(
            run.details
                .contains(&"New inputs: not tried for Go.".to_string())
        );
        let text = export::read(&dir).unwrap();
        assert!(
            text.starts_with("# Recorded calls matched\n\n- Project: "),
            "{text}"
        );
        for line in [
            "- Scope: Function".to_string(),
            format!("- Commit: {}", &COMMIT[..7]),
            "- Rust Anything: 6.3.0".into(),
            format!("- Rustify: {}", env!("CARGO_PKG_VERSION")),
        ] {
            assert!(text.lines().any(|l| l == line), "{line}: {text}");
        }
        assert!(!text.contains("- Finished: unknown"));
    }
    #[test]
    fn new_inputs_come_from_the_gate_of_this_run_only() {
        let root = tempfile::tempdir().unwrap();
        let repo = root.path().join("source");
        let gate = repo.join("rust/score-rs/.rust-anything/last-gate.json");
        fs::create_dir_all(gate.parent().unwrap()).unwrap();
        let path = root.path().join("report.json");
        let go = |stage: &str, dir: &Path| {
            fs::write(
                &path,
                json!({"stage":stage,"cases":9,"matched":9,"crate_dir":dir,"pick":{"file":"calc.py"}})
                    .to_string(),
            )
            .unwrap();
        };
        let held_out = |failed: u64| json!({"requested":50,"seed":7,"fresh":50,"explored":40,"perturbed":60,"accepted":0,"failed":failed,"ill_typed":0});
        let write = |passed: bool, failed: u64| {
            fs::write(
                &gate,
                json!({"passed":passed,"held_out":held_out(failed)}).to_string(),
            )
            .unwrap();
        };
        let before = std::time::UNIX_EPOCH;
        let read = |started| read_run(true, &path, &repo, started).text;
        let unknown = "New inputs: unknown, Rust Anything did not report them.";
        let tried = "New inputs: 150 tried, no difference reported.";
        go("passed", Path::new("rust/score-rs"));
        assert!(read(before).contains(unknown));
        write(true, 0);
        assert!(read(before).contains(tried), "{}", read(before));
        go("on", &repo.join("rust/score-rs"));
        assert!(read(before).contains(tried));
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        assert!(read(later).contains(unknown));
        write(false, 0);
        assert!(read(before).starts_with(evidence::UNCONFIRMED));
        assert!(read(later).contains(unknown));
        write(true, 2);
        assert!(read(before).starts_with(evidence::UNCONFIRMED));
        write(true, 0);
        go("mismatch", Path::new("rust/score-rs"));
        assert!(!read(before).contains("New inputs"));
        let outside = root.path().join("elsewhere/.rust-anything");
        fs::create_dir_all(&outside).unwrap();
        fs::copy(&gate, outside.join("last-gate.json")).unwrap();
        go("passed", Path::new("../elsewhere"));
        assert!(read(before).contains(unknown));
        #[cfg(unix)]
        {
            let linked = repo.join("rust/linked-rs");
            go("passed", Path::new("rust/linked-rs"));
            fs::create_dir_all(linked.join(".rust-anything")).unwrap();
            let file = linked.join(".rust-anything/last-gate.json");
            std::os::unix::fs::symlink(outside.join("last-gate.json"), &file).unwrap();
            assert!(read(before).contains(unknown));
            fs::remove_dir_all(linked.join(".rust-anything")).unwrap();
            std::os::unix::fs::symlink(&outside, linked.join(".rust-anything")).unwrap();
            assert!(read(before).contains(unknown));
        }
        fs::write(&gate, "{\"passed\":true,\"held").unwrap();
        go("passed", Path::new("rust/score-rs"));
        assert!(read(before).contains(unknown));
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
                process("git")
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
    fn clone_a_committed_project() {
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
        fs::write(root.path().join("main.py"), "print(1)\n").unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "First commit"]);
        let form = Form {
            source: Some(root.path().into()),
            workload: "fixture-workload".into(),
            trusted: true,
            ..Default::default()
        };
        let ports = tempfile::tempdir().unwrap();
        let missing = ports.path().join("no-such-tool");
        let err = form.launch(ports.path(), &missing).unwrap_err();
        assert!(err.starts_with("Could not start Rust Anything"), "{err}");
    }

    #[cfg(windows)]
    #[test]
    fn never_clone_a_sibling_of_a_trailing_dot_folder() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let commit = |dir: &Path| {
            fs::create_dir(dir).unwrap();
            for args in [
                &["init", "-q"][..],
                &["commit", "-q", "--allow-empty", "-m", "one"][..],
            ] {
                assert!(
                    Command::new("git")
                        .current_dir(dir)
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
                );
            }
        };
        commit(&base.join("proj"));
        let dotted = PathBuf::from(format!("{}.", base.join("proj").display()));
        commit(&dotted);
        let form = Form {
            source: Some(dotted),
            workload: "fixture-workload".into(),
            trusted: true,
            ..Default::default()
        };
        let ports = tempfile::tempdir().unwrap();
        let err = form
            .launch(ports.path(), &ports.path().join("no-such-tool"))
            .unwrap_err();
        assert!(err.starts_with("Rename the folders"), "{err}");
    }

    #[test]
    fn plain_path_drops_the_verbatim_prefix() {
        let cases = [
            (r"\\?\C:\Users\me\project", Some(r"C:\Users\me\project")),
            (
                r"\\?\UNC\server\share\project",
                Some(r"\\server\share\project"),
            ),
            (r"C:\Users\me\project", Some(r"C:\Users\me\project")),
            ("/home/me/project.", Some("/home/me/project.")),
            (r"\\?\GLOBALROOT\Device\X", Some(r"\\?\GLOBALROOT\Device\X")),
            (
                r"\\?\C:\work\console\COM10\project",
                Some(r"C:\work\console\COM10\project"),
            ),
            (r"\\?\C:\work\project.", None),
            (r"\\?\C:\work\a \project", None),
            (r"\\?\UNC\server\share\nul.txt\project", None),
            (r"\\?\C:\work\Com1\project", None),
            (r"\\?\C:\work\con .x", None),
            (r"\\?\C:\work\lpt².txt\project", None),
            (
                "\\\\?\\C:\\work\\con\u{a0}.txt",
                Some("C:\\work\\con\u{a0}.txt"),
            ),
            (r"\\?\C:\work\COM0\project", Some(r"C:\work\COM0\project")),
            (r"\\?\C:\work\ééé\ab", Some(r"C:\work\ééé\ab")),
        ];
        for (from, to) in cases {
            assert_eq!(
                plain_path(PathBuf::from(from)),
                to.map(PathBuf::from),
                "{from}"
            );
        }
    }

    #[test]
    #[ignore = "requires Git, Python 3, Cargo and RUST_ANYTHING_BIN"]
    fn real_project() {
        let _guard = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("example with spaces");
        fs::create_dir(&src).unwrap();
        let git = |args: &[&str]| {
            assert!(
                process("git")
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
                if result.starts_with("No result.") {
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
            outcome.starts_with("Matched and switched on")
                || outcome.starts_with("Recorded calls matched")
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
    #[ignore = "requires Git, Python 3, Go, Cargo and RUST_ANYTHING_BIN"]
    fn real_go_project() {
        let _guard = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
        let root = tempfile::tempdir().unwrap();
        let src = root.path().join("go");
        fs::create_dir_all(src.join("calc")).unwrap();
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/go");
        for file in ["go.mod", "main.go", "calc/score.go", "calc/score_test.go"] {
            fs::copy(example.join(file), src.join(file)).unwrap();
        }
        fixture_git(&src, &["init", "-q"]);
        fixture_git(&src, &["add", "."]);
        fixture_git(&src, &["commit", "-qm", "fixture"]);
        let agent = root.path().join("agent.py");
        let form = Form {
            source: Some(src),
            trusted: true,
            workload: "go test -run XXX -bench . ./calc".into(),
            agent: format!("python3 {}", agent.display()),
            ..Default::default()
        };
        let tool = PathBuf::from(std::env::var_os("RUST_ANYTHING_BIN").unwrap());
        let run = |step: &str| {
            fs::write(
                &agent,
                format!(
                    r#"import pathlib, re, subprocess, sys
sys.stdin.read()
port = pathlib.Path("src/port.rs")
text = port.read_text()
print(text, file=sys.stderr)
body = "Ok((0..200i64).map(|k| {step}).sum())"
port.write_text(re.sub(r"(pub fn score\(.*?\{{).*?\n\}}", lambda m: m[1] + "\n    " + body + "\n}}", text, flags=re.S))
subprocess.run(["cargo", "fmt"], check=True)
"#
                ),
            )
            .unwrap();
            let mut kept = None;
            let report = form
                .launch_kept(&root.path().join("ports"), &tool, &mut kept)
                .unwrap();
            println!("{}", report.text);
            let log = fs::read_to_string(kept.unwrap().dir.join("run.log")).unwrap();
            (report, log)
        };
        let (honest, log) = run("n.wrapping_add(k).wrapping_add(offset) % 7");
        let facts = honest.facts.unwrap_or_default();
        assert!(facts.gate_passed(), "{}\n{log}", honest.text);
        assert_eq!(facts.new_inputs.as_deref(), Some("not tried for Go."));
        let (wrong, log) = run("n.wrapping_add(k).wrapping_add(offset) % 8");
        assert!(
            wrong.text.starts_with("Replay mismatch."),
            "{}\n{log}",
            wrong.text
        );
        assert!(!wrong.facts.unwrap_or_default().passed());
    }

    #[test]
    fn parse_report_strips_bom_and_rejects_non_object() {
        let bom_ok = b"\xEF\xBB\xBF{\"stage\":\"passed\"}";
        assert_eq!(parse_report(bom_ok, &["stage"]).unwrap()["stage"], "passed");

        let arr_err = parse_report(b"[]", &[]).unwrap_err();
        assert!(arr_err.contains("expected a JSON object"), "{arr_err}");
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
            err.contains("select a built-in agent") || err.contains("Install Rust Anything"),
            "{err}"
        );
    }

    #[test]
    fn code_views_resolves_relative_crate_dir_inside_run_source() {
        let run = tempfile::tempdir().unwrap();
        let src_dir = run.path().join("source");
        let port_dir = src_dir.join("rust/calc");
        fs::create_dir_all(port_dir.join("src")).unwrap();
        fs::write(src_dir.join("a.py"), "def f(x):\n    return x\n").unwrap();
        fs::write(
            port_dir.join("src/port.rs"),
            "pub fn f(x: i64) -> i64 { x }\n",
        )
        .unwrap();
        fs::write(
            run.path().join("report.json"),
            r#"{"pick":{"file":"a.py"},"crate_dir":"rust/calc"}"#,
        )
        .unwrap();

        let (source, port) = code_views(run.path(), "", Scope::Function, "");
        assert!(source.text.is_ok(), "{:?}", source.text);
        assert!(port.text.is_ok(), "{:?}", port.text);
        assert_eq!(port.name, "rust/calc/src/port.rs");
    }

    #[test]
    fn receipt_shows_whitespace_toggle_for_final_newline_alone() {
        let mut form = Form {
            result: "App replay incomplete\n1 of 2 matched.\nFirst mismatch: p, stdout\nFinal newline: expected missing, actual present".into(),
            ..Default::default()
        };
        let mut ui = iced_test::simulator::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(1060., 720.),
            form.view(),
        );
        assert!(
            ui.find("Final newline: expected missing, actual present")
                .is_err()
        );
        assert!(ui.click("Show whitespace").is_ok());
        drop(ui);
        let _ = form.update(Message::Port(Action::Whitespace));
        let mut ui = iced_test::simulator::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(1060., 720.),
            form.view(),
        );
        assert!(
            ui.find("Final newline: expected missing, actual present")
                .is_ok()
        );
        assert!(ui.find("Hide whitespace").is_ok());
    }

    #[test]
    fn save_layout_to_creates_missing_parent_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("missing/nested/layout.json");
        let form = Form {
            sidebar_w: 300.0,
            report_w: 420.0,
            sidebar_hidden: true,
            ..Default::default()
        };
        form.save_layout_to(&path);
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["sidebar"], 300.0);
        assert_eq!(saved["report"], 420.0);
        assert_eq!(saved["hidden"], true);
    }
}
