//! Opt-in memory of the selected built-in coding tool (tool.json next to display.json).
//! Only the tool's name is stored. Approval and custom adapter commands never are.
use std::path::Path;

/// Built-in choices that may be saved, as stored. "task" is Task only.
pub(crate) const BUILTIN: [&str; 5] = ["task", "claude", "codex", "opencode", "deepseek"];
/// Choices that need a program on PATH.
const NEEDS_PROGRAM: [&str; 3] = ["claude", "codex", "opencode"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Saved {
    pub remember: bool,
    pub tool: Option<&'static str>,
}

/// What to select at launch, and why a saved tool was not used.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Restored {
    pub tool: &'static str,
    pub note: String,
}

pub(crate) fn name(agent: &str, deepseek: bool, custom: bool) -> Option<&'static str> {
    if custom {
        None
    } else if deepseek {
        Some("deepseek")
    } else if agent.is_empty() {
        Some("task")
    } else {
        BUILTIN.into_iter().find(|b| *b == agent)
    }
}

pub(crate) fn load(path: &Path) -> Saved {
    let Ok(bytes) = std::fs::read(path) else {
        return Saved::default();
    };
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let Ok(data) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return Saved::default();
    };
    if data["remember"] != true {
        return Saved::default();
    }
    Saved {
        remember: true,
        tool: BUILTIN.into_iter().find(|b| data["tool"] == *b),
    }
}

pub(crate) fn save(path: &Path, remember: bool, tool: Option<&str>) -> std::io::Result<()> {
    let dir = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(dir)?;
    let tool = tool.filter(|t| remember && BUILTIN.contains(t));
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(
        &mut tmp,
        &serde_json::json!({"remember": remember, "tool": tool}),
    )?;
    tmp.persist(path)?;
    Ok(())
}

pub(crate) fn restore(saved: &Saved, has: impl Fn(&str) -> bool) -> Option<Restored> {
    let tool = saved.tool.filter(|_| saved.remember)?;
    if NEEDS_PROGRAM.contains(&tool) && !has(tool) {
        return Some(Restored {
            tool: "task",
            note: format!("The saved tool {tool} was not found on PATH, so Task only is selected."),
        });
    }
    Some(Restored {
        tool,
        note: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_only_the_built_in_name() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs/tool.json");
        assert_eq!(load(&path), Saved::default());
        for tool in BUILTIN {
            save(&path, true, Some(tool)).unwrap();
            assert_eq!(
                load(&path),
                Saved {
                    remember: true,
                    tool: Some(tool)
                }
            );
        }
        save(&path, true, Some("claude")).unwrap();
        let raw: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(raw, serde_json::json!({"remember": true, "tool": "claude"}));
    }

    #[test]
    fn custom_commands_and_unknown_names_are_never_written() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("tool.json");
        save(&path, true, Some("my-adapter --token=abc")).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("adapter") && !text.contains("abc"));
        assert_eq!(
            load(&path),
            Saved {
                remember: true,
                tool: None
            }
        );
        assert_eq!(name("my-adapter", false, true), None);
        assert_eq!(name("", false, false), Some("task"));
        assert_eq!(name("", true, false), Some("deepseek"));
        assert_eq!(name("codex", false, false), Some("codex"));
        assert_eq!(name("something-else", false, false), None);
    }

    #[test]
    fn turning_it_off_forgets_the_tool() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("tool.json");
        save(&path, true, Some("codex")).unwrap();
        save(&path, false, Some("codex")).unwrap();
        assert_eq!(load(&path), Saved::default());
        assert!(!std::fs::read_to_string(&path).unwrap().contains("codex"));
    }

    #[test]
    fn damaged_files_and_bom_are_handled() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("tool.json");
        for bad in [
            "",
            "not json",
            "[]",
            r#"{"tool":"claude"}"#,
            r#"{"remember":"yes","tool":"claude"}"#,
        ] {
            std::fs::write(&path, bad).unwrap();
            assert_eq!(load(&path), Saved::default(), "{bad}");
        }
        std::fs::write(&path, r#"{"remember":true,"tool":"rm -rf"}"#).unwrap();
        assert_eq!(
            load(&path),
            Saved {
                remember: true,
                tool: None
            }
        );
        std::fs::write(
            &path,
            b"\xEF\xBB\xBF{\"remember\":true,\"tool\":\"opencode\"}",
        )
        .unwrap();
        assert_eq!(load(&path).tool, Some("opencode"));
    }

    #[test]
    fn a_missing_program_falls_back_to_task_only_with_a_note() {
        let saved = Saved {
            remember: true,
            tool: Some("codex"),
        };
        let got = restore(&saved, |b| b == "claude").unwrap();
        assert_eq!(got.tool, "task");
        assert!(got.note.contains("codex") && got.note.contains("Task only"));
        let got = restore(&saved, |b| b == "codex").unwrap();
        assert_eq!((got.tool, got.note.as_str()), ("codex", ""));
        let deepseek = Saved {
            remember: true,
            tool: Some("deepseek"),
        };
        assert_eq!(restore(&deepseek, |_| false).unwrap().tool, "deepseek");
        assert_eq!(restore(&Saved::default(), |_| true), None);
        assert_eq!(
            restore(
                &Saved {
                    remember: false,
                    tool: Some("claude")
                },
                |_| true
            ),
            None
        );
    }
}
