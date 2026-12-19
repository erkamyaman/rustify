use crate::evidence::one_line;
use serde_json::{Map, Value, json};
use std::fs;
use std::path::Path;

const SCHEMA: &str = "rust-anything/evidence@1";
const SAVED: &str = "rustify/uncovered@1";
const FILE: &str = "uncovered.json";
pub const KEPT: usize = 20;
const NAMED: usize = 3;
const CASE_LIMIT: usize = 300;
const POSITIONAL: usize = 4;
const KINDS: [(&str, &str, &str); 6] = [
    ("command", "command", "commands"),
    ("flag", "flag", "flags"),
    ("route", "route", "routes"),
    ("env", "environment variable", "environment variables"),
    ("positional", "positional argument", "positional arguments"),
    ("error-path", "error path", "error paths"),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gap {
    kind: usize,
    name: String,
    file: String,
    case: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Uncovered {
    read: bool,
    http: bool,
    listed: u64,
    covered: u64,
    gaps: [u64; 6],
    unclear: [u64; 6],
    shown: Vec<Gap>,
}

fn kind_of(family: &str) -> Option<usize> {
    KINDS.iter().position(|(key, ..)| *key == family)
}

fn amount(n: u64, kind: usize) -> String {
    let (_, one, many) = KINDS[kind];
    format!("{n} {}", if n == 1 { one } else { many })
}

fn no_successful_case(note: &str) -> bool {
    if note.starts_with("no recorded ") {
        return true;
    }
    note.strip_suffix(": bind a case").is_some_and(|cases| {
        !cases.ends_with(" more)")
            && cases.split("; ").all(|case| {
                case.split_once(" is not read: ").is_some_and(|(_, why)| {
                    why == "it records a failed run"
                        || why
                            .strip_prefix("it records exit code ")
                            .is_some_and(|code| code.parse::<i64>().is_ok())
                })
            })
    })
}

fn named(kind: usize, id: &str) -> (usize, String, String) {
    let rest = id.split_once(':').map_or(id, |(_, rest)| rest);
    let rest = match rest.rsplit_once('~') {
        Some((head, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => head,
        _ => rest,
    };
    let (file, name) = rest.split_once('#').unwrap_or(("", rest));
    if KINDS[kind].0 != "flag" {
        return (kind, name.into(), file.into());
    }
    let last = name.rsplit_once('/').map_or(name, |(_, last)| last);
    if last.starts_with(['<', '[']) {
        return (POSITIONAL, name.into(), file.into());
    }
    let name = match name.split_once("/-") {
        Some((command, flag)) => format!("-{flag} of {command}"),
        None => name.into(),
    };
    (kind, name, file.into())
}

fn case_line(value: &Value) -> Option<String> {
    let line = value.as_str()?;
    (line.chars().count() <= CASE_LIMIT && !line.contains(['\n', '\r']))
        .then(|| serde_json::from_str::<Map<String, Value>>(line).ok())?
        .map(|_| line.into())
}

impl Uncovered {
    pub fn unknown(http: bool) -> Self {
        Self {
            http,
            ..Default::default()
        }
    }

    pub fn read(out: &[u8], http: bool, cases: u64) -> Self {
        serde_json::from_slice(out)
            .ok()
            .and_then(|data| Self::parse(&data, http, cases))
            .unwrap_or_else(|| Self::unknown(http))
    }

    fn parse(data: &Value, http: bool, cases: u64) -> Option<Self> {
        let sources = &data["sources"];
        let recorded = sources[if http { "http_cases" } else { "cli_cases" }].as_u64()?;
        let refused = sources["refused"].as_array().is_some_and(|r| !r.is_empty());
        if data["schema"] != SCHEMA || recorded != cases || refused {
            return None;
        }
        let mut found = Self {
            read: true,
            ..Self::unknown(http)
        };
        for entry in data["entries"].as_array()? {
            let family = entry["family"].as_str()?;
            let wanted = match family {
                "command" | "flag" => !http,
                "route" => http,
                "env" | "error-path" => true,
                _ => false,
            };
            let Some(kind) = kind_of(family).filter(|_| wanted) else {
                continue;
            };
            let (kind, name, file) = named(kind, entry["id"].as_str()?);
            found.listed += u64::from(!matches!(family, "env" | "error-path"));
            let gap = match entry["state"].as_str()? {
                "matched" | "declared" => {
                    found.covered += 1;
                    continue;
                }
                "uncovered" => {
                    no_successful_case(entry["note"].as_str().unwrap_or_default())
                        && matches!(KINDS[kind].0, "command" | "flag" | "route" | "env")
                        && !(http && family == "env")
                }
                _ => false,
            };
            let Some(name) = one_line(&name.into()).filter(|_| gap) else {
                found.unclear[kind] += 1;
                continue;
            };
            found.gaps[kind] += 1;
            if found.gaps[kind] <= KEPT as u64 {
                found.shown.push(Gap {
                    kind,
                    name,
                    file: one_line(&file.into()).unwrap_or_default(),
                    case: case_line(&entry["candidate"]),
                });
            }
        }
        found.shown.sort_by_key(|gap| gap.kind);
        Some(found)
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let counts = |n: &[u64; 6]| -> Value {
            KINDS
                .iter()
                .zip(n)
                .map(|((key, ..), n)| (key.to_string(), json!(n)))
                .collect::<Map<_, _>>()
                .into()
        };
        let shown: Vec<_> = self
            .shown
            .iter()
            .map(|g| json!({"kind": KINDS[g.kind].0, "name": g.name, "file": g.file, "case": g.case}))
            .collect();
        let data = json!({
            "schema": SAVED,
            "read": self.read,
            "http": self.http,
            "listed": self.listed,
            "with_a_successful_case": self.covered,
            "no_successful_case": counts(&self.gaps),
            "cannot_tell": counts(&self.unclear),
            "first": shown,
        });
        fs::write(dir.join(FILE), serde_json::to_vec_pretty(&data)?)
    }

    pub fn load(dir: &Path) -> Option<Self> {
        let data: Value = serde_json::from_slice(&fs::read(dir.join(FILE)).ok()?).ok()?;
        let counts = |key: &str| -> Option<[u64; 6]> {
            let mut n = [0; 6];
            for (slot, (kind, ..)) in n.iter_mut().zip(KINDS) {
                *slot = data[key][kind].as_u64()?;
            }
            Some(n)
        };
        if data["schema"] != SAVED {
            return None;
        }
        Some(Self {
            read: data["read"].as_bool()?,
            http: data["http"].as_bool()?,
            listed: data["listed"].as_u64()?,
            covered: data["with_a_successful_case"].as_u64()?,
            gaps: counts("no_successful_case")?,
            unclear: counts("cannot_tell")?,
            shown: data["first"]
                .as_array()?
                .iter()
                .take(KEPT * KINDS.len())
                .map(|g| {
                    Some(Gap {
                        kind: kind_of(g["kind"].as_str()?)?,
                        name: one_line(&g["name"])?,
                        file: one_line(&g["file"]).unwrap_or_default(),
                        case: case_line(&g["case"]),
                    })
                })
                .collect::<Option<_>>()?,
        })
    }

    pub fn summary(&self) -> String {
        self.with_unclear(self.line())
    }

    pub fn counts(&self) -> String {
        self.with_unclear(self.sentence(0, |_| None))
    }

    fn with_unclear(&self, line: String) -> String {
        match self.unclear() {
            Some(unclear) => format!("{line}\n{unclear}"),
            None => line,
        }
    }

    fn line(&self) -> String {
        self.sentence(NAMED, |gap| Some(gap.name.clone()))
    }

    pub fn sentence(&self, named: usize, name: impl Fn(&Gap) -> Option<String>) -> String {
        let what = if self.http {
            "routes"
        } else {
            "commands or flags"
        };
        if !self.read {
            return format!(
                "Not covered: unknown. Rust Anything could not list this app's {what}."
            );
        }
        if self.gaps.iter().all(|n| *n == 0) {
            return if self.listed == 0 {
                format!("Not covered: unknown. Rust Anything listed no {what} for this app.")
            } else if self.covered == 0 {
                "Not covered: unknown. Rust Anything could not link a case to what it listed."
                    .into()
            } else {
                "Not covered: unknown. Rust Anything found no gap, but its list may be incomplete."
                    .into()
            };
        }
        let parts: Vec<_> = (0..KINDS.len())
            .filter(|kind| self.gaps[*kind] > 0)
            .map(|kind| {
                let total = self.gaps[kind];
                let mut names: Vec<_> = self
                    .shown
                    .iter()
                    .filter(|gap| gap.kind == kind)
                    .filter_map(&name)
                    .take(named)
                    .collect();
                let more = total.saturating_sub(names.len() as u64);
                if names.is_empty() {
                    return amount(total, kind);
                }
                if more > 0 {
                    names.push(format!("and {more} more"));
                }
                format!("{} ({})", amount(total, kind), names.join(", "))
            })
            .collect();
        let rest = if self.listed == 0 {
            " Commands and flags: unknown."
        } else {
            ""
        };
        format!(
            "No successful recorded case for {}.{rest}",
            parts.join(", ")
        )
    }

    pub fn unclear(&self) -> Option<String> {
        let parts: Vec<_> = (0..KINDS.len())
            .filter(|kind| self.unclear[*kind] > 0)
            .map(|kind| amount(self.unclear[kind], kind))
            .collect();
        (!parts.is_empty()).then(|| format!("Cannot tell: {}.", parts.join(", ")))
    }

    pub fn has_list(&self) -> bool {
        !self.shown.is_empty()
    }

    pub fn list(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for kind in 0..KINDS.len() {
            let gaps: Vec<_> = self.shown.iter().filter(|gap| gap.kind == kind).collect();
            for gap in &gaps {
                let file = if gap.file.is_empty() {
                    String::new()
                } else {
                    format!("  ({})", gap.file)
                };
                lines.push(format!("{}  {}{file}", KINDS[kind].1, gap.name));
            }
            let more = self.gaps[kind].saturating_sub(gaps.len() as u64);
            if more > 0 {
                let (_, one, many) = KINDS[kind];
                let what = if more == 1 { one } else { many };
                lines.push(format!("and {more} more {what}"));
            }
        }
        lines
    }

    pub fn case_lines(&self) -> String {
        self.shown
            .iter()
            .filter_map(|gap| gap.case.as_deref())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Gap {
    pub fn shareable(&self) -> Option<String> {
        let plain = |c: char| c.is_ascii_alphanumeric() || " ._:-".contains(c);
        (KINDS[self.kind].0 != "route" && self.name.chars().all(plain))
            .then(|| self.name.replace('_', "\\_"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, state: &str, note: &str) -> Value {
        let family = id.split_once(':').unwrap().0;
        let family = if family == "error" {
            "error-path"
        } else {
            family
        };
        json!({"id":id,"family":family,"state":state,"note":note,"candidate":"{\"args\":[\"x\"]}"})
    }

    fn evidence(http: bool, cases: u64, entries: Vec<Value>) -> Value {
        let (cli, http) = if http { (0, cases) } else { (cases, 0) };
        json!({"schema":SCHEMA,"sources":{"cli_cases":cli,"http_cases":http,"units":[]},
            "families":[],"entries":entries})
    }

    fn read(http: bool, entries: Vec<Value>) -> Uncovered {
        let data = evidence(http, 11, entries);
        Uncovered::read(data.to_string().as_bytes(), http, 11)
    }

    fn greet() -> Vec<Value> {
        vec![
            entry(
                "export:main.py#main",
                "uncovered",
                "no unit crate under rust/ lists it",
            ),
            entry(
                "command:main.py#bye",
                "uncovered",
                "no recorded case runs `bye`",
            ),
            entry("command:main.py#hello", "matched", ""),
            entry(
                "flag:main.py#bye/--quiet",
                "uncovered",
                "no recorded case passes `--quiet` of `bye`",
            ),
            entry(
                "flag:main.py#bye/<name>",
                "uncovered",
                "a positional argument is not linked automatically: bind a case",
            ),
            entry(
                "flag:main.py#hello/--shout",
                "uncovered",
                "no recorded case passes `--shout` of `hello`",
            ),
            entry(
                "env:GREETING",
                "uncovered",
                "no recorded CLI case sets `GREETING`",
            ),
            entry(
                "error:main.py#run:raise ValueError",
                "uncovered",
                "raised at module level: bind a case",
            ),
        ]
    }

    #[test]
    fn a_command_without_a_case_is_named_and_exports_are_left_out() {
        let found = read(false, greet());
        assert_eq!(
            found.line(),
            "No successful recorded case for 1 command (bye), 2 flags (--quiet of bye, --shout of hello), 1 environment variable (GREETING)."
        );
        assert_eq!(
            found.counts(),
            "No successful recorded case for 1 command, 2 flags, 1 environment variable.\nCannot tell: 1 positional argument, 1 error path."
        );
        assert_eq!(
            found.summary(),
            format!(
                "{}\nCannot tell: 1 positional argument, 1 error path.",
                found.line()
            )
        );
        assert_eq!(
            found.list(),
            [
                "command  bye  (main.py)",
                "flag  --quiet of bye  (main.py)",
                "flag  --shout of hello  (main.py)",
                "environment variable  GREETING",
            ]
        );
        assert_eq!(found.case_lines().lines().count(), 4);
        for text in [found.line(), found.counts(), found.list().join("\n")] {
            assert!(!text.contains("issing") && !text.contains("export"));
        }
    }

    #[test]
    fn nothing_listed_is_unknown_and_never_everything_covered() {
        let all_matched = vec![entry("command:main.py#hello", "matched", "")];
        let only_exports = vec![entry("export:a.py#f", "uncovered", "no unit crate")];
        let only_positional = vec![entry(
            "flag:main.py#<name>",
            "uncovered",
            "a positional argument is not linked automatically: bind a case",
        )];
        for entries in [vec![], all_matched, only_exports, only_positional] {
            for http in [false, true] {
                let found = read(http, entries.clone());
                assert!(
                    found.line().starts_with("Not covered: unknown. "),
                    "{}",
                    found.line()
                );
                assert_eq!(found.summary(), found.counts());
            }
        }
    }

    #[test]
    fn an_answer_that_cannot_be_trusted_is_unknown() {
        let good = evidence(false, 11, greet());
        let mut schema = good.clone();
        schema["schema"] = json!("rust-anything/evidence@2");
        let mut entries = good.clone();
        entries["entries"] = Value::Null;
        let mut odd = good.clone();
        odd["entries"][1]["state"] = Value::Null;
        let mut refused = good.clone();
        refused["sources"]["refused"] = json!(["rust/app-cases/a.toml: a link"]);
        let mut fewer = good.clone();
        fewer["sources"]["cli_cases"] = json!(3);
        let ledger = json!({"schema":"rust-anything/obligations@1","obligations":[]});
        let cut = good.to_string();
        let texts = [schema, entries, odd, refused, fewer, ledger, json!([])]
            .map(|v| v.to_string())
            .into_iter()
            .chain([cut[..cut.len() / 2].into(), String::new()]);
        for text in texts {
            let found = Uncovered::read(text.as_bytes(), false, 11);
            assert_eq!(found, Uncovered::unknown(false), "{text}");
            assert_eq!(
                found.line(),
                "Not covered: unknown. Rust Anything could not list this app's commands or flags."
            );
            assert!(!found.has_list());
        }
    }

    #[test]
    fn only_a_clear_note_becomes_a_gap() {
        for (note, gap) in [
            ("no recorded case runs `bye`", true),
            (
                "cli:b is not read: it records exit code 2: bind a case",
                true,
            ),
            (
                "cli:b is not read: it records exit code 2; cli:c is not read: it records a failed run: bind a case",
                true,
            ),
            (
                "cli:b is not read: it records exit code 2 (and 3 more): bind a case",
                false,
            ),
            (
                "cli:b is not read: it records exit code 2; cli:c is not read: `--x` is not a declared option: bind a case",
                false,
            ),
            (
                "cli:b could run it or another command of the same name: bind a case",
                false,
            ),
            ("not a command the ledger lists", false),
            ("a note from a later version", false),
            ("", false),
        ] {
            let found = read(false, vec![entry("command:main.py#bye", "uncovered", note)]);
            assert_eq!(found.gaps[0] == 1, gap, "{note}");
            assert_eq!(found.unclear[0] == 1, !gap, "{note}");
        }
        let later = read(false, vec![entry("command:main.py#bye", "waived", "")]);
        assert_eq!((later.gaps[0], later.unclear[0]), (0, 1));
    }

    #[test]
    fn an_http_run_reads_routes_and_not_commands() {
        let entries = vec![
            entry(
                "command:manage.py#seed",
                "uncovered",
                "no recorded case runs `seed`",
            ),
            entry(
                "route:app.py#POST /items/<id>",
                "uncovered",
                "no recorded request answered by `POST /items/<id>` with a 2xx response",
            ),
            entry("route:app.py#GET /hello", "matched", ""),
            entry("env:PORT", "matched", ""),
            entry(
                "env:DEBUG",
                "uncovered",
                "no recorded CLI case sets `DEBUG`",
            ),
        ];
        let found = read(true, entries.clone());
        assert_eq!(
            found.line(),
            "No successful recorded case for 1 route (POST /items/<id>)."
        );
        assert_eq!(
            found.unclear().unwrap(),
            "Cannot tell: 1 environment variable."
        );
        assert_eq!(
            read(true, entries[3..].to_vec()).line(),
            "Not covered: unknown. Rust Anything listed no routes for this app."
        );
        assert_eq!(
            read(false, entries[4..].to_vec()).line(),
            "No successful recorded case for 1 environment variable (DEBUG). Commands and flags: unknown."
        );
    }

    #[test]
    fn a_large_answer_is_counted_and_cut() {
        let entries = (0..5000)
            .map(|i| {
                entry(
                    &format!("flag:cli.ts#run/--flag-{i}"),
                    "uncovered",
                    "no recorded case passes it",
                )
            })
            .chain([entry(
                "env:HOME",
                "uncovered",
                "no recorded CLI case sets it",
            )])
            .collect();
        let found = read(false, entries);
        assert_eq!(
            found.line(),
            "No successful recorded case for 5000 flags (--flag-0 of run, --flag-1 of run, --flag-2 of run, and 4997 more), 1 environment variable (HOME)."
        );
        let list = found.list();
        assert_eq!(list.len(), KEPT + 2);
        assert_eq!(list[KEPT], "and 4980 more flags");
        let dir = tempfile::tempdir().unwrap();
        found.save(dir.path()).unwrap();
        assert!(fs::metadata(dir.path().join(FILE)).unwrap().len() < 8000);
        assert_eq!(Uncovered::load(dir.path()), Some(found));
    }

    #[test]
    fn a_saved_list_that_cannot_be_read_is_not_a_list() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Uncovered::load(dir.path()), None);
        for text in ["", "{}", r#"{"schema":"rustify/uncovered@1","read":true}"#] {
            fs::write(dir.path().join(FILE), text).unwrap();
            assert_eq!(Uncovered::load(dir.path()), None, "{text}");
        }
        let unknown = Uncovered::unknown(true);
        unknown.save(dir.path()).unwrap();
        assert_eq!(Uncovered::load(dir.path()), Some(unknown));
    }

    #[test]
    fn names_and_case_lines_stay_on_one_line() {
        let mut bad = entry(
            "command:main.py#a\nInput: x",
            "uncovered",
            "no recorded case runs it",
        );
        bad["candidate"] = json!("{\"args\":[\"a\"]}\nrm -rf");
        let mut long = entry("command:main.py#b", "uncovered", "no recorded case runs it");
        long["candidate"] = json!(json!({"args":["x".repeat(400)]}).to_string());
        let mut list = entry("command:main.py#c", "uncovered", "no recorded case runs it");
        list["candidate"] = json!("[1]");
        let found = read(false, vec![bad, long, list]);
        assert_eq!(found.line().lines().count(), 1);
        assert_eq!(found.list().len(), 3);
        assert!(found.list().iter().all(|l| !l.contains('\n')));
        assert_eq!(found.case_lines(), "");
    }
}
