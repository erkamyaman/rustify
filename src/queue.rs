use super::*;
use iced::widget::{column, row};
use serde_json::{Value, json};
use std::hash::{Hash, Hasher};

pub type Trash = fn(&Path) -> Result<(), String>;

const SCHEMA: &str = "rustify/queue@1";
pub const TOOLS: [(&str, &str); 4] = [
    ("", "Task only"),
    ("claude", "Claude Code"),
    ("codex", "Codex"),
    ("opencode", "OpenCode"),
];

pub fn tool_name(id: &str) -> &str {
    TOOLS
        .iter()
        .find(|(known, _)| *known == id)
        .map_or(id, |(_, name)| name)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    Waiting,
    Running,
    Matched,
    Prepared,
    Failed,
    Stopped,
    Interrupted,
}

const STATES: [(State, &str, &str); 7] = [
    (State::Waiting, "waiting", "Waiting"),
    (State::Running, "running", "Running"),
    (State::Matched, "matched", "Matched"),
    (State::Prepared, "prepared", "Task prepared"),
    (State::Failed, "failed", "Failed"),
    (State::Stopped, "stopped", "Stopped"),
    (State::Interrupted, "interrupted", "Interrupted"),
];

impl State {
    fn id(self) -> &'static str {
        STATES.iter().find(|s| s.0 == self).map_or("", |s| s.1)
    }
    fn word(self) -> &'static str {
        STATES.iter().find(|s| s.0 == self).map_or("", |s| s.2)
    }
    fn read(v: &Value) -> Self {
        STATES
            .iter()
            .find(|s| v == s.1)
            .map_or(Self::Interrupted, |s| s.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub root: PathBuf,
    pub function: String,
    pub file: String,
    pub command: String,
    pub tool: String,
    pub state: State,
    pub stage: String,
    pub reason: String,
    pub dir: Option<PathBuf>,
    pub unchanged: Option<bool>,
    pub discarded: bool,
}

impl Item {
    fn project(&self) -> String {
        self.root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    fn save(&self) -> Value {
        json!({
            "root": self.root.display().to_string(),
            "function": self.function,
            "file": self.file,
            "command": self.command,
            "tool": self.tool,
            "state": self.state.id(),
            "reason": self.reason,
            "dir": self.dir.as_ref().map(|d| d.display().to_string()),
            "unchanged": self.unchanged,
            "discarded": self.discarded,
        })
    }
    fn load(v: &Value) -> Option<Self> {
        let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        let mut item = Self {
            root: PathBuf::from(v["root"].as_str()?),
            function: v["function"].as_str()?.into(),
            file: text("file"),
            command: text("command"),
            tool: text("tool"),
            state: State::read(&v["state"]),
            stage: String::new(),
            reason: text("reason"),
            dir: v["dir"].as_str().map(PathBuf::from),
            unchanged: v["unchanged"].as_bool(),
            discarded: v["discarded"] == true,
        };
        match item.state {
            State::Running => {
                item.state = State::Interrupted;
                item.reason =
                    "Rustify closed while this was running, so there is no result.".into();
            }
            State::Waiting => {
                item.state = State::Stopped;
                item.reason = "Rustify closed before this one started.".into();
            }
            _ => {}
        }
        Some(item)
    }
    fn has_copy(&self) -> bool {
        self.dir.is_some()
            && !self.discarded
            && !matches!(self.state, State::Running | State::Waiting)
    }
}

#[derive(Clone, Default)]
pub struct Sheet {
    pub items: Vec<(PathBuf, String, String, String)>,
    pub tool: &'static str,
    pub approved: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Which {
    One(usize),
    All,
}

#[derive(Clone, Default)]
pub struct Queue {
    pub items: Vec<Item>,
    pub job: Job,
    pub sheet: Option<Sheet>,
    pub confirm: Option<Which>,
    pub note: String,
    pub stopping: bool,
}

#[derive(Debug, Clone)]
pub enum Act {
    Sheet,
    Tool(&'static str),
    Approve(bool),
    Cancel,
    Start,
    Live(usize, Live),
    Done(usize, Outcome),
    StopOne(usize),
    StopAll,
    Ask(Option<Which>),
    Discard,
    Discarded(Vec<(usize, Result<(), String>)>),
    Clear,
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub report: Report,
    pub dir: Option<PathBuf>,
    pub unchanged: Option<bool>,
    pub stopped: bool,
}

impl Queue {
    pub fn load(data: &Path) -> Self {
        let path = data.join("queue.json");
        let mut queue = Self::default();
        match store::read(&path, SCHEMA) {
            store::Saved::Missing => {}
            store::Saved::Good(saved) => {
                queue.items = saved["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Item::load)
                    .collect();
            }
            store::Saved::Damaged(why) => {
                queue.note = format!(
                    "The saved queue is damaged and was not used: {why}. Rustify kept the file: {}",
                    path.display()
                );
            }
        }
        queue
    }

    fn save(&self, data: Option<&Path>) -> Result<(), String> {
        let path = data
            .ok_or("No local data folder is available.")?
            .join("queue.json");
        let items: Vec<_> = self.items.iter().map(Item::save).collect();
        store::write(&path, SCHEMA, &json!({ "schema": SCHEMA, "items": items }))
            .map_err(|e| e.to_string())
    }

    pub fn running(&self) -> Option<usize> {
        self.items.iter().position(|i| i.state == State::Running)
    }

    pub fn progress(&self) -> Option<String> {
        let i = self.running()?;
        let first = self.items[i].stage.lines().next().unwrap_or("Starting…");
        let left = self
            .items
            .iter()
            .filter(|i| i.state == State::Waiting)
            .count();
        Some(format!(
            "{}: {first} {left} waiting",
            self.items[i].function
        ))
    }
}

pub fn judge(outcome: &Outcome) -> (State, String) {
    if outcome.stopped {
        return (State::Stopped, "You stopped this one.".into());
    }
    let mut lines = outcome.report.text.lines();
    let headline = lines.next().unwrap_or_default();
    let headline = headline.strip_prefix("Stopped. ").unwrap_or(headline);
    let facts = outcome.report.facts.as_ref();
    if facts.is_some_and(Facts::passed) {
        let detail = lines.find(|l| counts(l).is_some()).unwrap_or(headline);
        return (State::Matched, detail.into());
    }
    if facts.is_some_and(|f| f.stage == "waiting_for_port") {
        return (
            State::Prepared,
            "TASK.md is in the copy. No port yet.".into(),
        );
    }
    let detail = lines.find(|l| {
        !["Function: ", "Input: ", "Files and run.log"]
            .iter()
            .any(|p| l.starts_with(p))
    });
    (
        State::Failed,
        match detail {
            Some(detail) => format!("{headline} {detail}"),
            None => headline.into(),
        },
    )
}

fn other_function(dir: &Path, item: &Item) -> bool {
    !item.file.is_empty()
        && read_report(&dir.join("report.json"), &["stage"])
            .is_ok_and(|r| r["pick"]["file"].as_str().is_some_and(|f| f != item.file))
}

pub fn fingerprint(root: &Path) -> Option<u64> {
    let mut hash = std::hash::DefaultHasher::new();
    let git = |args: &[&str]| {
        process("git")
            .current_dir(root)
            .arg("--no-optional-locks")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| o.stdout)
    };
    git(&["rev-parse", "HEAD"])?.hash(&mut hash);
    git(&["status", "--porcelain", "-z", "-uall"])?.hash(&mut hash);
    git(&["diff", "HEAD", "--no-ext-diff", "--binary"])?.hash(&mut hash);
    let new = git(&["ls-files", "-o", "--exclude-standard", "-z"])?;
    for name in String::from_utf8_lossy(&new)
        .split('\0')
        .filter(|n| !n.is_empty())
    {
        let meta = root.join(name).symlink_metadata().ok()?;
        (name, meta.len(), meta.modified().ok()?).hash(&mut hash);
    }
    Some(hash.finish())
}

pub fn discard(
    runs: &Path,
    dir: &Path,
    trash: impl Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    if dir.symlink_metadata().is_err() {
        return Ok(());
    }
    let ours = (|| {
        let name = dir.file_name()?.to_str()?;
        let parent = dir.parent()?.canonicalize().ok()?;
        let folder = dir.symlink_metadata().ok()?.is_dir();
        (folder && name.starts_with("port-") && parent == runs.canonicalize().ok()?)
            .then(|| parent.join(name))
    })();
    let Some(ours) = ours else {
        return Err(format!(
            "{} is not one of Rustify's run folders, so it was left alone.",
            dir.display()
        ));
    };
    let outcome = trash(&ours);
    if ours.symlink_metadata().is_err() {
        return Ok(());
    }
    let why = outcome.err().unwrap_or_default();
    Err(format!(
        "The trash is not available, so the copy was kept: {}. {why}",
        dir.display()
    ))
}

pub fn system_trash(dir: &Path) -> Result<(), String> {
    #[allow(unused_mut)]
    let mut context = trash::TrashContext::new();
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        context.set_delete_method(DeleteMethod::NsFileManager);
    }
    context.delete(dir).map_err(|e| e.to_string())
}

impl Form {
    fn keep_queue(&mut self) {
        if let Err(e) = self.queue.save(self.data.as_deref()) {
            self.queue.note = format!("The queue could not be saved. {e}");
        }
    }

    pub fn queue(&mut self, act: Act) -> Task<Message> {
        match act {
            Act::Sheet if !self.occupied() => {
                let items: Vec<_> = self
                    .many
                    .list
                    .iter()
                    .flat_map(|l| &l.projects)
                    .flat_map(|p| p.candidates.iter().map(move |c| (p, c)))
                    .map(|(p, c)| (p.root.clone(), c.name.clone(), c.file.clone(), p.command()))
                    .filter(|(root, name, file, _)| {
                        self.many
                            .functions
                            .contains(&(root.clone(), name.clone(), file.clone()))
                    })
                    .collect();
                if !items.is_empty() {
                    self.queue.sheet = Some(Sheet {
                        items,
                        ..Default::default()
                    });
                    self.page = Page::Runs;
                }
            }
            Act::Tool(tool) => {
                if let Some(sheet) = &mut self.queue.sheet {
                    sheet.tool = tool;
                    sheet.approved = false;
                }
            }
            Act::Approve(on) => {
                if let Some(sheet) = &mut self.queue.sheet {
                    sheet.approved = on;
                }
            }
            Act::Cancel => {
                self.queue.sheet = None;
                self.many.on = true;
                self.page = Page::Assess;
            }
            Act::Start if !self.occupied() => {
                let Some(sheet) = self.queue.sheet.take_if(|s| s.approved) else {
                    return Task::none();
                };
                self.queue.items.extend(sheet.items.into_iter().map(
                    |(root, function, file, command)| Item {
                        root,
                        function,
                        file,
                        command,
                        tool: sheet.tool.into(),
                        state: State::Waiting,
                        stage: String::new(),
                        reason: String::new(),
                        dir: None,
                        unchanged: None,
                        discarded: false,
                    },
                ));
                self.many.functions.clear();
                self.queue.confirm = None;
                self.clock(true);
                return self.port_next();
            }
            Act::Live(i, live) => {
                if let Some(item) = self.queue.items.get_mut(i) {
                    match live {
                        Live::Stage(stage) => item.stage = stage,
                        Live::Copy(dir) => {
                            item.dir = Some(dir);
                            self.keep_queue();
                        }
                    }
                }
            }
            Act::Done(i, outcome) => {
                if let Some(item) = self.queue.items.get_mut(i) {
                    (item.state, item.reason) = judge(&outcome);
                    if item.state == State::Matched
                        && outcome
                            .dir
                            .as_ref()
                            .is_some_and(|d| other_function(d, item))
                    {
                        item.state = State::Failed;
                        item.reason = format!(
                            "Rust Anything ported another function named {}, not the one in {}.",
                            item.function, item.file
                        );
                    }
                    item.dir = outcome.dir;
                    item.unchanged = outcome.unchanged;
                    item.stage.clear();
                }
                self.runs = self.ports().map(|d| load_runs(&d)).unwrap_or_default();
                return self.port_next();
            }
            Act::StopOne(i) => {
                let Some(item) = self.queue.items.get_mut(i) else {
                    return Task::none();
                };
                if item.state == State::Running && !self.queue.stopping {
                    self.queue.stopping = true;
                    self.queue.job.stop_in_background();
                } else if item.state == State::Waiting {
                    item.state = State::Stopped;
                    item.reason = "You stopped this one before it started.".into();
                    self.keep_queue();
                }
            }
            Act::StopAll => {
                for item in &mut self.queue.items {
                    if item.state == State::Waiting {
                        item.state = State::Stopped;
                        item.reason = "You stopped the queue before this one started.".into();
                    }
                }
                self.keep_queue();
                if let Some(i) = self.queue.running() {
                    return self.queue(Act::StopOne(i));
                }
            }
            Act::Ask(which) => self.queue.confirm = which,
            Act::Discard => {
                let which = self.queue.confirm.take();
                let Some(runs) = self.ports() else {
                    return Task::none();
                };
                let copies: Vec<(usize, PathBuf)> = self
                    .queue
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(i, item)| {
                        item.has_copy()
                            && (which == Some(Which::All) || which == Some(Which::One(*i)))
                    })
                    .filter_map(|(i, item)| Some((i, item.dir.clone()?)))
                    .collect();
                let trash = self.trash.unwrap_or(system_trash);
                return background(
                    move || {
                        Ok(copies
                            .into_iter()
                            .map(|(i, dir)| (i, discard(&runs, &dir, trash)))
                            .collect())
                    },
                    |r| Action::Queue(Act::Discarded(r.unwrap_or_default())),
                );
            }
            Act::Discarded(results) => {
                self.queue.note.clear();
                for (i, result) in results {
                    let Some(item) = self.queue.items.get_mut(i) else {
                        continue;
                    };
                    match result {
                        Ok(()) => item.discarded = true,
                        Err(e) => self.queue.note = e,
                    }
                }
                self.keep_queue();
                self.runs = self.ports().map(|d| load_runs(&d)).unwrap_or_default();
            }
            Act::Clear if self.queue.running().is_none() => {
                self.queue.items.clear();
                self.queue.confirm = None;
                self.queue.note.clear();
                self.keep_queue();
            }
            _ => {}
        }
        Task::none()
    }

    fn port_next(&mut self) -> Task<Message> {
        self.queue.stopping = false;
        let next = self
            .queue
            .items
            .iter()
            .position(|i| i.state == State::Waiting);
        let (Some(i), Some(dest)) = (next, self.ports()) else {
            self.clock(false);
            self.keep_queue();
            return Task::none();
        };
        self.queue.job = Job::default();
        let item = &mut self.queue.items[i];
        item.state = State::Running;
        item.stage = "Copying the latest commit…".into();
        let request = Form {
            source: Some(item.root.clone()),
            workload: item.command.clone(),
            function: item.function.clone(),
            agent: item.tool.clone(),
            trusted: true,
            job: self.queue.job.clone(),
            tool: self.tool.clone(),
            ..Default::default()
        };
        self.keep_queue();
        let (tx, rx) = iced::futures::channel::mpsc::unbounded();
        let (finish, done) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let root = request.source.clone().unwrap_or_default();
            let before = fingerprint(&root);
            let job = request.job.clone();
            let (report, dir) = run_port(request, &dest, tx);
            let _ = finish.send(Outcome {
                report,
                dir,
                unchanged: before.map(|b| fingerprint(&root) == Some(b)),
                stopped: job.stopped(),
            });
        });
        use iced::futures::StreamExt;
        let last = iced::futures::stream::once(async move {
            let outcome = done.await.unwrap_or_else(|_| Outcome {
                report: "Runner stopped unexpectedly.".to_string().into(),
                dir: None,
                unchanged: None,
                stopped: false,
            });
            Act::Done(i, outcome)
        });
        Task::run(rx.map(move |l| Act::Live(i, l)).chain(last), |a| {
            Message::Port(Action::Queue(a))
        })
    }

    pub fn queue_sheet<'a>(&'a self, sheet: &'a Sheet) -> Element<'a, Message> {
        let d = self.display;
        let mono = Font::with_name("IBM Plex Mono");
        let send = |a: Act| Message::Port(Action::Queue(a));
        let mut tools = row![].spacing(7);
        for (id, name) in TOOLS {
            let missing = !id.is_empty() && !self.has(id);
            tools = tools.push(
                button(d.text(if missing {
                    format!("{name} (not found)")
                } else {
                    name.into()
                }))
                .padding([8, 12])
                .style(key(sheet.tool == id, false))
                .on_press_maybe((!missing).then(|| send(Act::Tool(id)))),
            );
        }
        let mut page = column![
            d.label("Check what will run"),
            d.small("Each function is ported in its own copy of the latest commit, with its own checks, one after another. One that fails does not stop the others. The ports are not tested together."),
            tools,
            d.small(if sheet.tool.is_empty() {
                "Task only records the original and writes TASK.md. No coding tool starts."
            } else {
                "Your tool takes up to three turns for each function. It can run commands, send code to its provider and incur charges."
            }),
        ]
        .spacing(12);
        for (root, function, file, command) in &sheet.items {
            let line = |name: &'static str, value: String| {
                row![
                    d.text(name).size(d.px(13)).color(DUST).width(90),
                    d.text(value)
                        .font(mono)
                        .size(d.px(13))
                        .width(FILL)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                ]
            };
            page = page.push(
                container(
                    column![
                        line("Folder", root.display().to_string()),
                        line("Function", format!("{function} ({file})")),
                        line("Command", command.clone()),
                        line("Tool", tool_name(sheet.tool).into()),
                    ]
                    .spacing(5),
                )
                .padding(14)
                .width(FILL)
                .style(surface),
            );
        }
        let n = sheet.items.len();
        page.push(
            row![
                button(d.text("Back"))
                    .padding([10, 18])
                    .style(key(false, false))
                    .on_press(send(Act::Cancel)),
                container(
                    checkbox(sheet.approved)
                        .font(d.family.font())
                        .text_size(d.px(14))
                        .label("I trust these projects and approve every command and tool above.")
                        .on_toggle(move |on| send(Act::Approve(on)))
                )
                .width(FILL),
                button(
                    d.text(format!("Start {n} run{}", if n == 1 { "" } else { "s" }))
                        .font(d.bold())
                )
                .padding([10, 18])
                .style(key(false, true))
                .on_press_maybe((sheet.approved && !self.occupied()).then(|| send(Act::Start)))
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        )
        .into()
    }

    pub fn queue_view(&self) -> Element<'_, Message> {
        let d = self.display;
        let q = &self.queue;
        let mono = Font::with_name("IBM Plex Mono");
        let send = |a: Act| Message::Port(Action::Queue(a));
        let running = q.running().is_some();
        let copies = q.items.iter().filter(|i| i.has_copy()).count();
        let small = |label: &'static str, act: Option<Act>| {
            button(d.text(label).size(d.px(13)))
                .padding([6, 10])
                .style(key(false, false))
                .on_press_maybe(act.map(send))
        };
        let head = row![d.label("Queue").width(FILL)]
            .spacing(8)
            .align_y(Alignment::Center);
        let head = if running {
            head.push(small("Stop all", Some(Act::StopAll)))
        } else {
            head.push(small(
                "Discard all copies",
                (copies > 0).then_some(Act::Ask(Some(Which::All))),
            ))
            .push(small(
                "Clear list",
                (!q.items.is_empty()).then_some(Act::Clear),
            ))
        };
        let mut body = column![head].spacing(12);
        if !q.note.is_empty() {
            body = body.push(d.text(&q.note).size(d.px(14)).color(MELON));
        }
        let question = |text: String| {
            row![
                d.text(text).size(d.px(14)).width(FILL),
                small("Discard", Some(Act::Discard)),
                small("Keep", Some(Act::Ask(None))),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        };
        if q.confirm == Some(Which::All) {
            body = body.push(question(format!(
                "Move {copies} cop{} with ports, recordings and reports to the trash?",
                if copies == 1 { "y" } else { "ies" }
            )));
        }
        if q.items.len() > 1 {
            body = body.push(d.small(
                "Each port is checked alone in its own copy. The ports are not tested together.",
            ));
        }
        for (i, item) in q.items.iter().enumerate() {
            let text = if item.state == State::Running {
                if q.stopping {
                    "Stopping…"
                } else {
                    item.stage.lines().next().unwrap_or("Starting…")
                }
            } else {
                &item.reason
            };
            let mut about = column![
                d.text(format!("{} in {}", item.function, item.project()))
                    .font(d.bold())
                    .size(d.px(14)),
                d.text(format!("{}, {}", item.command, tool_name(&item.tool)))
                    .font(mono)
                    .size(d.px(12))
                    .color(DUST),
            ]
            .spacing(3)
            .width(FILL);
            if !text.is_empty() {
                about = about.push(d.text(text).size(d.px(13)).color(DUST));
            }
            match item.unchanged {
                Some(true) => {
                    about = about.push(d.small(
                        "Your project was not changed: Git shows the same commit and files as before.",
                    ));
                }
                Some(false) => {
                    about = about.push(
                        d.text("Files or commits in your project changed during this run. The port itself is in a copy. Check what changed.")
                            .size(d.px(14))
                            .color(MELON),
                    );
                }
                None => {}
            }
            let mut line = row![
                d.text(item.state.word())
                    .size(d.px(14))
                    .color(if item.state == State::Matched {
                        MINT
                    } else {
                        PAPER
                    })
                    .width(110),
                about
            ]
            .spacing(12)
            .align_y(Alignment::Center);
            if matches!(item.state, State::Running | State::Waiting) {
                line = line.push(small(
                    "Stop",
                    (item.state == State::Waiting || !q.stopping).then_some(Act::StopOne(i)),
                ));
            } else if item.discarded {
                line = line.push(d.small("Copy discarded"));
            } else if let Some(dir) = &item.dir {
                line = line
                    .push(
                        button(d.text("Open folder").size(d.px(13)))
                            .padding([6, 10])
                            .style(key(false, false))
                            .on_press(Message::Port(Action::OpenRun(dir.clone()))),
                    )
                    .push(small("Discard copy", Some(Act::Ask(Some(Which::One(i))))));
            }
            body = body.push(line);
            if q.confirm == Some(Which::One(i)) {
                body = body.push(question(
                    "Move this copy with its port, recordings and reports to the trash?".into(),
                ));
            }
        }
        container(body)
            .padding(18)
            .width(FILL)
            .style(surface)
            .into()
    }
}
