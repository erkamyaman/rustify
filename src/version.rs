//! Which Rust Anything Rustify found, and whether Rustify can use it. The probe runs `--version`
//! on a background thread, never the adapter or a workload, and gives up after a few seconds.
use super::*;
use std::time::{Duration, Instant};

/// Oldest release with the whole-app commands and `profile` that Rustify calls.
pub const MIN: (u64, u64, u64) = (6, 1, 0);
/// Newest major release Rustify was tested with.
const TESTED_MAJOR: u64 = 6;
const WAIT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Status {
    #[default]
    Checking,
    Missing,
    /// The executable ran but did not exit cleanly or did not answer in time.
    Failed(String),
    /// It answered with text that holds no version number.
    Unrecognized(String),
    Supported(String),
    /// Older than `MIN`.
    TooOld(String),
    /// A major release newer than the ones Rustify was tested with.
    Newer(String),
}

impl Status {
    pub fn version(&self) -> Option<&str> {
        match self {
            Status::Supported(v) | Status::TooOld(v) | Status::Newer(v) => Some(v),
            _ => None,
        }
    }

    /// Plain explanation shown under the version, or None when everything is fine.
    pub fn warning(&self) -> Option<String> {
        let (a, b, c) = MIN;
        match self {
            Status::Checking | Status::Supported(_) => None,
            Status::Missing => None,
            Status::Failed(why) => Some(format!(
                "Rust Anything did not report a version ({why}). Run rust-anything --version in a terminal to see why."
            )),
            Status::Unrecognized(text) => Some(format!(
                "Rust Anything answered \"{text}\", which is not a version Rustify recognizes. Whole apps and Assess need {a}.{b}.{c} or newer; check with rust-anything analyze --help."
            )),
            Status::TooOld(v) => Some(format!(
                "Rust Anything {v} is older than {a}.{b}.{c}. Whole apps and Assess may fail. Install a newer release or use the one bundled with Rustify."
            )),
            Status::Newer(v) => Some(format!(
                "Rust Anything {v} is newer than the {TESTED_MAJOR}.x releases Rustify was tested with. It may still work."
            )),
        }
    }
}

fn numbers(token: &str) -> Option<(u64, u64, u64)> {
    let core = token.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((major, minor, patch))
}

/// Read `rust-anything --version` output such as `rust-anything 6.2.0`.
pub fn parse(output: &str) -> Status {
    let first = output
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let token = first
        .split_whitespace()
        .find_map(|t| numbers(t.trim_start_matches('v')).map(|n| (t.trim_start_matches('v'), n)));
    match token {
        Some((text, n)) if n < MIN => Status::TooOld(text.into()),
        Some((text, (major, ..))) if major > TESTED_MAJOR => Status::Newer(text.into()),
        Some((text, _)) => Status::Supported(text.into()),
        None => Status::Unrecognized(first.chars().take(60).collect()),
    }
}

/// Run `exe --version` and classify the answer. Blocks for at most `WAIT`.
pub fn check(exe: &Path, path: &std::ffi::OsStr) -> Status {
    use std::io::Read;
    let mut child = match process(exe)
        .arg("--version")
        .env("PATH", path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return Status::Failed(e.to_string()),
    };
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    if let Some(mut stdout) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stdout.by_ref().take(64 * 1024).read_to_end(&mut buf);
            let _ = std::io::copy(&mut stdout, &mut std::io::sink());
            let _ = tx.send(buf);
        });
    } else {
        let _ = tx.send(Vec::new());
    }
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if started.elapsed() < WAIT => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                kill_tree(pid);
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let Some(status) = status else {
        return Status::Failed(format!("no answer within {} seconds", WAIT.as_secs()));
    };
    if !status.success() {
        return Status::Failed(format!("it exited with {status}"));
    }
    let bytes = match rx.recv_timeout(Duration::from_millis(200)) {
        Ok(b) => b,
        Err(_) => {
            kill_tree(pid);
            rx.recv_timeout(Duration::from_millis(200))
                .unwrap_or_default()
        }
    };
    parse(&String::from_utf8_lossy(&bytes))
}

/// The version of the executable Rustify would launch.
pub fn probe() -> Result<Status, String> {
    Ok(match which("rust-anything") {
        Some(exe) => check(&exe, &tool_path()),
        None => Status::Missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_versions_are_read() {
        assert_eq!(
            parse("rust-anything 6.2.0\n"),
            Status::Supported("6.2.0".into())
        );
        assert_eq!(
            parse("rust-anything 6.1.0"),
            Status::Supported("6.1.0".into())
        );
        assert_eq!(
            parse("rust-anything 6.3.0-rc.1"),
            Status::Supported("6.3.0-rc.1".into())
        );
        assert_eq!(
            parse("rust-anything.exe v6.2.0\r\n"),
            Status::Supported("6.2.0".into())
        );
    }

    #[test]
    fn old_and_newer_versions_warn() {
        let old = parse("rust-anything 5.1.1");
        assert_eq!(old, Status::TooOld("5.1.1".into()));
        assert!(old.warning().unwrap().contains("older than 6.1.0"));
        assert_eq!(parse("rust-anything 6.0.9"), Status::TooOld("6.0.9".into()));
        let newer = parse("rust-anything 7.0.0");
        assert_eq!(newer, Status::Newer("7.0.0".into()));
        assert!(newer.warning().unwrap().contains("newer than the 6.x"));
    }

    #[test]
    fn unrecognized_output_is_reported_not_guessed() {
        for text in ["", "\n", "hello world", "rust-anything dev build", "6.2"] {
            let status = parse(text);
            assert!(
                matches!(status, Status::Unrecognized(_)),
                "{text:?} -> {status:?}"
            );
            assert!(
                status
                    .warning()
                    .unwrap()
                    .contains("not a version Rustify recognizes")
            );
        }
        let long = parse(&"x".repeat(500));
        let Status::Unrecognized(t) = long else {
            panic!()
        };
        assert_eq!(t.len(), 60);
    }

    #[test]
    fn missing_and_supported_need_no_warning() {
        assert_eq!(Status::Missing.warning(), None);
        assert_eq!(Status::Supported("6.2.0".into()).warning(), None);
        assert_eq!(Status::Supported("6.2.0".into()).version(), Some("6.2.0"));
        assert_eq!(Status::Missing.version(), None);
    }

    fn script(dir: &Path, body: &str) -> PathBuf {
        #[cfg(windows)]
        {
            let p = dir.join("ra.cmd");
            fs::write(&p, format!("@echo off\r\n{body}\r\n")).unwrap();
            p
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let p = dir.join("ra");
            fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
            p
        }
    }

    #[test]
    fn check_runs_only_version_and_classifies() {
        let d = tempfile::tempdir().unwrap();
        let spaced = d.path().join("my tools");
        fs::create_dir(&spaced).unwrap();
        let path = std::env::join_paths([&spaced]).unwrap();
        // The script prints the version only when called with exactly --version.
        #[cfg(windows)]
        let ok = "if \"%~1\"==\"--version\" (echo rust-anything 6.2.0) else (exit /b 9)";
        #[cfg(unix)]
        let ok = "[ \"$1\" = \"--version\" ] && echo rust-anything 6.2.0 || exit 9";
        let exe = script(&spaced, ok);
        assert_eq!(check(&exe, &path), Status::Supported("6.2.0".into()));
        let exe = script(&spaced, "exit 3");
        assert!(matches!(check(&exe, &path), Status::Failed(_)));
        let exe = script(&spaced, "echo not a version");
        assert!(matches!(check(&exe, &path), Status::Unrecognized(_)));
        assert!(matches!(
            check(&spaced.join("nothing"), &path),
            Status::Failed(_)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn large_stdout_does_not_deadlock_version_check() {
        let d = tempfile::tempdir().unwrap();
        let path = std::env::join_paths([d.path()]).unwrap();
        let exe = script(
            d.path(),
            "echo 'rust-anything 6.4.0'\ns='xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx'\ni=0\nwhile [ $i -lt 3000 ]; do echo \"$s\"; i=$((i+1)); done",
        );
        assert_eq!(check(&exe, &path), Status::Supported("6.4.0".into()));
    }
}
