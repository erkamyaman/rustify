//! Which executable a tool name resolves to. Reads directories only: nothing is run.
use std::ffi::OsStr;
use std::path::PathBuf;

/// File name endings tried in each directory, in order. Windows launchers installed by npm are
/// `.cmd` files, so the bare name alone would never match there.
fn suffixes() -> &'static [&'static str] {
    if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ".com"]
    } else {
        &[""]
    }
}

/// Every match for `name` on `path`, first match first. The first entry is the one a launch uses.
/// Relative PATH entries are ignored and the same file is listed once.
pub fn all(name: &str, path: &OsStr) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for dir in std::env::split_paths(path).filter(|d| d.is_absolute()) {
        for suffix in suffixes() {
            let file = dir.join(format!("{name}{suffix}"));
            if file.is_file() && !found.contains(&file) {
                found.push(file);
            }
        }
    }
    found
}

/// A name that is one executable on PATH: no path, no arguments, not an option.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '.'])
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

/// Lines for the screen: what a launch would use, and what it would not.
pub fn preview(name: &str, path: &OsStr) -> Vec<String> {
    if name.is_empty() {
        return vec![];
    }
    if !is_plain_name(name) {
        return vec!["Enter one executable name without a path or arguments.".into()];
    }
    let mut found = all(name, path).into_iter();
    let Some(first) = found.next() else {
        return vec![format!(
            "{name} was not found on PATH. Install it, then restart Rustify."
        )];
    };
    let mut lines = vec![format!("Launches: {}", first.display())];
    lines.extend(found.map(|p| format!("Also on PATH, not used: {}", p.display())));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn exe(dir: &Path, name: &str) -> PathBuf {
        let file = if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_string()
        };
        let p = dir.join(file);
        fs::write(&p, "").unwrap();
        p
    }

    fn path(dirs: &[&Path]) -> std::ffi::OsString {
        std::env::join_paths(dirs).unwrap()
    }

    #[test]
    fn two_matches_show_the_first_as_used() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (first, second) = (exe(a.path(), "mytool"), exe(b.path(), "mytool"));
        let p = path(&[a.path(), b.path()]);
        assert_eq!(all("mytool", &p), vec![first.clone(), second.clone()]);
        let lines = preview("mytool", &p);
        assert_eq!(lines[0], format!("Launches: {}", first.display()));
        assert_eq!(
            lines[1],
            format!("Also on PATH, not used: {}", second.display())
        );
        assert_eq!(lines.len(), 2);
        // Reversing PATH reverses the answer.
        let p = path(&[b.path(), a.path()]);
        assert_eq!(all("mytool", &p)[0], second);
    }

    #[test]
    fn a_directory_with_spaces_is_shown_whole() {
        let d = tempfile::tempdir().unwrap();
        let spaced = d.path().join("my tools (x86)");
        fs::create_dir(&spaced).unwrap();
        let file = exe(&spaced, "mytool");
        let lines = preview("mytool", &path(&[&spaced]));
        assert_eq!(lines, vec![format!("Launches: {}", file.display())]);
    }

    #[test]
    fn the_same_directory_twice_is_one_match() {
        let d = tempfile::tempdir().unwrap();
        exe(d.path(), "mytool");
        assert_eq!(all("mytool", &path(&[d.path(), d.path()])).len(), 1);
    }

    #[test]
    fn missing_and_invalid_names_are_explained() {
        let d = tempfile::tempdir().unwrap();
        let p = path(&[d.path()]);
        assert!(preview("nothing", &p)[0].contains("not found on PATH"));
        assert!(preview("", &p).is_empty());
        for bad in ["a b", "../x", "x/y", "-x", ".x", "x;y", "tool --fast"] {
            assert!(
                preview(bad, &p)[0].contains("without a path or arguments"),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_directory_is_not_an_executable() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join(if cfg!(windows) {
            "mytool.exe"
        } else {
            "mytool"
        }))
        .unwrap();
        assert!(all("mytool", &path(&[d.path()])).is_empty());
    }

    #[test]
    fn relative_path_entries_are_ignored() {
        let d = tempfile::tempdir().unwrap();
        exe(d.path(), "mytool");
        let rel = Path::new("relative-bin");
        assert!(all("mytool", &path(&[rel])).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn windows_launchers_resolve_with_their_extension() {
        let d = tempfile::tempdir().unwrap();
        let cmd = d.path().join("mytool.cmd");
        fs::write(&cmd, "").unwrap();
        assert_eq!(all("mytool", &path(&[d.path()])), vec![cmd]);
        let exe_file = exe(d.path(), "mytool");
        assert_eq!(all("mytool", &path(&[d.path()]))[0], exe_file);
    }

    #[test]
    fn nothing_is_executed() {
        // A file that would fail loudly if run: it must only be looked at.
        let d = tempfile::tempdir().unwrap();
        let marker = d.path().join("ran");
        let name = if cfg!(windows) {
            "mytool.cmd"
        } else {
            "mytool"
        };
        fs::write(
            d.path().join(name),
            format!("echo hi > \"{}\"", marker.display()),
        )
        .unwrap();
        let _ = preview("mytool", &path(&[d.path()]));
        assert!(!marker.exists());
    }
}
