//! Exercises scripts/check-package.sh, which the desktop workflow runs on each archive it just
//! built: a complete package passes, and a missing, empty, changed or unlisted file or the wrong
//! bundled engine version is rejected.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const VERSION: &str = "9.9.9";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// (destination, optional repository source) for each line of one manifest section.
fn entries(section: &str, exe: &str) -> Vec<(String, Option<String>)> {
    let text = fs::read_to_string(root().join("scripts/package-manifest.txt")).unwrap();
    let mut on = false;
    let mut out = vec![];
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.starts_with('[') {
            on = line == format!("[{section}]");
        } else if on && !line.starts_with('#') {
            let mut words = line.split_whitespace();
            let dest = words.next().unwrap().replace("{exe}", exe);
            out.push((dest, words.next().map(str::to_string)));
        }
    }
    assert!(!out.is_empty(), "no [{section}] entries");
    out
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A fake engine that reports `version` and a fake repository checkout to compare copies with.
struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new(section: &str, version: &str) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        for (dest, src) in entries(section, "") {
            let text = format!("contents of {}\n", src.as_deref().unwrap_or(&dest));
            if let Some(src) = &src {
                write(&dir.path().join("source").join(src), &text);
            }
            let file = dir.path().join("package").join(&dest);
            if dest.ends_with("rust-anything") {
                write(
                    &file,
                    &format!("#!/bin/sh\necho 'rust-anything {version}'\n"),
                );
                make_executable(&file);
            } else {
                write(&file, &text);
            }
        }
        Fixture { dir }
    }

    fn package(&self) -> PathBuf {
        self.dir.path().join("package")
    }

    fn check(&self, target: &Path, pin: &str) -> Output {
        Command::new("sh")
            .arg(root().join("scripts/check-package.sh"))
            .arg(target)
            .env("PINNED_CLI_VERSION", pin)
            .env("SOURCE_ROOT", self.dir.path().join("source"))
            .output()
            .expect("sh is needed to run scripts/check-package.sh")
    }

    /// The failure message, asserting the check failed.
    fn rejected(&self, target: &Path, pin: &str) -> String {
        let out = self.check(target, pin);
        assert!(!out.status.success(), "the check passed");
        String::from_utf8_lossy(&out.stderr).into_owned()
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(not(unix))]
fn make_executable(_: &Path) {}

#[test]
fn a_complete_package_passes() {
    let f = Fixture::new("archive", VERSION);
    let out = f.check(&f.package(), VERSION);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("OK: "));
}

#[test]
fn a_missing_file_is_named() {
    let f = Fixture::new("archive", VERSION);
    fs::remove_file(f.package().join("demo/main.py")).unwrap();
    let err = f.rejected(&f.package(), VERSION);
    assert!(err.contains("missing demo/main.py"), "{err}");
}

#[test]
fn an_empty_license_is_rejected() {
    let f = Fixture::new("archive", VERSION);
    write(&f.package().join("LobeHub-LICENSE.txt"), "");
    let err = f.rejected(&f.package(), VERSION);
    assert!(err.contains("LobeHub-LICENSE.txt is empty"), "{err}");
}

#[test]
fn a_copy_that_differs_from_the_repository_is_rejected() {
    let f = Fixture::new("archive", VERSION);
    write(&f.package().join("OFL-PlexMono.txt"), "truncated");
    let err = f.rejected(&f.package(), VERSION);
    assert!(
        err.contains("OFL-PlexMono.txt differs from assets/fonts/OFL-PlexMono.txt"),
        "{err}"
    );
}

#[test]
fn a_file_the_manifest_does_not_list_is_rejected() {
    let f = Fixture::new("archive", VERSION);
    write(&f.package().join("demo/__pycache__/calc.pyc"), "x");
    let err = f.rejected(&f.package(), VERSION);
    assert!(
        err.contains("demo/__pycache__/calc.pyc is not in the manifest"),
        "{err}"
    );
}

#[test]
fn the_wrong_bundled_engine_version_is_rejected() {
    let f = Fixture::new("archive", "9.9.8");
    let err = f.rejected(&f.package(), VERSION);
    assert!(err.contains("expected version 9.9.9"), "{err}");
    assert!(err.contains("rust-anything 9.9.8"), "{err}");
}

#[test]
fn an_engine_that_cannot_run_is_rejected() {
    let f = Fixture::new("archive", VERSION);
    write(&f.package().join("rust-anything"), "#!/bin/sh\nexit 3\n");
    make_executable(&f.package().join("rust-anything"));
    let err = f.rejected(&f.package(), VERSION);
    assert!(err.contains("--version failed"), "{err}");
}

#[test]
fn a_mac_bundle_is_checked_the_same_way() {
    let f = Fixture::new("mac-app", VERSION);
    let app = f.dir.path().join("Rustify.app");
    fs::rename(f.package(), &app).unwrap();
    assert!(f.check(&app, VERSION).status.success());
    fs::remove_file(app.join("Contents/Resources/Rustify.icns")).unwrap();
    let err = f.rejected(&app, VERSION);
    assert!(
        err.contains("missing Contents/Resources/Rustify.icns"),
        "{err}"
    );
}

#[test]
fn the_pin_is_read_from_the_desktop_workflow() {
    let workflow = fs::read_to_string(root().join(".github/workflows/desktop.yml")).unwrap();
    let pinned = workflow
        .split("releases/download/v")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap();
    let f = Fixture::new("archive", pinned);
    let out = Command::new("sh")
        .arg(root().join("scripts/check-package.sh"))
        .arg(f.package())
        .env("SOURCE_ROOT", f.dir.path().join("source"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = f.rejected(&f.package(), "0.0.1");
    assert!(err.contains("expected version 0.0.1"), "{err}");
}

#[test]
fn every_repository_source_in_the_manifest_exists() {
    for section in ["archive", "mac-app"] {
        for (dest, src) in entries(section, "") {
            if let Some(src) = src {
                assert!(
                    root().join(&src).is_file(),
                    "{dest} is copied from {src}, which is not in the repository"
                );
            }
        }
    }
}
