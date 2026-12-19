use crate::evidence::{self, Facts};
use crate::uncovered::{Gap, KEPT, Uncovered};
use serde_json::Value;
use std::fs;
use std::path::Path;

pub const FILE_NAME: &str = "rustify-report.md";
const UNKNOWN: &str = "unknown";
const SCOPES: [&str; 3] = ["Function", "Whole CLI app", "HTTP server"];

pub fn read(dir: &Path) -> Result<String, String> {
    let saved: Value = fs::read(dir.join("rustify-run.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .filter(Value::is_object)
        .ok_or("This run has no saved result. Open its folder and check run.log.")?;
    Ok(markdown(&saved, Uncovered::load(dir).as_ref()))
}

fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().take(80) {
        if c.is_control() || c.is_whitespace() {
            out.push(' ');
        } else {
            if "\\`*_{}[]<>()#!|~&".contains(c) {
                out.push('\\');
            }
            out.push(c);
        }
    }
    out.trim().into()
}

fn project(saved: &Value) -> Option<String> {
    let path = saved["project"].as_str()?.trim_end_matches(['/', '\\']);
    let name = plain(path.rsplit(['/', '\\']).next()?);
    (!name.is_empty()).then_some(name)
}

fn version(value: &Value) -> Option<&str> {
    value.as_str().filter(|v| {
        v.len() <= 40
            && v.starts_with(|c: char| c.is_ascii_digit())
            && v.chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))
    })
}

fn commit(value: &Value) -> Option<&str> {
    value
        .as_str()
        .filter(|c| c.len() >= 7 && c.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(|c| &c[..7])
}

fn date(seconds: u64) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut days = seconds / 86400;
    if days > 3_000_000 {
        return None;
    }
    let mut year = 1970;
    let leap = |y: u64| y.is_multiple_of(4) && !y.is_multiple_of(100) || y.is_multiple_of(400);
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    for (i, name) in MONTHS.iter().enumerate() {
        let length = match i {
            1 => 28 + u64::from(leap(year)),
            3 | 5 | 8 | 10 => 30,
            _ => 31,
        };
        if days < length {
            return Some(format!("{} {name} {year} (UTC)", days + 1));
        }
        days -= length;
    }
    None
}

fn facts(saved: &Value) -> Facts {
    Facts::load(&saved["report"]).unwrap_or_else(|| {
        let text = saved["result"].as_str().unwrap_or_default();
        let (matched, cases) = text.lines().find_map(crate::counts).unzip();
        Facts {
            stage: evidence::old_stage(text.lines().next().unwrap_or_default()).into(),
            matched,
            cases,
            ..Default::default()
        }
    })
}

fn replay(facts: &Facts) -> String {
    match (facts.matched, facts.cases) {
        (Some(m), Some(c)) if c > 0 && m <= c => {
            let rest = match c - m {
                0 => String::new(),
                n => format!(" {n} did not."),
            };
            format!("[tested] {m} of {c} recorded cases matched, against the original.{rest}")
        }
        (None, Some(c)) => format!("{c} recorded cases. No replay result."),
        _ => "Recorded cases: unknown.".into(),
    }
}

fn new_inputs(facts: &Facts) -> &str {
    facts
        .new_inputs
        .as_deref()
        .filter(|text| {
            let known = ["not tried", "tried, ", "unknown, "]
                .iter()
                .any(|start| text.starts_with(start))
                || text
                    .split_once(" tried, ")
                    .is_some_and(|(n, _)| n.parse::<u64>().is_ok());
            known
                && text.len() <= 120
                && text
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || " ,.".contains(c))
        })
        .unwrap_or("unknown.")
}

fn speed(saved: &Value, whole: bool) -> String {
    let text = saved["result"].as_str().unwrap_or_default();
    let measured = text
        .lines()
        .find_map(|line| {
            [
                "Function speedup in this run: ",
                "Slower than the original in this run: ",
            ]
            .iter()
            .find_map(|start| line.strip_prefix(start))?
            .strip_suffix('×')?
            .parse::<f64>()
            .ok()
        })
        .filter(|x| x.is_finite() && *x > 0.);
    match measured {
        Some(x) => format!("{x:.2}× the original in this run."),
        None if whole
            || text
                .lines()
                .any(|l| l.starts_with("Performance was not measured.")) =>
        {
            "not measured.".into()
        }
        None => "unknown.".into(),
    }
}

fn markdown(saved: &Value, uncovered: Option<&Uncovered>) -> String {
    let facts = facts(saved);
    let scope = SCOPES
        .iter()
        .copied()
        .find(|s| saved["scope"] == *s)
        .unwrap_or(UNKNOWN);
    let whole = scope != "Function";
    let settings = &saved["settings"];
    let by_value = match settings["json_by_value"].as_bool() {
        Some(true) => "yes, key order and spacing ignored",
        Some(false) => "no",
        None => UNKNOWN,
    };
    let mut lines = vec![
        format!("# {}", facts.headline()),
        String::new(),
        format!(
            "- Project: {}",
            project(saved).as_deref().unwrap_or(UNKNOWN)
        ),
        format!("- Scope: {scope}"),
        format!(
            "- Commit: {}",
            commit(&settings["commit"]).unwrap_or(UNKNOWN)
        ),
        format!(
            "- Rust Anything: {}",
            version(&saved["rust_anything"]).unwrap_or(UNKNOWN)
        ),
        format!(
            "- Rustify: {}",
            version(&saved["rustify"]).unwrap_or(UNKNOWN)
        ),
        format!(
            "- Finished: {}",
            saved["finished"]
                .as_u64()
                .and_then(date)
                .as_deref()
                .unwrap_or(UNKNOWN)
        ),
        String::new(),
        "## Compared".into(),
        String::new(),
        format!("- {}", replay(&facts)),
        format!("- JSON compared by value: {by_value}."),
    ];
    lines.extend(facts.checks.iter().map(|check| format!("- {check}")));
    lines.extend([
        String::new(),
        "## Not known".into(),
        String::new(),
        format!("- New inputs: {}", new_inputs(&facts)),
    ]);
    if whole {
        let unknown = Uncovered::unknown(scope == "HTTP server");
        let found = uncovered.unwrap_or(&unknown);
        lines.push(format!("- {}", found.sentence(KEPT, Gap::shareable)));
        lines.extend(found.unclear().map(|text| format!("- {text}")));
    }
    lines.extend([
        format!("- Speed: {}", speed(saved, whole)),
        String::new(),
        "This is a test result, not a proof. Other inputs may differ.".into(),
        String::new(),
        "Left out: command line, inputs, outputs, file paths and route names.".into(),
        String::new(),
    ]);
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn saved() -> Value {
        json!({
            "project": "/Users/example/secret-folder/greet",
            "workload": "python3 main.py --token planted-token",
            "scope": "Whole CLI app",
            "tool": "/opt/planted-tool",
            "result": "Recorded cases matched\n11/11 cases matched\nFirst mismatch: planted-output\nRun folder: /Users/example/ports/port-1",
            "report": {"stage":"app_matched","matched":11,"cases":11,"new_inputs":"not tried for whole apps."},
            "settings": {"commit":"b26eec4d0a1f00112233445566778899aabbccdd","json_by_value":false},
            "rust_anything": "6.3.0",
            "rustify": "0.3.0",
            "finished": 1_797_700_000u64,
        })
    }

    fn gaps() -> Uncovered {
        let entry = |id: &str| {
            json!({"id":id,"family":id.split_once(':').unwrap().0,"state":"uncovered",
                "note":"no recorded case has it","candidate":"{\"args\":[\"planted-input\"]}"})
        };
        let data = json!({"schema":"rust-anything/evidence@1","sources":{"cli_cases":11},"entries":[
            entry("command:planted-file.py#bye"), entry("flag:planted-file.py#hello/--shout"),
            entry("command:planted-file.py#/Users/example/x"), entry("env:GREETING"),
        ]});
        Uncovered::read(data.to_string().as_bytes(), false, 11)
    }

    #[test]
    fn a_matched_run_says_what_was_compared_and_what_is_not_known() {
        assert_eq!(
            markdown(&saved(), Some(&gaps())),
            "# Recorded cases matched

- Project: greet
- Scope: Whole CLI app
- Commit: b26eec4
- Rust Anything: 6.3.0
- Rustify: 0.3.0
- Finished: 19 December 2026 (UTC)

## Compared

- [tested] 11 of 11 recorded cases matched, against the original.
- JSON compared by value: no.

## Not known

- New inputs: not tried for whole apps.
- No successful recorded case for 2 commands (bye, and 1 more), 1 flag (--shout of hello), 1 environment variable (GREETING).
- Speed: not measured.

This is a test result, not a proof. Other inputs may differ.

Left out: command line, inputs, outputs, file paths and route names.
"
        );
    }

    #[test]
    fn paths_inputs_outputs_and_commands_never_appear() {
        let mut saved = saved();
        saved["report"]["new_inputs"] = json!("planted-input /Users/example");
        saved["report"]["checks"] = json!([
            {"id":"/Users/example/check","level":"tested","outcome":"passed"},
            {"id":"behavior","level":"tested","outcome":"passed","count":4,"against":"/Users/example"}
        ]);
        saved["settings"]["commit"] = json!("/Users/example");
        saved["rust_anything"] = json!("6 /Users/example");
        saved["rustify"] = json!("planted");
        let text = markdown(&saved, Some(&gaps()));
        for secret in [
            "planted", "example", "secret", "/Users", "main.py", "python3", "\\Users",
        ] {
            assert!(!text.contains(secret), "{secret}: {text}");
        }
        for line in [
            "- Commit: unknown",
            "- Rust Anything: unknown",
            "- Rustify: unknown",
        ] {
            assert!(text.contains(line), "{text}");
        }
    }

    #[test]
    fn a_run_that_did_not_fully_match_is_never_written_as_a_match() {
        for report in [
            json!({"stage":"app_matched","matched":10,"cases":11}),
            json!({"stage":"app_matched","matched":12,"cases":11}),
            json!({"stage":"app_matched","matched":0,"cases":0}),
            json!({"stage":"app_matched"}),
            json!({"stage":"on","matched":10,"cases":11}),
            json!({"stage":"passed","matched":11,"cases":11,
                "checks":[{"id":"canary","level":"tested","outcome":"failed"}]}),
            json!({"stage":"slower","matched":10,"cases":11}),
        ] {
            let mut saved = saved();
            saved["report"] = report.clone();
            let text = markdown(&saved, None);
            assert!(
                text.starts_with("# No confirmed match\n"),
                "{report}: {text}"
            );
        }
        let mut incomplete = saved();
        incomplete["report"] = json!({"stage":"app_incomplete","matched":10,"cases":11});
        let text = markdown(&incomplete, None);
        assert!(text.starts_with("# App replay incomplete\n"));
        assert!(text.contains("10 of 11 recorded cases matched, against the original. 1 did not."));
        for report in [
            json!({}),
            json!({"stage":"a later stage","matched":11,"cases":11}),
        ] {
            incomplete["report"] = report;
            assert!(markdown(&incomplete, None).starts_with("# No confirmed result\n"));
        }
    }

    #[test]
    fn a_project_name_cannot_make_a_heading_or_markup() {
        let lines = markdown(&saved(), None).lines().count();
        for name in [
            "a\n# Verified",
            "# Verified",
            "a\r\n\n## Verified",
            "<h1>Verified</h1>",
            "[x](y)",
            "`x`",
            "a\n===",
            "a\n- [proven] everything",
        ] {
            let mut saved = saved();
            saved["project"] = json!(format!("/code/{name}"));
            let text = markdown(&saved, None);
            let headings: Vec<_> = text
                .lines()
                .filter(|l| l.trim_start().starts_with('#'))
                .collect();
            assert_eq!(
                headings,
                ["# Recorded cases matched", "## Compared", "## Not known"]
            );
            assert_eq!(text.lines().count(), lines, "{text}");
            assert!(
                !text.contains("<h1") && !text.contains("](") && !text.contains(" `x"),
                "{text}"
            );
        }
    }

    #[test]
    fn an_older_run_says_unknown_instead_of_leaving_a_fact_out() {
        let old = json!({"project":"C:\\code\\app","scope":"Whole CLI app",
            "result":"Recorded cases matched\n3/3 cases matched"});
        let text = markdown(&old, None);
        assert!(
            text.starts_with("# Recorded cases matched\n\n- Project: app\n"),
            "{text}"
        );
        for line in [
            "- Commit: unknown",
            "- Rust Anything: unknown",
            "- Rustify: unknown",
            "- Finished: unknown",
            "- [tested] 3 of 3 recorded cases matched, against the original.",
            "- JSON compared by value: unknown.",
            "- New inputs: unknown.",
            "- Not covered: unknown. Rust Anything could not list this app's commands or flags.",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}: {text}");
        }
        let partial = json!({"result":"Recorded cases matched\n2/3 cases matched"});
        assert!(markdown(&partial, None).starts_with("# No confirmed match\n"));
        let stopped = json!({"result":"Stopped. Check /Users/example"});
        let text = markdown(&stopped, None);
        assert!(text.starts_with("# No confirmed result\n") && !text.contains("example"));
    }

    #[test]
    fn a_function_run_lists_its_checks_and_speed() {
        let mut saved = saved();
        saved["scope"] = json!("Function");
        saved["result"] =
            json!("Recorded calls matched\nFunction speedup in this run: 3.50×\nnext: /Users/x");
        saved["report"] = json!({"stage":"passed","matched":9,"cases":9,
            "new_inputs":"150 tried, no difference reported.",
            "checks":[{"id":"behavior","level":"tested","outcome":"passed","count":9,"against":"original"},
                {"id":"budgets","level":"unknown","outcome":"not_run"}]});
        let text = markdown(&saved, None);
        for line in [
            "# Recorded calls matched",
            "- [tested] behavior: passed, 9 inputs, against the original",
            "- [unknown] budgets: not run",
            "- New inputs: 150 tried, no difference reported.",
            "- Speed: 3.50× the original in this run.",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}: {text}");
        }
        assert!(!text.contains("Not covered"));
    }

    #[test]
    fn dates_are_written_from_the_saved_time() {
        for (seconds, text) in [
            (0, "1 January 1970 (UTC)"),
            (951_782_400, "29 February 2000 (UTC)"),
            (1_798_761_599, "31 December 2026 (UTC)"),
            (4_107_542_400, "1 March 2100 (UTC)"),
        ] {
            assert_eq!(date(seconds).as_deref(), Some(text));
        }
        assert_eq!(date(u64::MAX), None);
    }

    #[test]
    fn a_folder_without_a_saved_result_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read(dir.path()).is_err());
        fs::write(dir.path().join("rustify-run.json"), "[]").unwrap();
        assert!(read(dir.path()).is_err());
        fs::write(dir.path().join("rustify-run.json"), saved().to_string()).unwrap();
        assert!(read(dir.path()).unwrap().contains("Not covered: unknown."));
    }
}
