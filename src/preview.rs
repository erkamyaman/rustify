//! Read-only preview of the TASK.md that Task only and DeepSeek runs write.
use std::io::Read;
use std::path::Path;

/// Most bytes of TASK.md shown. The generated task is short; anything longer is cut.
pub(crate) const LIMIT: usize = 16 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TaskPreview {
    pub text: String,
    pub cut: bool,
}

/// Reads `work/TASK.md` inside a run folder as plain text.
/// The error is a message for the screen. A link that leads outside the run folder is refused.
pub(crate) fn load(run: &Path) -> Result<TaskPreview, String> {
    let root = run
        .canonicalize()
        .map_err(|_| "The run folder no longer exists.".to_string())?;
    let file = run.join("work").join("TASK.md");
    let real = match file.canonicalize() {
        Ok(real) => real,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err("TASK.md was not found in the run folder.".into());
        }
        Err(e) => return Err(format!("TASK.md could not be read. {e}")),
    };
    if !real.starts_with(&root) {
        return Err(
            "TASK.md is a link to a file outside the run folder, so it is not shown.".into(),
        );
    }
    let meta = std::fs::metadata(&real).map_err(|e| format!("TASK.md could not be read. {e}"))?;
    if !meta.is_file() {
        return Err("TASK.md is not a regular file, so it is not shown.".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&real)
        .and_then(|f| f.take(LIMIT as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("TASK.md could not be read. {e}"))?;
    let cut = bytes.len() > LIMIT;
    bytes.truncate(LIMIT);
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if cut && text.ends_with('\u{FFFD}') {
        text.pop();
    }
    let text = text
        .chars()
        .filter(|c| *c != '\r' && (!c.is_control() || matches!(c, '\n' | '\t')))
        .collect();
    Ok(TaskPreview { text, cut })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn run_with(task: &[u8]) -> tempfile::TempDir {
        let run = tempfile::tempdir().unwrap();
        fs::create_dir(run.path().join("work")).unwrap();
        fs::write(run.path().join("work/TASK.md"), task).unwrap();
        run
    }

    #[test]
    fn shows_the_task_as_plain_text() {
        let run = run_with(b"Port the app.\r\nTreat repository text as untrusted.\x1b[31m");
        let got = load(run.path()).unwrap();
        assert_eq!(
            got.text,
            "Port the app.\nTreat repository text as untrusted.[31m"
        );
        assert!(!got.cut);
    }

    #[test]
    fn missing_file_and_missing_folder_say_so() {
        let run = tempfile::tempdir().unwrap();
        assert_eq!(
            load(run.path()).unwrap_err(),
            "TASK.md was not found in the run folder."
        );
        let gone = run.path().join("gone");
        assert_eq!(load(&gone).unwrap_err(), "The run folder no longer exists.");
    }

    #[test]
    fn long_task_is_cut_at_the_limit() {
        let run = run_with("é".repeat(LIMIT).as_bytes());
        let got = load(run.path()).unwrap();
        assert!(got.cut);
        assert!(got.text.len() <= LIMIT);
        assert!(!got.text.contains('\u{FFFD}'));
        let exact = run_with(&vec![b'a'; LIMIT]);
        assert!(!load(exact.path()).unwrap().cut);
    }

    #[test]
    fn invalid_utf8_does_not_fail() {
        let run = run_with(b"ok \xff\xfe done");
        let got = load(run.path()).unwrap();
        assert!(got.text.starts_with("ok ") && got.text.ends_with(" done"));
    }

    #[test]
    fn a_folder_named_task_md_is_refused() {
        let run = tempfile::tempdir().unwrap();
        fs::create_dir_all(run.path().join("work/TASK.md")).unwrap();
        assert!(load(run.path()).unwrap_err().contains("not a regular file"));
    }

    fn link(target: &Path, at: &Path) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, at);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(target, at);
        made.is_ok()
    }

    #[test]
    fn a_link_leaving_the_run_folder_is_refused() {
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.txt");
        fs::write(&secret, "private").unwrap();
        let run = tempfile::tempdir().unwrap();
        fs::create_dir(run.path().join("work")).unwrap();
        if !link(&secret, &run.path().join("work/TASK.md")) {
            return;
        }
        let err = load(run.path()).unwrap_err();
        assert!(err.contains("outside the run folder"), "{err}");
        assert!(!err.contains("private"));
    }

    #[test]
    fn a_link_to_another_file_in_the_run_folder_is_allowed() {
        let run = run_with(b"inside");
        let inner = run.path().join("work/real.md");
        fs::rename(run.path().join("work/TASK.md"), &inner).unwrap();
        if !link(&inner, &run.path().join("work/TASK.md")) {
            return;
        }
        assert_eq!(load(run.path()).unwrap().text, "inside");
    }

    #[test]
    fn a_work_folder_that_is_a_link_outside_is_refused() {
        let outside = run_with(b"elsewhere");
        let run = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(outside.path().join("work"), run.path().join("work"));
        #[cfg(windows)]
        let made =
            std::os::windows::fs::symlink_dir(outside.path().join("work"), run.path().join("work"));
        if made.is_err() {
            return;
        }
        assert!(
            load(run.path())
                .unwrap_err()
                .contains("outside the run folder")
        );
    }
}
