//! Exercises scripts/checksums.sh, which the desktop workflow runs on the final
//! archives: a clean set verifies, and a changed, extra or missing archive is rejected.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn script() -> String {
    format!("{}/scripts/checksums.sh", env!("CARGO_MANIFEST_DIR"))
}

fn run(mode: &str, dir: &Path) -> Output {
    Command::new("sh")
        .arg(script())
        .arg(mode)
        .arg(dir)
        .output()
        .expect("sh is needed to run scripts/checksums.sh")
}

fn archives() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path()
            .join("rustify-ra-x86_64-unknown-linux-gnu.tar.gz"),
        b"linux build",
    )
    .unwrap();
    fs::write(
        dir.path().join("rustify-ra-x86_64-pc-windows-msvc.tar.gz"),
        b"windows build",
    )
    .unwrap();
    dir
}

#[test]
fn written_checksums_verify_every_archive() {
    let dir = archives();
    let out = run("write", dir.path());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let sums = fs::read_to_string(dir.path().join("SHA256SUMS")).unwrap();
    assert_eq!(sums.lines().count(), 2, "{sums}");
    assert!(sums.contains("rustify-ra-x86_64-pc-windows-msvc.tar.gz"));
    assert!(run("verify", dir.path()).status.success());
}

#[test]
fn a_modified_archive_is_rejected() {
    let dir = archives();
    assert!(run("write", dir.path()).status.success());
    fs::write(
        dir.path().join("rustify-ra-x86_64-pc-windows-msvc.tar.gz"),
        b"windows build!",
    )
    .unwrap();
    assert!(!run("verify", dir.path()).status.success());
}

#[test]
fn an_unlisted_or_missing_archive_is_rejected() {
    let dir = archives();
    assert!(run("write", dir.path()).status.success());
    fs::write(dir.path().join("rustify-ra-extra.tar.gz"), b"extra").unwrap();
    assert!(!run("verify", dir.path()).status.success());
    fs::remove_file(dir.path().join("rustify-ra-extra.tar.gz")).unwrap();
    fs::remove_file(
        dir.path()
            .join("rustify-ra-x86_64-unknown-linux-gnu.tar.gz"),
    )
    .unwrap();
    assert!(!run("verify", dir.path()).status.success());
}

#[test]
fn an_empty_folder_is_not_a_pass() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!run("write", dir.path()).status.success());
    assert!(!run("verify", dir.path()).status.success());
}
