use super::*;
use iced::futures::{StreamExt, executor::block_on};
use projects::{Act, Class, Step};
use queue::{Act as Q, State, Which};
use serde_json::{Value, json};

struct Lab {
    dir: tempfile::TempDir,
    form: Form,
}

fn git(dir: &Path, args: &[&str]) {
    let out = process("git")
        .current_dir(dir)
        .args(["-c", "user.name=Fixture"])
        .args(["-c", "user.email=fixture@example.invalid"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

fn finish(form: &mut Form, task: Task<Message>) {
    let mut tasks = vec![task];
    while let Some(task) = tasks.pop() {
        let Some(mut stream) = iced_test::runtime::task::into_stream(task) else {
            continue;
        };
        while let Some(action) = block_on(stream.next()) {
            if let iced_test::runtime::Action::Output(message) = action {
                tasks.push(form.update(message));
            }
        }
    }
}

fn wait_for(path: &Path) -> String {
    let start = std::time::Instant::now();
    loop {
        if let Ok(text) = fs::read_to_string(path)
            && !text.trim().is_empty()
        {
            return text.trim().into();
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(20));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn ended(pid: &str) -> bool {
    let pid: i32 = pid.parse().unwrap();
    for _ in 0..250 {
        if unsafe { libc::kill(pid, 0) } != 0 {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    unsafe { libc::kill(pid, libc::SIGKILL) };
    false
}

fn shows(form: &Form, text: &str) -> bool {
    iced_test::simulator(form.view()).find(text).is_ok()
}

impl Lab {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("bin/rust-anything");
        fs::create_dir(dir.path().join("bin")).unwrap();
        std::os::unix::fs::symlink(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rust-anything"),
            &tool,
        )
        .unwrap();
        fn trash(dir: &Path) -> Result<(), String> {
            let bin = dir.ancestors().nth(3).unwrap().join("trash");
            fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
            fs::rename(dir, bin.join(dir.file_name().unwrap())).map_err(|e| e.to_string())
        }
        let form = Form {
            data: Some(dir.path().join("data")),
            tool: Some(tool),
            lists: true,
            page: Page::Assess,
            trash: Some(trash),
            ..Default::default()
        };
        Self { dir, form }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn act(&mut self, action: Action) {
        let task = self.form.update(Message::Port(action));
        finish(&mut self.form, task);
    }

    fn calls(&self, start: &str) -> Vec<String> {
        fs::read_to_string(self.at("bin/calls"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.starts_with(start) && !l.ends_with("--help"))
            .map(String::from)
            .collect()
    }

    fn project(&self, name: &str, words: &[&str]) -> PathBuf {
        let root = self.at("work").join(name);
        fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        fs::write(root.join("calc.py"), "def score(s):\n    return s\n").unwrap();
        git(&root, &["init", "-q"]);
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "one"]);
        let hot = |name: &str, pct: f64, ceiling: f64| {
            json!({ "name": name, "file": "calc.py", "line": 1, "unit": "calc.py",
                    "exported": true, "portable": true, "params": ["s"],
                    "total_pct": pct, "ceiling": ceiling })
        };
        let profile = json!({
            "schema": "rust-anything/profile@1", "language": "python", "command": words,
            "total_ms": 900.0, "repo_pct": 70.0,
            "hot": [hot("score", 50.0, 2.0), hot("other", 10.0, 1.11)],
        });
        let worth = json!({
            "schema": "rust-anything/worth-it@1", "target": 1.3, "root": root, "command": words,
            "verdict": "worth-a-closer-look", "why": "Porting score could reach 2.00x.",
            "class": "recommended", "next": "Port score.", "profile": profile,
            "candidates": [{ "name": "score", "file": "calc.py", "line": 1, "share": 50.0,
                             "ceiling": 2.0, "class": "recommended", "why": "50% of the run" }],
        });
        fs::write(root.join(".git/info/exclude"), "*.json\n").unwrap();
        fs::write(root.join("profile.json"), profile.to_string()).unwrap();
        fs::write(root.join("worth-it.json"), worth.to_string()).unwrap();
        root
    }

    fn one(&mut self, command: &str) -> PathBuf {
        let words = shlex::split(command).unwrap();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let root = self.project("shop", &words);
        self.act(Action::Folder(Some(root.clone())));
        self.act(Action::Workload(command.into()));
        self.act(Action::Trust(true));
        root
    }

    fn listed(&self, rows: &[(&Path, Value)]) {
        let projects: Vec<Value> = rows
            .iter()
            .map(|(root, extra)| {
                let mut row = json!({
                    "root": root, "name": root.file_name().unwrap().to_str(),
                    "language": "python", "commit": "a1b2c3d", "git": true, "ported": 0,
                    "units": { "ready": 1, "caution": 0, "blocked": 0, "keep": 0 },
                    "class": "not-measured", "why": "No run yet.", "measured": null,
                    "candidates": [], "commands": [], "next": "Measure it.",
                });
                for (k, v) in extra.as_object().unwrap() {
                    row[k] = v.clone();
                }
                row
            })
            .collect();
        let list = json!({ "schema": "rust-anything/projects@1", "target": 1.3,
                           "projects": projects,
                           "skipped": [{ "path": "/abs/x", "why": "no supported source" }] });
        fs::write(self.at("bin/projects.json"), list.to_string()).unwrap();
    }

    fn queue_of(&mut self, functions: &[&str]) -> PathBuf {
        let root = self.project("shop", &["true"]);
        let candidates: Vec<Value> = functions
            .iter()
            .map(|f| {
                json!({ "name": f, "file": "calc.py", "line": 1, "share": 50.0, "ceiling": 2.0,
                        "class": "recommended", "why": "half of the run" })
            })
            .collect();
        self.listed(&[(
            &root,
            json!({ "class": "recommended", "candidates": candidates,
                    "measured": { "state": "current", "command": ["true"] } }),
        )]);
        self.act(Action::Many(Act::Folder(Some(self.at("work")))));
        for f in functions {
            self.act(Action::Many(Act::Function(
                (root.clone(), f.to_string(), "calc.py".into()),
                true,
            )));
        }
        self.act(Action::Queue(Q::Sheet));
        root
    }

    fn port_answer(&self, function: &str, stage: &str, matched: u64) {
        fs::write(
            self.at(&format!("bin/go-{function}.json")),
            json!({ "stage": stage, "cases": 4, "matched": matched,
                    "pick": { "function": function, "file": "calc.py" } })
            .to_string(),
        )
        .unwrap();
    }

    fn states(&self) -> Vec<State> {
        self.form.queue.items.iter().map(|i| i.state).collect()
    }
}

#[test]
fn choosing_a_folder_on_assess_stays_there_and_keeps_what_is_not_about_the_project() {
    let mut lab = Lab::new();
    lab.one("true");
    lab.act(Action::Measure);
    assert!(lab.form.assess.measured.is_some() && lab.form.trusted);
    lab.form.assess.key = "rak_test".into();
    lab.form.runs = vec![RunEntry::default()];
    lab.form.sidebar_w = 300.;
    lab.form.report_w = 500.;
    lab.form.window_w = 1400.;
    lab.form.sidebar_hidden = true;
    lab.form.agent = "claude".into();
    let next = lab.project("next", &["true"]);
    lab.act(Action::Folder(Some(next.clone())));
    let f = &lab.form;
    assert_eq!(f.page, Page::Assess);
    assert_eq!(f.assess.key, "rak_test");
    assert_eq!(f.runs.len(), 1);
    assert_eq!((f.sidebar_w, f.report_w, f.window_w), (300., 500., 1400.));
    assert!(f.sidebar_hidden);
    assert_eq!(f.source.as_ref(), Some(&next));
    assert!(!f.trusted && f.agent.is_empty() && f.assess.measured.is_none());
}

#[test]
fn a_result_never_appears_under_another_command_or_folder() {
    let mut lab = Lab::new();
    lab.one("true");
    let task = lab.form.update(Message::Port(Action::Measure));
    lab.act(Action::Workload("false".into()));
    finish(&mut lab.form, task);
    assert!(lab.form.assess.measured.is_none() && !lab.form.assess.measuring);
    assert!(lab.form.assess.error.contains("left out"));

    lab.act(Action::Workload("true".into()));
    lab.act(Action::Trust(true));
    lab.act(Action::Measure);
    assert!(lab.form.assess.measured.is_some());
    lab.form.assess.scored = Some(json!({}));
    let old = lab.form.ask();
    lab.act(Action::Workload("true --fast".into()));
    assert!(lab.form.assess.measured.is_none() && lab.form.assess.scored.is_none());
    lab.act(Action::Scored(old, Ok(json!({}))));
    assert!(lab.form.assess.scored.is_none());
}

#[test]
fn a_folder_dropped_during_a_measurement_is_refused_and_stop_ends_the_workload() {
    let mut lab = Lab::new();
    let root = lab.one("sleep 47");
    let task = lab.form.update(Message::Port(Action::Measure));
    let pid = wait_for(&lab.at("bin/pid"));
    lab.act(Action::Folder(Some(lab.at("bin"))));
    assert_eq!(lab.form.source.as_ref(), Some(&root));
    assert!(lab.form.assess.measuring);
    lab.act(Action::Run);
    assert!(!lab.form.busy);
    lab.act(Action::Stop);
    finish(&mut lab.form, task);
    assert!(!lab.form.assess.measuring && lab.form.assess.measured.is_none());
    assert!(lab.form.assess.error.contains("You stopped"));
    assert!(ended(&pid), "the workload outlived Stop");
    assert!(!lab.at("data/results").exists());
}

#[test]
fn one_call_gives_the_verdict_and_the_table_and_the_workload_runs_once() {
    let mut lab = Lab::new();
    let root = lab.one("sh count.sh");
    fs::write(root.join("count.sh"), "echo run >> starts.txt\n").unwrap();
    lab.act(Action::Measure);
    assert_eq!(lab.form.assess.error, "");
    let m = lab.form.assess.measured.as_ref().unwrap();
    assert_eq!(m.answer.as_ref().unwrap().class, Class::Recommended);
    assert_eq!(
        m.units.iter().map(|u| u.portable).collect::<Vec<_>>(),
        [true, false]
    );
    assert_eq!(
        (lab.calls("worth-it").len(), lab.calls("profile").len()),
        (1, 0)
    );
    let starts = || {
        fs::read_to_string(root.join("starts.txt"))
            .unwrap()
            .lines()
            .count()
    };
    assert_eq!(starts(), assess::starts("function"));
    for text in [
        "Worth a closer look",
        "Porting score could reach 2.00x.",
        "Recommended",
        "Port this",
    ] {
        assert!(shows(&lab.form, text), "{text}");
    }
    assert_eq!(store::results(&lab.at("data/results")).files[0].0, root);
    assert!(lab.form.measure_note().contains("once"));
    assert!(
        lab.form
            .measure_note()
            .contains(&root.display().to_string())
    );

    lab.act(Action::AssessScope("cli"));
    assert!(lab.form.measure_note().contains("twice"));
    lab.act(Action::Measure);
    assert_eq!(starts(), 1 + assess::starts("cli"));
}

#[test]
fn an_older_cli_still_measures_and_the_page_names_the_version() {
    let mut lab = Lab::new();
    lab.one("true");
    fs::write(lab.at("bin/old"), "").unwrap();
    lab.form.ra_version = "6.3.0".into();
    lab.act(Action::Measure);
    let m = lab.form.assess.measured.as_ref().unwrap();
    assert!(m.answer.is_none() && m.units[0].portable);
    assert_eq!(
        (lab.calls("worth-it").len(), lab.calls("profile").len()),
        (0, 1)
    );
    assert!(shows(
        &lab.form,
        "The verdict with its reason needs a Rust Anything version newer than 6.3.0. Installed: 6.3.0."
    ));
    lab.act(Action::Many(Act::Folder(Some(lab.at("work")))));
    assert!(lab.form.many.list.is_none());
    assert!(lab.form.many.error.contains("newer than 6.3.0"));
}

#[test]
fn an_answer_for_another_folder_or_command_is_refused() {
    let lab = Lab::new();
    let root = lab.project("shop", &["true"]);
    let tool = lab.at("bin/rust-anything");
    let ask = |root: &Path, word: &str| {
        projects::worth_it(&Job::default(), &tool, root, &[word.into()], 1.3)
    };
    assert!(ask(&root, "true").is_ok());
    assert!(
        ask(&root, "pwd")
            .unwrap_err()
            .contains("another folder or command")
    );
    let copy = lab.project("copy", &["true"]);
    fs::copy(root.join("worth-it.json"), copy.join("worth-it.json")).unwrap();
    assert!(ask(&copy, "true").is_err());
}

#[test]
fn port_this_fills_the_form_and_leaves_trust_open() {
    let mut lab = Lab::new();
    let root = lab.one("true");
    lab.act(Action::Measure);
    lab.form.scope = Scope::Cli;
    lab.act(Action::PortThis(
        root.clone(),
        "true".into(),
        "score".into(),
    ));
    let f = &lab.form;
    assert_eq!((f.page, f.scope), (Page::Port, Scope::Function));
    assert_eq!(
        (f.workload.as_str(), f.function.as_str()),
        ("true", "score")
    );
    assert_eq!(f.source.as_ref(), Some(&root));
    assert!(!f.trusted && f.assess.measured.is_some());
}

#[test]
fn a_folder_that_cannot_be_ported_says_so_at_once_with_one_step() {
    let lab = Lab::new();
    let path = std::env::join_paths(
        std::iter::once(lab.at("bin")).chain(std::env::split_paths(&tool_path())),
    )
    .unwrap();
    let steps = |dir: &Path| -> Vec<String> {
        guide::check(dir, &path)
            .into_iter()
            .map(|p| p.step)
            .collect()
    };
    let dir = lab.at("plain");
    fs::create_dir(&dir).unwrap();
    assert_eq!(steps(&dir), ["git init"]);
    git(&dir, &["init", "-q"]);
    assert!(steps(&dir)[0].contains("git commit"));
    fs::create_dir(dir.join("inner")).unwrap();
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "one"]);
    assert!(steps(&dir).is_empty());
    assert!(steps(&dir.join("inner"))[0].starts_with("Choose "));
    let none = guide::check(&dir, std::ffi::OsStr::new("/nonexistent"));
    assert_eq!(none.len(), 2);
    assert!(none[0].step.contains("cargo install rust-anything"));

    let mut form = Form::default();
    let task = form.update(Message::Port(Action::Folder(Some(lab.at("bin")))));
    finish(&mut form, task);
    assert!(form.problems.iter().any(|p| p.step == "git init"));
    assert!(shows(&form, "git init"));
}

#[test]
fn projects_are_listed_approved_one_by_one_and_measured_in_turn() {
    let mut lab = Lab::new();
    let good = lab.project("good", &["true"]);
    let bad = lab.project("bad", &["false"]);
    let last = lab.project("last", &["true"]);
    let quiet = lab.project("quiet", &["true"]);
    let found = |c: &str| json!({ "commands": [{ "command": [c], "from": "package.json" }] });
    lab.listed(&[
        (&good, found("true")),
        (&bad, found("false")),
        (&last, json!({})),
        (&quiet, found("true")),
    ]);
    lab.act(Action::Many(Act::Folder(Some(lab.at("work")))));
    assert!(shows(&lab.form, "Not measured yet") && shows(&lab.form, "not measured yet"));
    assert!(lab.calls("worth-it").is_empty());
    let stale = "These classes are for a target of 1.30x. Look again for another target.";
    assert!(!shows(&lab.form, stale));
    lab.act(Action::Target("2".into()));
    assert!(shows(&lab.form, stale));
    lab.act(Action::Target("1.3".into()));
    for root in [&good, &bad, &last, &quiet] {
        lab.act(Action::Many(Act::Pick(root.clone(), true)));
    }
    lab.act(Action::Many(Act::Sheet));
    let sheet = lab.form.many.sheet.clone().unwrap();
    assert_eq!(
        sheet.iter().map(|o| o.command.as_str()).collect::<Vec<_>>(),
        ["true", "false", "", "true"]
    );
    assert!(sheet.iter().all(|o| !o.approved));
    for root in [&good, &bad, &last, &quiet] {
        assert!(shows(&lab.form, &root.display().to_string()));
    }
    lab.act(Action::Many(Act::Start));
    assert!(lab.calls("worth-it").is_empty() && lab.form.many.batch.is_empty());
    lab.act(Action::Many(Act::Approve(2, true)));
    assert!(!lab.form.many.sheet.as_ref().unwrap()[2].approved);
    lab.act(Action::Many(Act::Approve(0, true)));
    lab.act(Action::Many(Act::Command(0, "pwd".into())));
    assert!(!lab.form.many.sheet.as_ref().unwrap()[0].approved);
    for (i, command) in [(0, "true"), (1, "false"), (2, "true")] {
        lab.act(Action::Many(Act::Command(i, command.into())));
        lab.act(Action::Many(Act::Approve(i, true)));
    }
    lab.act(Action::Many(Act::Start));
    let steps: Vec<_> = lab.form.many.batch.iter().map(|(_, s)| s.clone()).collect();
    assert_eq!(steps[0], Step::Done);
    assert!(matches!(&steps[1], Step::Failed(why) if why.contains("workload failed")));
    assert_eq!(steps[2], Step::Done);
    assert_eq!((steps.len(), lab.calls("worth-it").len()), (3, 3));
    let again = lab.calls("projects").pop().unwrap();
    assert_eq!(again.matches("--results").count(), 2);
    assert!(!lab.form.occupied());
}

#[test]
fn stopping_the_measurements_ends_this_one_and_skips_the_rest() {
    let mut lab = Lab::new();
    let a = lab.project("a", &["sleep", "47"]);
    let b = lab.project("b", &["true"]);
    lab.listed(&[
        (&a, json!({ "commands": [{ "command": ["sleep", "47"] }] })),
        (&b, json!({ "commands": [{ "command": ["true"] }] })),
    ]);
    lab.act(Action::Many(Act::Folder(Some(lab.at("work")))));
    for root in [a, b] {
        lab.act(Action::Many(Act::Pick(root, true)));
    }
    lab.act(Action::Many(Act::Sheet));
    lab.act(Action::Many(Act::Approve(0, true)));
    lab.act(Action::Many(Act::Approve(1, true)));
    let task = lab.form.update(Message::Port(Action::Many(Act::Start)));
    let pid = wait_for(&lab.at("bin/pid"));
    lab.act(Action::Stop);
    finish(&mut lab.form, task);
    assert!(lab.form.many.batch.iter().all(|(_, s)| *s == Step::Stopped));
    assert!(ended(&pid));
    assert_eq!(lab.calls("worth-it").len(), 1);
}

#[test]
fn a_damaged_result_is_named_and_not_passed_on() {
    let mut lab = Lab::new();
    let root = lab.one("true");
    lab.act(Action::Measure);
    let file = store::results(&lab.at("data/results")).files[0].1.clone();
    fs::write(&file, "{\"schema\"").unwrap();
    lab.listed(&[(&root, json!({}))]);
    lab.act(Action::Many(Act::Folder(Some(lab.at("work")))));
    assert!(!lab.calls("projects")[0].contains("--results"));
    assert!(lab.form.many.list.as_ref().unwrap().damaged[0].contains("damaged"));
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"schema\"");
}

#[test]
fn the_queue_ports_in_turn_and_a_failure_does_not_stop_it() {
    let mut lab = Lab::new();
    let root = lab.queue_of(&["wrong", "right", "task"]);
    lab.port_answer("wrong", "mismatch", 3);
    lab.port_answer("right", "passed", 4);
    lab.port_answer("task", "waiting_for_port", 0);
    for text in [
        root.display().to_string().as_str(),
        "right (calc.py)",
        "true",
        "Task only",
    ] {
        assert!(shows(&lab.form, text), "{text}");
    }
    lab.act(Action::Queue(Q::Start));
    assert!(lab.form.queue.items.is_empty() && lab.calls("go").is_empty());
    lab.act(Action::Queue(Q::Approve(true)));
    lab.act(Action::Queue(Q::Tool("codex")));
    assert!(!lab.form.queue.sheet.as_ref().unwrap().approved);
    lab.act(Action::Queue(Q::Tool("")));
    lab.act(Action::Queue(Q::Approve(true)));
    lab.act(Action::Queue(Q::Start));
    assert_eq!(
        lab.states(),
        [State::Failed, State::Matched, State::Prepared]
    );
    let items = lab.form.queue.items.clone();
    assert!(
        items[0].reason.starts_with("Replay mismatch."),
        "{}",
        items[0].reason
    );
    let copies: std::collections::BTreeSet<_> =
        items.iter().map(|i| i.dir.clone().unwrap()).collect();
    assert_eq!(copies.len(), 3);
    assert!(items.iter().all(|i| i.unchanged == Some(true)));
    assert!(!lab.form.occupied() && lab.form.page == Page::Runs);
    assert!(shows(
        &lab.form,
        "Each port is checked alone in its own copy. The ports are not tested together."
    ));
    assert_eq!(queue::Queue::load(&lab.at("data")).items, items);

    lab.act(Action::Queue(Q::Ask(Some(Which::One(0)))));
    assert!(copies.iter().all(|d| d.exists()));
    lab.act(Action::Queue(Q::Discard));
    assert!(!items[0].dir.as_ref().unwrap().exists() && items[1].dir.as_ref().unwrap().exists());
    lab.act(Action::Queue(Q::Discard));
    assert!(items[1].dir.as_ref().unwrap().exists());
    lab.act(Action::Queue(Q::Ask(Some(Which::All))));
    lab.act(Action::Queue(Q::Discard));
    assert!(copies.iter().all(|d| !d.exists()));
    assert_eq!(fs::read_dir(lab.at("trash")).unwrap().count(), 3);
    assert!(root.join("calc.py").is_file());
}

#[test]
fn a_match_for_another_function_with_the_same_name_is_not_a_match() {
    let mut lab = Lab::new();
    lab.queue_of(&["score"]);
    fs::write(
        lab.at("bin/go-score.json"),
        json!({ "stage": "passed", "cases": 4, "matched": 4,
                "pick": { "function": "score", "file": "elsewhere.py" } })
        .to_string(),
    )
    .unwrap();
    lab.act(Action::Queue(Q::Approve(true)));
    lab.act(Action::Queue(Q::Start));
    assert_eq!(lab.states(), [State::Failed]);
    assert!(lab.form.queue.items[0].reason.contains("another function"));
}

#[test]
fn a_project_that_changed_during_the_run_is_not_called_unchanged() {
    let mut lab = Lab::new();
    let root = lab.queue_of(&["score"]);
    lab.port_answer("score", "passed", 4);
    let script = lab.at("touch.sh");
    fs::write(&script, format!("echo x >> '{}/calc.py'\n", root.display())).unwrap();
    lab.form.queue.sheet.as_mut().unwrap().items[0].3 = format!("sh '{}'", script.display());
    lab.act(Action::Queue(Q::Approve(true)));
    lab.act(Action::Queue(Q::Start));
    assert_eq!(lab.form.queue.items[0].unchanged, Some(false));
    assert!(!shows(
        &lab.form,
        "Your project was not changed: Git shows the same commit and files as before."
    ));
}

#[test]
fn stop_one_goes_on_and_stop_all_does_not() {
    for all in [false, true] {
        let mut lab = Lab::new();
        lab.queue_of(&["slow", "next"]);
        lab.port_answer("slow", "passed", 4);
        lab.port_answer("next", "passed", 4);
        let sheet = lab.form.queue.sheet.as_mut().unwrap();
        sheet.items[0].3 = "sleep 47".into();
        lab.act(Action::Queue(Q::Approve(true)));
        let task = lab.form.update(Message::Port(Action::Queue(Q::Start)));
        let pid = wait_for(&lab.at("bin/pid"));
        let saved = queue::Queue::load(&lab.at("data"));
        assert_eq!(saved.items[0].state, State::Interrupted);
        assert_eq!(saved.items[1].state, State::Stopped);
        assert!(saved.running().is_none());
        lab.act(Action::Queue(if all { Q::StopAll } else { Q::StopOne(0) }));
        finish(&mut lab.form, task);
        assert!(ended(&pid));
        let next = if all { State::Stopped } else { State::Matched };
        assert_eq!(lab.states(), [State::Stopped, next]);
        assert!(lab.form.queue.items[0].dir.as_ref().unwrap().is_dir());
    }
}

#[test]
fn only_run_folders_are_discarded_and_a_missing_trash_keeps_the_copy() {
    let lab = Lab::new();
    let runs = lab.at("data/ports");
    let copy = runs.join("port-one");
    fs::create_dir_all(&copy).unwrap();
    let outside = lab.at("port-outside");
    fs::create_dir(&outside).unwrap();
    fs::create_dir(runs.join("notes")).unwrap();
    std::os::unix::fs::symlink(&outside, runs.join("port-link")).unwrap();
    let gone = |dir: &Path| fs::remove_dir_all(dir).map_err(|e| e.to_string());
    for wrong in [
        outside.clone(),
        runs.clone(),
        runs.join("notes"),
        runs.join("port-link"),
        runs.join("port-one/.."),
        runs.join("port-one/../../../port-outside"),
    ] {
        assert!(
            queue::discard(&runs, &wrong, gone).is_err(),
            "{}",
            wrong.display()
        );
    }
    assert!(outside.is_dir() && copy.is_dir());
    let err = queue::discard(&runs, &copy, |_| Err("no trash here".into())).unwrap_err();
    assert!(err.contains("was kept") && err.contains("no trash here"));
    assert!(queue::discard(&runs, &copy, |_| Ok(())).is_err());
    assert!(copy.is_dir());
    queue::discard(&runs, &copy, gone).unwrap();
    assert!(!copy.exists());
}

#[test]
fn a_damaged_queue_is_kept_and_reported() {
    let lab = Lab::new();
    let data = lab.at("data");
    fs::create_dir(&data).unwrap();
    fs::write(data.join("queue.json"), "{").unwrap();
    let queue = queue::Queue::load(&data);
    assert!(queue.items.is_empty() && queue.note.contains("damaged"));
    assert_eq!(fs::read_to_string(data.join("queue.json")).unwrap(), "{");
}

#[test]
fn a_first_visit_opens_the_guide_and_its_steps_follow_the_facts() {
    let run = RunEntry {
        stage: "waiting_for_port".into(),
        ..Default::default()
    };
    assert_eq!(guide::landing(&[], false), Page::Assess);
    assert_eq!(guide::landing(&[], true), Page::Port);
    assert_eq!(
        guide::landing(std::slice::from_ref(&run), false),
        Page::Port
    );

    let mut lab = Lab::new();
    lab.form = Form {
        data: lab.form.data.clone(),
        tool: lab.form.tool.clone(),
        ..Default::default()
    }
    .arrive();
    let done = |f: &Form| f.guide_steps().map(|s| s.2);
    assert!(shows(&lab.form, "Start here"));
    assert_eq!(done(&lab.form), [false; 5]);
    lab.form.found = vec![("rust-anything", "a".into()), ("git", "b".into())];
    assert_eq!(done(&lab.form), [true, false, false, false, false]);
    lab.one("true");
    lab.form.problems.clear();
    assert_eq!(done(&lab.form), [true, true, true, false, false]);
    lab.act(Action::Measure);
    assert_eq!(done(&lab.form), [true, true, true, true, false]);
    lab.form.runs = vec![run];
    assert_eq!(done(&lab.form), [true; 5]);
    lab.act(Action::Guide(false));
    assert!(lab.form.guide_skipped && shows(&lab.form, "Show the guide"));
    lab.act(Action::Guide(true));
    assert!(shows(&lab.form, "You have done every step"));
}

#[test]
#[ignore = "requires Git, Python 3 and a RUST_ANYTHING_BIN that has the projects command"]
fn the_real_cli_lists_measures_and_stops() {
    let mut lab = Lab::new();
    lab.form.tool = Some(std::env::var_os("RUST_ANYTHING_BIN").unwrap().into());
    let root = lab.project("shop", &["python3", "main.py"]);
    fs::write(
        root.join("main.py"),
        "from calc import score\nfor i in range(400000):\n    score('hello world %d' % i)\n",
    )
    .unwrap();
    fs::write(root.join("calc.py"), "def score(s: str) -> int:\n    total = 0\n    for ch in s:\n        total += ord(ch) % 7\n    return total\n").unwrap();
    fs::write(
        root.join("wait.py"),
        "import os, time\nopen('../pid', 'w').write(str(os.getpid()))\ntime.sleep(47)\n",
    )
    .unwrap();
    for made in ["profile.json", "worth-it.json"] {
        fs::remove_file(root.join(made)).unwrap();
    }
    git(&root, &["add", "."]);
    git(&root, &["commit", "-qm", "two"]);
    lab.act(Action::Many(Act::Folder(Some(lab.at("work")))));
    assert_eq!(lab.form.many.error, "");
    let row = lab.form.many.list.as_ref().unwrap().projects[0].clone();
    assert_eq!(
        (row.class, row.measured.is_some()),
        (Class::NotMeasured, false)
    );
    assert_eq!(row.root, root);

    lab.act(Action::Many(Act::Pick(root.clone(), true)));
    lab.act(Action::Many(Act::Sheet));
    lab.act(Action::Many(Act::Command(0, "python3 main.py".into())));
    lab.act(Action::Many(Act::Approve(0, true)));
    lab.act(Action::Many(Act::Start));
    assert_eq!(lab.form.many.batch[0].1, Step::Done);
    let row = lab.form.many.list.as_ref().unwrap().projects[0].clone();
    println!("{row:#?}");
    assert!(row.current && row.class == Class::Recommended);
    assert_eq!(row.candidates[0].name, "score");
    assert_eq!(row.command(), "python3 main.py");

    lab.act(Action::Many(Act::Single(root.clone())));
    lab.act(Action::Workload("python3 wait.py".into()));
    lab.act(Action::Trust(true));
    let task = lab.form.update(Message::Port(Action::Measure));
    let pid = wait_for(&lab.at("work/pid"));
    lab.act(Action::Stop);
    finish(&mut lab.form, task);
    assert!(ended(&pid), "the workload outlived Stop");
    assert!(lab.form.assess.error.contains("You stopped"));
}
