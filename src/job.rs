use std::io;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
#[cfg(unix)]
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

pub const STOPPED: &str = "Run stopped";
#[cfg(unix)]
const GRACE: Duration = Duration::from_secs(3);

#[derive(Clone, Default)]
pub struct Job(Arc<Inner>);

#[derive(Default)]
struct Inner {
    stopped: AtomicBool,
    pids: Mutex<Vec<u32>>,
}

impl Job {
    pub fn stopped(&self) -> bool {
        self.0.stopped.load(SeqCst)
    }

    pub fn check(&self) -> io::Result<()> {
        if self.stopped() {
            Err(io::Error::other(STOPPED))
        } else {
            Ok(())
        }
    }

    fn pids(&self) -> MutexGuard<'_, Vec<u32>> {
        self.0.pids.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn track(&self, pid: u32, on: bool) {
        if on {
            self.pids().push(pid);
            if self.stopped() {
                end(&[pid]);
            }
        } else {
            self.pids().retain(|p| *p != pid);
        }
    }

    pub fn stop(&self) {
        self.0.stopped.store(true, SeqCst);
        let pids = self.pids().clone();
        end(&pids);
    }

    pub fn stop_in_background(&self) {
        let job = self.clone();
        std::thread::spawn(move || job.stop());
    }

    pub fn wait(&self, child: Child) -> io::Result<Output> {
        let pid = child.id();
        self.track(pid, true);
        let out = child.wait_with_output();
        self.track(pid, false);
        self.check()?;
        out
    }

    pub fn run(&self, cmd: &mut Command) -> io::Result<Output> {
        self.check()?;
        self.wait(cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?)
    }
}

#[cfg(unix)]
fn groups(roots: &[u32]) -> BTreeSet<i32> {
    let table = super::process("ps")
        .args(["-A", "-o", "pid=,ppid=,pgid="])
        .stdin(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let rows: Vec<[i32; 3]> = table
        .lines()
        .filter_map(|l| {
            let mut n = l.split_whitespace().map(|w| w.parse::<i32>());
            Some([n.next()?.ok()?, n.next()?.ok()?, n.next()?.ok()?])
        })
        .collect();
    let mut tree: BTreeSet<i32> = roots
        .iter()
        .filter_map(|p| i32::try_from(*p).ok())
        .collect();
    let mut found = tree.clone();
    loop {
        let before = tree.len();
        for [pid, parent, group] in &rows {
            if tree.contains(parent) && tree.insert(*pid) {
                found.insert(*group);
            }
        }
        if tree.len() == before {
            break;
        }
    }
    let own = unsafe { libc::getpgrp() };
    found.retain(|g| *g > 1 && *g != own);
    found
}

#[cfg(unix)]
fn end(roots: &[u32]) {
    if roots.is_empty() {
        return;
    }
    let groups = groups(roots);
    let send = |signal| {
        groups
            .iter()
            .filter(|g| unsafe { libc::kill(-**g, signal) } == 0)
            .count()
    };
    send(libc::SIGTERM);
    let start = Instant::now();
    while start.elapsed() < GRACE {
        if send(0) == 0 {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    send(libc::SIGKILL);
}

#[cfg(windows)]
fn end(roots: &[u32]) {
    for pid in roots {
        let _ = super::process("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .status();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::path::Path;

    fn alive(pid: i32) -> bool {
        unsafe { libc::kill(pid, 0) == 0 }
    }

    fn pid_in(path: &Path) -> i32 {
        loop {
            if let Some(pid) = std::fs::read_to_string(path)
                .ok()
                .and_then(|s| s.trim().parse().ok())
            {
                return pid;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn gone(pid: i32) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if !alive(pid) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        unsafe { libc::kill(pid, libc::SIGKILL) };
        false
    }

    #[test]
    fn stop_ends_a_running_step() {
        let job = Job::default();
        let started = Instant::now();
        let worker = {
            let job = job.clone();
            std::thread::spawn(move || job.run(super::super::process("sleep").arg("30")))
        };
        while job.pids().is_empty() {
            std::thread::sleep(Duration::from_millis(10));
        }
        job.stop();
        assert_eq!(worker.join().unwrap().unwrap_err().to_string(), STOPPED);
        assert!(started.elapsed() < Duration::from_secs(10));
        assert!(job.run(&mut super::super::process("true")).is_err());
    }

    #[test]
    fn stop_ends_a_workload_that_left_the_process_group() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("pid");
        let job = Job::default();
        let script = format!("set -m; sleep 47 & echo $! > '{}'; wait", note.display());
        let worker = {
            let job = job.clone();
            std::thread::spawn(move || job.run(super::super::process("sh").args(["-c", &script])))
        };
        let pid = pid_in(&note);
        assert_eq!(unsafe { libc::getpgid(pid) }, pid);
        job.stop();
        assert!(worker.join().unwrap().is_err());
        assert!(gone(pid), "the workload is still running");
    }

    #[test]
    fn a_program_that_ignores_the_first_request_is_ended() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("pid");
        let job = Job::default();
        let script = format!(
            "trap '' TERM; echo $$ > '{}'; while :; do sleep 0.1; done",
            note.display()
        );
        let worker = {
            let job = job.clone();
            std::thread::spawn(move || job.run(super::super::process("sh").args(["-c", &script])))
        };
        let pid = pid_in(&note);
        job.stop();
        assert!(worker.join().unwrap().is_err());
        assert!(gone(pid));
    }

    #[test]
    fn stopping_one_job_leaves_another_alone() {
        let (one, two) = (Job::default(), Job::default());
        one.stop();
        assert!(one.stopped() && !two.stopped());
        assert!(two.run(&mut super::super::process("true")).is_ok());
    }
}
