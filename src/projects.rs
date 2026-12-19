use super::*;
use crate::store::Results;
use iced::widget::{Space, column, row};
use serde_json::Value;
use std::collections::BTreeSet;

pub const NEEDS: &str = "a Rust Anything version newer than 6.3.0";
const SCHEMA: &str = "rust-anything/projects@1";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Class {
    Recommended,
    Experimental,
    Unsuitable,
    #[default]
    NotMeasured,
}

impl Class {
    pub fn read(v: &Value) -> Self {
        match v.as_str() {
            Some("recommended") => Self::Recommended,
            Some("experimental") => Self::Experimental,
            Some("unsuitable") => Self::Unsuitable,
            _ => Self::NotMeasured,
        }
    }
    pub fn word(self) -> &'static str {
        match self {
            Self::Recommended => "Recommended",
            Self::Experimental => "Experimental",
            Self::Unsuitable => "Not a fit",
            Self::NotMeasured => "Not measured yet",
        }
    }
    pub fn can_queue(self) -> bool {
        matches!(self, Self::Recommended | Self::Experimental)
    }
}

pub fn mark<'a>(class: Class) -> Element<'a, Message> {
    let (height, fill, round) = match class {
        Class::Recommended => (11., true, 2.),
        Class::Experimental => (11., false, 2.),
        Class::Unsuitable => (2., true, 0.),
        Class::NotMeasured => (11., false, 6.),
    };
    container(
        container(Space::new())
            .width(11)
            .height(height)
            .style(move |_| container::Style {
                background: fill.then(|| PAPER.into()),
                border: Border::default()
                    .rounded(round)
                    .width(if fill { 0. } else { 1.5 })
                    .color(PAPER),
                ..Default::default()
            }),
    )
    .center_y(16)
    .into()
}

pub fn class_label<'a>(d: Display, class: Class) -> Element<'a, Message> {
    row![
        mark(class),
        d.text(class.word()).font(d.bold()).size(d.px(14))
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

pub fn ceiling_text(c: Option<f64>) -> String {
    match c {
        Some(c) if c >= 100.0 => "100x+".into(),
        Some(c) => format!("{c:.2}x"),
        None => "-".into(),
    }
}

#[derive(Debug, Clone, Default)]
pub struct Candidate {
    pub name: String,
    pub file: String,
    pub line: u64,
    pub share: Option<f64>,
    pub ceiling: Option<f64>,
    pub class: Class,
    pub why: String,
}

impl Candidate {
    pub fn read(v: &Value) -> Option<Self> {
        Some(Self {
            name: v["name"].as_str()?.into(),
            file: v["file"].as_str()?.into(),
            line: v["line"].as_u64().unwrap_or(0),
            share: v["share"].as_f64(),
            ceiling: v["ceiling"].as_f64(),
            class: Class::read(&v["class"]),
            why: v["why"].as_str().unwrap_or_default().into(),
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct Project {
    pub root: PathBuf,
    pub name: String,
    pub language: String,
    pub git: bool,
    pub committed: bool,
    pub ported: u64,
    pub class: Class,
    pub why: String,
    pub measured: Option<Vec<String>>,
    pub current: bool,
    pub candidates: Vec<Candidate>,
    pub commands: Vec<String>,
    pub next: String,
}

fn words(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| w.as_str().map(String::from))
        .collect()
}

pub fn line_of(words: &[String]) -> Option<String> {
    shlex::try_join(words.iter().map(String::as_str))
        .ok()
        .filter(|s| !s.is_empty())
}

impl Project {
    fn read(v: &Value) -> Option<Self> {
        let root = PathBuf::from(v["root"].as_str()?);
        if !root.is_absolute() {
            return None;
        }
        let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        Some(Self {
            name: text("name"),
            language: text("language"),
            git: v["git"] == true,
            committed: v["commit"].is_string(),
            ported: v["ported"].as_u64().unwrap_or(0),
            class: Class::read(&v["class"]),
            why: text("why"),
            measured: v["measured"]
                .is_object()
                .then(|| words(&v["measured"]["command"])),
            current: v["measured"]["state"] == "current",
            candidates: v["candidates"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Candidate::read)
                .collect(),
            commands: v["commands"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| line_of(&words(&c["command"])))
                .collect(),
            next: text("next"),
            root,
        })
    }

    pub fn command(&self) -> String {
        self.measured
            .as_ref()
            .and_then(|w| line_of(w))
            .or_else(|| self.commands.first().cloned())
            .unwrap_or_default()
    }

    fn shadowed(&self, i: usize) -> bool {
        self.candidates[..i]
            .iter()
            .any(|c| c.name == self.candidates[i].name)
    }

    fn can_queue(&self, i: usize) -> bool {
        self.current
            && self.git
            && self.committed
            && self.candidates[i].class.can_queue()
            && !self.shadowed(i)
    }
}

#[derive(Debug, Clone, Default)]
pub struct List {
    pub target: f64,
    pub projects: Vec<Project>,
    pub skipped: Vec<(String, String)>,
    pub damaged: Vec<String>,
}

pub fn read_list(v: &Value) -> Result<List, String> {
    if v["schema"] != SCHEMA {
        return Err(
            "rust-anything projects answered in a format this Rustify does not know.".into(),
        );
    }
    let mut list = List {
        target: v["target"].as_f64().unwrap_or_default(),
        ..Default::default()
    };
    for p in v["projects"].as_array().into_iter().flatten() {
        match Project::read(p) {
            Some(p) => list.projects.push(p),
            None => list.skipped.push((
                p["name"].as_str().unwrap_or("a project").into(),
                "its folder could not be read from the answer".into(),
            )),
        }
    }
    for s in v["skipped"].as_array().into_iter().flatten() {
        let text = |k: &str| s[k].as_str().unwrap_or_default().to_string();
        list.skipped.push((text("path"), text("why")));
    }
    Ok(list)
}

pub fn supported(tool: &Path) -> bool {
    process(tool)
        .args(["projects", "--help"])
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|o| o.status.success())
}

pub fn answer(job: &Job, cmd: &mut Command, name: &str) -> Result<Value, String> {
    let out = job
        .run(cmd.env("PATH", tool_path()).stdin(Stdio::null()))
        .map_err(|e| {
            if job.stopped() {
                STOPPED.to_string()
            } else {
                format!("Could not start rust-anything. {e}")
            }
        })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let line = err
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("no output");
        return Err(format!(
            "rust-anything {name} failed: {}",
            line.trim().trim_start_matches("error: ")
        ));
    }
    serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("rust-anything {name} printed something other than JSON. {e}"))
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_owned())
}

pub fn look(
    job: &Job,
    tool: &Path,
    folder: &Path,
    target: f64,
    saved: Results,
) -> Result<List, String> {
    let mut cmd = process(tool);
    cmd.arg("projects")
        .arg(folder)
        .args(["--json", "--target", &target.to_string()]);
    let top = real(folder);
    for (root, file) in &saved.files {
        if real(root).starts_with(&top) {
            cmd.arg("--results").arg(file);
        }
    }
    let mut list = read_list(&answer(job, &mut cmd, "projects")?)?;
    list.damaged = saved.damaged;
    Ok(list)
}

pub fn worth_it(
    job: &Job,
    tool: &Path,
    root: &Path,
    words: &[String],
    target: f64,
) -> Result<Value, String> {
    let mut cmd = process(tool);
    cmd.current_dir(root)
        .arg("worth-it")
        .arg(root)
        .args(["--json", "--target", &target.to_string(), "--"])
        .args(words);
    let result = answer(job, &mut cmd, "worth-it")?;
    if result["schema"] != store::RESULT || !result["verdict"].is_string() {
        return Err("rust-anything worth-it answered without a verdict.".into());
    }
    if result["root"]
        .as_str()
        .is_none_or(|r| real(Path::new(r)) != real(root))
        || self::words(&result["command"]) != words
    {
        return Err("The answer was for another folder or command, so it was left out.".into());
    }
    Ok(result)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Order {
    pub root: PathBuf,
    pub name: String,
    pub command: String,
    pub choices: Vec<String>,
    pub approved: bool,
}

impl Order {
    fn words(&self) -> Option<Vec<String>> {
        shlex::split(self.command.trim()).filter(|w| w.first().is_some_and(|f| !f.is_empty()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Waiting,
    Running,
    Done,
    Failed(String),
    Stopped,
}

impl Step {
    fn word(&self) -> &'static str {
        match self {
            Self::Waiting => "Waiting",
            Self::Running => "Measuring",
            Self::Done => "Measured",
            Self::Failed(_) => "Failed",
            Self::Stopped => "Stopped",
        }
    }
}

pub type Choice = (PathBuf, String, String);

#[derive(Clone, Default)]
pub struct Many {
    pub on: bool,
    pub folder: Option<PathBuf>,
    pub looking: bool,
    pub list: Option<List>,
    pub error: String,
    pub open: Option<PathBuf>,
    pub picked: BTreeSet<PathBuf>,
    pub functions: BTreeSet<Choice>,
    pub sheet: Option<Vec<Order>>,
    pub batch: Vec<(Order, Step)>,
    pub job: Job,
}

#[derive(Debug, Clone)]
pub enum Act {
    Show(bool),
    Browse,
    Folder(Option<PathBuf>),
    Look,
    Looked(PathBuf, Result<List, String>),
    Open(PathBuf),
    Pick(PathBuf, bool),
    Function(Choice, bool),
    Single(PathBuf),
    Sheet,
    Command(usize, String),
    Approve(usize, bool),
    Cancel,
    Start,
    Measured(usize, Result<(), String>),
}

impl Many {
    pub fn running(&self) -> bool {
        self.batch.iter().any(|(_, s)| *s == Step::Running)
    }
    pub fn progress(&self) -> Option<String> {
        let i = self.batch.iter().position(|(_, s)| *s == Step::Running)?;
        Some(format!(
            "Measuring {} ({} of {})",
            self.batch[i].0.name,
            i + 1,
            self.batch.len()
        ))
    }
    pub fn project(&self, root: &Path) -> Option<&Project> {
        self.list.as_ref()?.projects.iter().find(|p| p.root == root)
    }
}

impl Form {
    pub fn results_dir(&self) -> Option<PathBuf> {
        self.data.as_ref().map(|d| d.join("results"))
    }

    pub fn many(&mut self, act: Act) -> Task<Message> {
        match act {
            Act::Show(on) => self.many.on = on,
            Act::Browse => {
                return pick_folder("Choose a folder that holds your projects", |dir| {
                    Action::Many(Act::Folder(dir))
                });
            }
            Act::Folder(Some(folder)) if !self.many.running() && !self.many.looking => {
                self.many = Many {
                    on: true,
                    folder: Some(folder),
                    ..Default::default()
                };
                return self.many(Act::Look);
            }
            Act::Look if !self.many.running() && !self.many.looking => {
                self.many.error.clear();
                let Some(folder) = self.many.folder.clone() else {
                    return Task::none();
                };
                let Some(tool) = self.cli() else {
                    self.many.error = NO_CLI.into();
                    return Task::none();
                };
                let Some(target) = self.assess.target() else {
                    self.many.error = BAD_TARGET.into();
                    return Task::none();
                };
                self.many.looking = true;
                self.many.job = Job::default();
                let job = self.many.job.clone();
                let results = self.results_dir();
                let asked = folder.clone();
                return background(
                    move || {
                        if !supported(&tool) {
                            return Err(format!("Listing projects needs {NEEDS}."));
                        }
                        let saved = results.map(|d| store::results(&d)).unwrap_or_default();
                        look(&job, &tool, &folder, target, saved)
                    },
                    move |r| Action::Many(Act::Looked(asked, r)),
                );
            }
            Act::Looked(folder, result) if self.many.folder.as_ref() == Some(&folder) => {
                self.many.looking = false;
                match result {
                    Ok(list) => {
                        let known: BTreeSet<_> =
                            list.projects.iter().map(|p| p.root.clone()).collect();
                        self.many.picked.retain(|p| known.contains(p));
                        self.many.functions.clear();
                        self.many.list = Some(list);
                    }
                    Err(e) if e == STOPPED => self.many.error = "You stopped the look.".into(),
                    Err(e) => self.many.error = e,
                }
            }
            Act::Open(root) => {
                self.many.open = (self.many.open.as_ref() != Some(&root)).then_some(root);
            }
            Act::Pick(root, on) => {
                if on {
                    self.many.picked.insert(root);
                } else {
                    self.many.picked.remove(&root);
                }
            }
            Act::Function(choice, on) => {
                if on {
                    self.many.functions.insert(choice);
                } else {
                    self.many.functions.remove(&choice);
                }
            }
            Act::Single(root) if !self.occupied() => {
                let Some(command) = self.many.project(&root).map(Project::command) else {
                    return Task::none();
                };
                self.many.on = false;
                self.page = Page::Assess;
                return self.open_project(root, command);
            }
            Act::Sheet if !self.occupied() => {
                let orders: Vec<Order> = self
                    .many
                    .list
                    .iter()
                    .flat_map(|l| &l.projects)
                    .filter(|p| self.many.picked.contains(&p.root))
                    .map(|p| {
                        let command = p.command();
                        Order {
                            root: p.root.clone(),
                            name: p.name.clone(),
                            choices: p
                                .commands
                                .iter()
                                .filter(|c| **c != command)
                                .take(3)
                                .cloned()
                                .collect(),
                            command,
                            approved: false,
                        }
                    })
                    .collect();
                self.many.sheet = (!orders.is_empty()).then_some(orders);
            }
            Act::Command(i, text) => {
                if let Some(order) = self.many.sheet.as_mut().and_then(|s| s.get_mut(i)) {
                    order.command = text;
                    order.approved = false;
                }
            }
            Act::Approve(i, on) => {
                if let Some(order) = self.many.sheet.as_mut().and_then(|s| s.get_mut(i)) {
                    order.approved = on && order.words().is_some();
                }
            }
            Act::Cancel => self.many.sheet = None,
            Act::Start if !self.occupied() => {
                let orders = self.many.sheet.iter().flatten();
                let approved: Vec<_> = orders.filter(|o| o.approved).cloned().collect();
                if approved.is_empty() {
                    return Task::none();
                }
                self.many.sheet = None;
                self.many.error.clear();
                self.many.batch = approved.into_iter().map(|o| (o, Step::Waiting)).collect();
                self.many.job = Job::default();
                self.clock(true);
                return self.measure_next();
            }
            Act::Measured(i, result) => {
                let stopped = self.many.job.stopped();
                if let Some((_, step)) = self.many.batch.get_mut(i) {
                    *step = match result {
                        _ if stopped => Step::Stopped,
                        Ok(()) => Step::Done,
                        Err(e) => Step::Failed(e),
                    };
                }
                return self.measure_next();
            }
            _ => {}
        }
        Task::none()
    }

    fn measure_next(&mut self) -> Task<Message> {
        if self.many.job.stopped() {
            for (_, step) in &mut self.many.batch {
                if *step == Step::Waiting {
                    *step = Step::Stopped;
                }
            }
        }
        let next = self
            .many
            .batch
            .iter()
            .position(|(_, s)| *s == Step::Waiting);
        let Some(i) = next else {
            self.clock(false);
            return self.many(Act::Look);
        };
        self.many.batch[i].1 = Step::Running;
        let order = self.many.batch[i].0.clone();
        let (tool, target) = (self.cli(), self.assess.target());
        let (job, results) = (self.many.job.clone(), self.results_dir());
        background(
            move || {
                let tool = tool.ok_or(NO_CLI)?;
                let target = target.ok_or(BAD_TARGET)?;
                let words = order.words().ok_or("Check the command and its quotes.")?;
                let result = worth_it(&job, &tool, &order.root, &words, target)?;
                let dir = results.ok_or("No local data folder is available for the result.")?;
                store::save_result(&dir, &order.root, &result)
            },
            move |r| Action::Many(Act::Measured(i, r)),
        )
    }

    pub fn many_page(&self) -> Element<'_, Message> {
        let d = self.display;
        let m = &self.many;
        let mono = Font::with_name("IBM Plex Mono");
        let send = |a: Act| Message::Port(Action::Many(a));
        let idle = !self.occupied() && !m.looking;
        if let Some(sheet) = &m.sheet {
            return self.approval(sheet);
        }
        let mut page = column![
            row![
                button(d.text("Choose folder"))
                    .padding([11, 16])
                    .style(key(false, false))
                    .on_press_maybe(idle.then(|| send(Act::Browse))),
                d.text(m.folder.as_ref().map_or_else(
                    || "A folder that holds your projects".into(),
                    |p| p.display().to_string()
                ))
                .size(d.px(14))
                .color(DUST)
                .width(FILL)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                text_input("Target 1.3", &self.assess.target)
                    .width(130)
                    .size(d.px(14))
                    .padding(13)
                    .on_input_maybe(idle.then_some(|s| Message::Port(Action::Target(s)))),
                if m.looking {
                    button(d.text("Stop looking"))
                        .padding([11, 16])
                        .style(key(false, false))
                        .on_press_maybe(
                            (!m.job.stopped()).then_some(Message::Port(Action::Stop)),
                        )
                } else {
                    button(d.text("Look again"))
                        .padding([11, 16])
                        .style(key(false, false))
                        .on_press_maybe((idle && m.folder.is_some()).then(|| send(Act::Look)))
                }
            ]
            .spacing(14)
            .align_y(Alignment::Center),
            d.small("Looking reads file names and source code. It runs nothing from your projects, writes nothing into them and sends nothing.")
        ]
        .spacing(14);
        if !self.lists {
            page = page.push(
                d.text(self.old_cli_note("Listing projects"))
                    .size(d.px(14))
                    .color(MELON),
            );
        }
        if !m.error.is_empty() {
            page = page.push(d.text(&m.error).size(d.px(14)).color(MELON));
        }
        if !m.batch.is_empty() {
            page = page.push(self.batch_view());
        }
        let Some(list) = &m.list else {
            return page.into();
        };
        if self.assess.target() != Some(list.target) {
            page = page.push(
                d.text(format!(
                    "These classes are for a target of {:.2}x. Look again for another target.",
                    list.target
                ))
                .size(d.px(14))
                .color(MELON),
            );
        }
        for note in &list.damaged {
            page = page.push(d.text(note).size(d.px(14)).color(MELON));
        }
        page = page.push(
            d.text(match list.projects.len() {
                0 => "No project found in this folder. A project has a .git folder or a file such as package.json, pyproject.toml or go.mod.".into(),
                1 => "1 project".to_string(),
                n => format!("{n} projects"),
            })
            .size(d.px(14))
            .color(DUST),
        );
        for p in &list.projects {
            page = page.push(self.project_row(p, idle));
        }
        if !list.projects.is_empty() {
            let (n, f) = (m.picked.len(), m.functions.len());
            page = page.push(
                row![
                    d.text(format!(
                        "{n} project{} and {f} function{} picked",
                        if n == 1 { "" } else { "s" },
                        if f == 1 { "" } else { "s" }
                    ))
                    .size(d.px(14))
                    .color(DUST)
                    .width(FILL),
                    button(d.text("Measure picked projects…"))
                        .padding([10, 16])
                        .style(key(false, false))
                        .on_press_maybe((idle && n > 0).then(|| send(Act::Sheet))),
                    button(d.text("Port picked functions…"))
                        .padding([10, 16])
                        .style(key(false, false))
                        .on_press_maybe(
                            (idle && f > 0)
                                .then_some(Message::Port(Action::Queue(queue::Act::Sheet)))
                        )
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
            page = page.push(d.small("Recommended means worth trying one port. The ceiling is the most the whole run could speed up, and a real port lands below it. It does not know how often you run a program."));
        }
        for (path, why) in &list.skipped {
            page = page.push(
                d.text(format!("Skipped {path}: {why}"))
                    .size(d.px(13))
                    .font(mono)
                    .color(DUST),
            );
        }
        page.into()
    }

    fn project_row<'a>(&'a self, p: &'a Project, idle: bool) -> Element<'a, Message> {
        let d = self.display;
        let m = &self.many;
        let mono = Font::with_name("IBM Plex Mono");
        let send = |a: Act| Message::Port(Action::Many(a));
        let open = m.open.as_ref() == Some(&p.root);
        let best = p.candidates.first().filter(|_| p.current);
        let numbers = match best {
            Some(c) => format!(
                "{} of the run, ceiling {}",
                c.share.map_or("-".into(), |s| format!("{s:.0}%")),
                ceiling_text(c.ceiling)
            ),
            None if p.measured.is_some() && !p.current => "measured before the code changed".into(),
            None if p.current => "measured, no function to port".into(),
            None => "not measured yet".into(),
        };
        let mut about = p.language.clone();
        if p.ported > 0 {
            about.push_str(&format!(", {} ported", p.ported));
        }
        if !p.git {
            about.push_str(", not a Git project");
        } else if !p.committed {
            about.push_str(", no commit yet");
        }
        let root = p.root.clone();
        let mut body = column![
            row![
                checkbox(m.picked.contains(&p.root))
                    .on_toggle_maybe(idle.then_some(move |on| send(Act::Pick(root.clone(), on)))),
                d.text(&p.name).font(d.bold()),
                d.text(about).size(d.px(13)).color(DUST).width(FILL),
                d.text(numbers).size(d.px(13)).color(DUST),
                button(d.text(if open { "Hide" } else { "Details" }).size(d.px(13)))
                    .padding([5, 10])
                    .style(key(open, false))
                    .on_press(send(Act::Open(p.root.clone())))
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            row![
                class_label(d, p.class),
                d.text(&p.why).size(d.px(14)).color(DUST).width(FILL)
            ]
            .spacing(12),
        ]
        .spacing(8);
        if open {
            body = body.push(
                d.text(p.root.display().to_string())
                    .font(mono)
                    .size(d.px(12))
                    .color(DUST),
            );
            if p.current && !(p.git && p.committed) && !p.candidates.is_empty() {
                body = body.push(
                    d.small("A port starts from the latest commit, so this project needs a Git commit first."),
                );
            }
            for (i, c) in p.candidates.iter().enumerate() {
                let choice = (p.root.clone(), c.name.clone(), c.file.clone());
                let ready = p.can_queue(i);
                body = body.push(
                    row![
                        checkbox(m.functions.contains(&choice)).on_toggle_maybe(
                            (idle && ready)
                                .then_some(move |on| send(Act::Function(choice.clone(), on)))
                        ),
                        column![
                            d.text(format!("{} ({}:{})", c.name, c.file, c.line))
                                .font(mono)
                                .size(d.px(13)),
                            d.text(if p.shadowed(i) {
                                SHADOWED
                            } else {
                                c.why.as_str()
                            })
                            .size(d.px(13))
                            .color(DUST)
                        ]
                        .spacing(3)
                        .width(FILL),
                        container(class_label(d, c.class)).width(150),
                        d.text(c.share.map_or("-".into(), |s| format!("{s:.0}%")))
                            .size(d.px(13))
                            .width(44),
                        d.text(ceiling_text(c.ceiling)).size(d.px(13)).width(60),
                        button(d.text("Port this").size(d.px(13)))
                            .padding([5, 10])
                            .style(key(false, false))
                            .on_press_maybe((idle && ready).then(|| {
                                Message::Port(Action::PortThis(
                                    p.root.clone(),
                                    p.command(),
                                    c.name.clone(),
                                ))
                            }))
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                );
            }
            body = body.push(
                row![
                    d.text(&p.next).size(d.px(13)).color(DUST).width(FILL),
                    button(d.text("Open on its own").size(d.px(13)))
                        .padding([5, 10])
                        .style(key(false, false))
                        .on_press_maybe(idle.then(|| send(Act::Single(p.root.clone()))))
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }
        container(body)
            .padding([12, 16])
            .width(FILL)
            .style(surface)
            .into()
    }

    fn approval<'a>(&'a self, sheet: &'a [Order]) -> Element<'a, Message> {
        let d = self.display;
        let mono = Font::with_name("IBM Plex Mono");
        let send = |a: Act| Message::Port(Action::Many(a));
        let ready = sheet.iter().filter(|o| o.approved).count();
        let mut page = column![
            d.label("Check each command before it runs"),
            d.small("Each command runs once, in the folder shown, with your permissions. These are your real project folders, not copies: if a command writes files, it writes them there. Commands found in project files are only suggestions. Tick the ones you want to run.")
        ]
        .spacing(10);
        for (i, o) in sheet.iter().enumerate() {
            let mut body = column![
                d.text(&o.name).font(d.bold()),
                d.text(o.root.display().to_string())
                    .font(mono)
                    .size(d.px(13))
                    .color(DUST)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                text_input("Command that runs a realistic workload", &o.command)
                    .font(mono)
                    .size(d.px(14))
                    .padding(11)
                    .on_input(move |s| send(Act::Command(i, s))),
            ]
            .spacing(8);
            if !o.choices.is_empty() {
                let mut choices = row![d.small("Also found:")]
                    .spacing(8)
                    .align_y(Alignment::Center);
                for c in &o.choices {
                    choices = choices.push(
                        button(d.text(c).font(mono).size(d.px(12)))
                            .padding([4, 8])
                            .style(key(false, false))
                            .on_press(send(Act::Command(i, c.clone()))),
                    );
                }
                body = body.push(choices.wrap());
            }
            for warning in preview(&o.command)
                .into_iter()
                .filter(|l| l.starts_with("Warning"))
                .chain(runtime_note(&o.command, &tool_path()).and_then(Result::err))
            {
                body = body.push(d.text(warning).size(d.px(13)).color(MELON));
            }
            body = body.push(
                checkbox(o.approved)
                    .font(d.family.font())
                    .text_size(d.px(14))
                    .label("I trust this project. Run this command in this folder.")
                    .on_toggle_maybe(
                        o.words()
                            .is_some()
                            .then_some(move |on| send(Act::Approve(i, on))),
                    ),
            );
            page = page.push(container(body).padding(16).width(FILL).style(surface));
        }
        page.push(
            row![
                button(d.text("Back"))
                    .padding([10, 18])
                    .style(key(false, false))
                    .on_press(send(Act::Cancel)),
                d.small("They run one at a time. You can stop at any moment.")
                    .width(FILL),
                button(
                    d.text(match ready {
                        1 => "Measure 1 project".into(),
                        n => format!("Measure {n} projects"),
                    })
                    .font(d.bold())
                )
                .padding([10, 18])
                .style(key(false, true))
                .on_press_maybe((ready > 0 && !self.occupied()).then(|| send(Act::Start)))
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .spacing(14)
        .into()
    }

    fn batch_view(&self) -> Element<'_, Message> {
        let d = self.display;
        let m = &self.many;
        let running = m.running();
        let mut body = column![
            row![
                d.text(m.progress().unwrap_or_else(|| "Last measurements".into()))
                    .font(d.bold())
                    .width(FILL),
                button(d.text(if m.job.stopped() && running {
                    "Stopping…"
                } else {
                    "Stop"
                }))
                .padding([7, 14])
                .style(key(false, false))
                .on_press_maybe(
                    (running && !m.job.stopped()).then_some(Message::Port(Action::Stop))
                )
            ]
            .align_y(Alignment::Center)
        ]
        .spacing(8);
        for (o, step) in &m.batch {
            let why = match step {
                Step::Failed(why) => why.as_str(),
                Step::Stopped => "Nothing was saved for this one.",
                _ => "",
            };
            body = body.push(
                row![
                    d.text(step.word()).size(d.px(14)).width(90),
                    d.text(&o.name).size(d.px(14)).width(160),
                    d.text(&o.command)
                        .font(Font::with_name("IBM Plex Mono"))
                        .size(d.px(13))
                        .color(DUST)
                        .width(FILL),
                    d.text(why).size(d.px(13)).color(MELON)
                ]
                .spacing(10),
            );
        }
        container(body)
            .padding(16)
            .width(FILL)
            .style(surface)
            .into()
    }
}
