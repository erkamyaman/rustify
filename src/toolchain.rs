//! Checks that Cargo and rustc can run before a step that compiles. A rustup shim can sit on PATH
//! with no default toolchain, which `which` alone cannot see.
use super::*;
use std::ffi::OsStr;
use std::io::Read;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(20);

const INSTALL: &str = "Install Rust from https://rustup.rs, then restart Rustify.";

/// Cargo and rustc must both answer `--version` with the PATH Rustify gives its child processes.
/// `cwd` is a folder that holds no project, so a `rust-toolchain` file cannot start a download.
pub fn check(path: &OsStr, cwd: &Path) -> Result<(), String> {
    for name in ["cargo", "rustc"] {
        let exe = which_in(name, path)
            .ok_or_else(|| format!("{name} was not found on PATH. {INSTALL}"))?;
        probe(name, &exe, path, cwd)?;
    }
    Ok(())
}

fn probe(name: &str, exe: &Path, path: &OsStr, cwd: &Path) -> Result<(), String> {
    let mut child = process(exe)
        .arg("--version")
        .current_dir(cwd)
        .env("PATH", path)
        .env("RUSTUP_AUTO_INSTALL", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            format!("{name} could not start ({e}). Run {name} --version in a terminal to see why.")
        })?;
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    if let Some(mut s) = child.stderr.take() {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = s.by_ref().take(4096).read_to_end(&mut bytes);
            let _ = std::io::copy(&mut s, &mut std::io::sink());
            let _ = tx.send(bytes);
        });
    } else {
        let _ = tx.send(Vec::new());
    }
    track(pid, true);
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if stop_requested() => break None,
            Ok(None) if started.elapsed() > WAIT => break None,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => break None,
        }
    };
    track(pid, false);
    let Some(status) = status else {
        kill_tree(pid);
        let _ = child.kill();
        let _ = child.wait();
        return Err(if stop_requested() {
            STOPPED.into()
        } else {
            format!(
                "{name} did not answer within {} seconds. Run {name} --version in a terminal to see why.",
                WAIT.as_secs()
            )
        });
    };
    if status.success() {
        return Ok(());
    }
    let bytes = match rx.recv_timeout(Duration::from_millis(200)) {
        Ok(b) => b,
        Err(_) => {
            kill_tree(pid);
            rx.recv_timeout(Duration::from_millis(200))
                .unwrap_or_default()
        }
    };
    let err = String::from_utf8_lossy(&bytes).into_owned();
    Err(explain(name, &err))
}

/// Turn a failed `--version` into one actionable sentence.
fn explain(name: &str, stderr: &str) -> String {
    let low = stderr.to_lowercase();
    if low.contains("no default is configured")
        || low.contains("no default toolchain")
        || low.contains("no override and no default")
        || low.contains("is not installed")
        || low.contains("toolchain") && low.contains("not installed")
    {
        return format!(
            "{name} is a rustup shim with no Rust toolchain behind it. Run rustup default stable in a terminal, then try again. Preparing a task does not need one."
        );
    }
    let first = stderr
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("it exited without a message");
    let first: String = first.chars().take(200).collect();
    format!(
        "{name} --version failed: {first}. Fix the Rust installation, then try again. Preparing a task does not need it."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(dir: &Path, name: &str, exit: i32, stderr: &str) {
        #[cfg(windows)]
        {
            let body = format!("@echo off\r\necho {stderr} 1>&2\r\nexit /b {exit}\r\n");
            fs::write(dir.join(format!("{name}.cmd")), body).unwrap();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let p = dir.join(name);
            fs::write(&p, format!("#!/bin/sh\necho '{stderr}' >&2\nexit {exit}\n")).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn run(dir: &Path) -> Result<(), String> {
        let path = std::env::join_paths([dir]).unwrap();
        check(&path, dir)
    }

    #[test]
    fn working_toolchain_passes() {
        let _guard = crate::TRACKED.lock().unwrap_or_else(|e| e.into_inner());
        let d = tempfile::tempdir().unwrap();
        fake(d.path(), "cargo", 0, "");
        fake(d.path(), "rustc", 0, "");
        assert_eq!(run(d.path()), Ok(()));
    }

    #[test]
    fn missing_cargo_or_rustc_says_how_to_install() {
        let _guard = crate::TRACKED.lock().unwrap_or_else(|e| e.into_inner());
        let d = tempfile::tempdir().unwrap();
        let err = run(d.path()).unwrap_err();
        assert!(
            err.contains("cargo was not found") && err.contains("rustup.rs"),
            "{err}"
        );
        fake(d.path(), "cargo", 0, "");
        let err = run(d.path()).unwrap_err();
        assert!(err.contains("rustc was not found"), "{err}");
    }

    #[test]
    fn shim_without_default_toolchain_is_named() {
        let _guard = crate::TRACKED.lock().unwrap_or_else(|e| e.into_inner());
        let d = tempfile::tempdir().unwrap();
        fake(
            d.path(),
            "cargo",
            1,
            "error: rustup could not choose a version of cargo to run, because one was not specified explicitly, and no default is configured.",
        );
        fake(d.path(), "rustc", 0, "");
        let err = run(d.path()).unwrap_err();
        assert!(
            err.contains("rustup default stable") && err.contains("shim"),
            "{err}"
        );
        assert!(err.contains("Preparing a task does not need one"), "{err}");
    }

    #[test]
    fn other_failures_show_the_first_line() {
        let msg = explain("rustc", "\n  boom: broken install\nsecond line\n");
        assert!(
            msg.starts_with("rustc --version failed: boom: broken install."),
            "{msg}"
        );
        assert!(explain("cargo", "").contains("exited without a message"));
        let long = "x".repeat(1000);
        assert!(explain("cargo", &long).len() < 400);
    }

    #[test]
    fn non_utf8_error_text_does_not_panic() {
        let _guard = crate::TRACKED.lock().unwrap_or_else(|e| e.into_inner());
        let d = tempfile::tempdir().unwrap();
        fake(d.path(), "cargo", 1, "bad");
        fake(d.path(), "rustc", 0, "");
        assert!(run(d.path()).is_err());
        assert!(!explain("cargo", &String::from_utf8_lossy(&[0xff, 0xfe, b'x'])).is_empty());
    }

    #[test]
    fn a_directory_with_spaces_works() {
        let _guard = crate::TRACKED.lock().unwrap_or_else(|e| e.into_inner());
        let d = tempfile::tempdir().unwrap();
        let spaced = d.path().join("my tools");
        fs::create_dir(&spaced).unwrap();
        fake(&spaced, "cargo", 0, "");
        fake(&spaced, "rustc", 0, "");
        assert_eq!(run(&spaced), Ok(()));
    }

    #[cfg(unix)]
    #[test]
    fn large_output_does_not_deadlock_toolchain_probe() {
        use std::os::unix::fs::PermissionsExt;
        let _guard = crate::TRACKED.lock().unwrap_or_else(|e| e.into_inner());
        let d = tempfile::tempdir().unwrap();
        let cargo = d.path().join("cargo");
        fs::write(
            &cargo,
            "#!/bin/sh\necho 'broken toolchain' >&2\ns='xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx'\ni=0\nwhile [ $i -lt 3000 ]; do echo \"$s\" >&2; i=$((i+1)); done\nexit 1\n",
        )
        .unwrap();
        fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).unwrap();
        fake(d.path(), "rustc", 0, "");
        let err = run(d.path()).unwrap_err();
        assert!(err.contains("broken toolchain"), "{err}");
    }
}
