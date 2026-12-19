use super::*;
use iced::widget::{column, row};

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub what: String,
    pub step: String,
}

fn problem(what: &str, step: impl Into<String>) -> Problem {
    Problem {
        what: what.into(),
        step: step.into(),
    }
}

pub fn check(dir: &Path, path: &std::ffi::OsStr) -> Vec<Problem> {
    let mut found = Vec::new();
    if which_in("rust-anything", path).is_none() {
        found.push(problem(
            "Rust Anything was not found.",
            install_hint("rust-anything"),
        ));
    }
    let Some(git) = which_in("git", path) else {
        found.push(problem("Git was not found.", install_hint("git")));
        return found;
    };
    if !dir.is_dir() {
        found.push(problem(
            "This is not a folder.",
            "Choose the project's folder.",
        ));
        return found;
    }
    let ask = |args: &[&str]| {
        process(&git)
            .current_dir(dir)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    if !dir.join(".git").exists() {
        found.push(match ask(&["rev-parse", "--show-toplevel"]) {
            Some(top) if !top.is_empty() => problem(
                "This folder is inside a larger Git project. A port needs the project's main folder.",
                format!("Choose {top}"),
            ),
            _ => problem(
                "This is not a Git project. A port works on a copy of a Git commit.",
                "git init",
            ),
        });
    } else if ask(&["rev-parse", "--verify", "-q", "HEAD"]).is_none() {
        found.push(if is_linked_worktree(dir) {
            problem(
                "This linked worktree has no commit Git can read. Its main repository may have moved.",
                "git worktree repair",
            )
        } else {
            problem(
                "This Git project has no commit yet. A port works on a copy of a commit.",
                "git add -A && git commit -m \"First commit\"",
            )
        });
    }
    found
}

pub fn landing(runs: &[RunEntry], skipped: bool) -> Page {
    if runs.is_empty() && !skipped {
        Page::Assess
    } else {
        Page::Port
    }
}

impl Form {
    pub fn guide_steps(&self) -> [(&'static str, String, bool); 5] {
        let tools = self.has("rust-anything") && self.has("git");
        let chosen = self.source.is_some() || self.many.folder.is_some();
        let looked = self.many.list.is_some()
            || self.source.is_some() && !self.snapshot_pending && self.problems.is_empty();
        let measured = self.assess.measured.is_some()
            || self
                .many
                .list
                .iter()
                .flat_map(|l| &l.projects)
                .any(|p| p.current);
        let prepared = self
            .runs
            .iter()
            .any(|r| !matches!(r.stage.as_str(), "" | "setup" | "thin"));
        [
            (
                "Find the tools",
                if tools {
                    "Rust Anything and Git were found.".into()
                } else {
                    "Rust Anything and Git are needed. Open Tools to see what is missing.".into()
                },
                tools,
            ),
            (
                "Choose a folder",
                "One project, or a folder that holds several.".into(),
                chosen,
            ),
            (
                "Look",
                "Rustify checks Git and the tools, and lists your projects. It runs none of their code.".into(),
                looked,
            ),
            (
                "Measure",
                "Enter a command that does real work. You approve it before it runs.".into(),
                measured,
            ),
            (
                "Prepare a task",
                "Task only records the original in a copy and writes TASK.md. It needs no account."
                    .into(),
                prepared,
            ),
        ]
    }

    pub fn guide(&self) -> Element<'_, Message> {
        let d = self.display;
        let steps = self.guide_steps();
        let now = steps.iter().position(|s| !s.2);
        let mut body = column![
            row![
                d.label(if now.is_none() {
                    "You have done every step"
                } else {
                    "Start here"
                })
                .width(FILL),
                button(
                    d.text(if now.is_none() { "Close" } else { "Skip" })
                        .size(d.px(14))
                )
                .padding([6, 12])
                .style(key(false, false))
                .on_press(Message::Port(Action::Guide(false)))
            ]
            .align_y(Alignment::Center)
        ]
        .spacing(12);
        for (i, (title, detail, done)) in steps.into_iter().enumerate() {
            let current = now == Some(i);
            let mut line = row![
                d.text(format!("{:02}", i + 1))
                    .size(d.px(14))
                    .font(Font::with_name("IBM Plex Mono"))
                    .color(if current { MELON } else { DUST }),
                column![
                    d.text(title).font(d.bold()).size(d.px(15)),
                    d.text(detail).size(d.px(14)).color(DUST)
                ]
                .spacing(3)
                .width(FILL),
            ]
            .spacing(16)
            .align_y(Alignment::Center);
            let step = |label: &'static str, action: Action| {
                button(d.text(label).size(d.px(14)))
                    .padding([7, 12])
                    .style(key(false, false))
                    .on_press(Message::Port(action))
            };
            line = match i {
                0 if !done => line.push(step("Open Tools", Action::Page(Page::Tools))),
                1 if !done => line.push(step("One project", Action::Browse)).push(step(
                    "Several projects",
                    Action::Many(projects::Act::Browse),
                )),
                4 if !done && self.source.is_some() && self.problems.is_empty() => line.push(step(
                    "Prepare a task",
                    Action::PortThis(
                        self.source.clone().unwrap_or_default(),
                        self.workload.clone(),
                        String::new(),
                    ),
                )),
                _ => line,
            };
            line = line.push(
                d.text(if done {
                    "Done"
                } else if current {
                    "Now"
                } else {
                    "To do"
                })
                .size(d.px(13))
                .color(if current { MELON } else { DUST })
                .width(46),
            );
            body = body.push(line);
        }
        container(body)
            .padding(20)
            .width(FILL)
            .style(surface)
            .into()
    }

    pub fn problems_view(&self) -> Option<Element<'_, Message>> {
        let d = self.display;
        if self.problems.is_empty() {
            return None;
        }
        let mut body = column![].spacing(8);
        for p in &self.problems {
            body = body.push(
                row![
                    column![
                        d.text(&p.what).size(d.px(14)).color(MELON),
                        d.text(&p.step)
                            .size(d.px(13))
                            .font(Font::with_name("IBM Plex Mono"))
                            .color(DUST)
                    ]
                    .spacing(3)
                    .width(FILL),
                    button(d.text("Copy").size(d.px(13)))
                        .padding([6, 10])
                        .style(key(false, false))
                        .on_press(Message::Port(Action::CopyText(p.step.clone()))),
                    button(d.text("Check again").size(d.px(13)))
                        .padding([6, 10])
                        .style(key(false, false))
                        .on_press(Message::Port(Action::Recheck))
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }
        Some(body.into())
    }
}
