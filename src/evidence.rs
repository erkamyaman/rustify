use crate::uncovered::Uncovered;
use serde_json::{Value, json};

pub const NO_RESULT: &str = "No result. Check run.log and the installed Rust Anything version.";
pub const UNCONFIRMED: &str = "No result. The gate did not confirm the match. Check run.log.";
pub const OLD_RUN: &str = "New inputs: unknown. This run was saved by an older Rustify.";
const LIMITS: &str = "This is a test result, not a proof. Other inputs may differ.";
const UNREADABLE: &str = "the result could not be read";

const TITLES: [(&str, &str); 10] = [
    ("on", "Matched and switched on in the copy"),
    ("passed", "Recorded calls matched"),
    ("waiting_for_port", "Task prepared. No port checked yet."),
    ("slower", "Slower than the original. Left off."),
    ("thin", "Too few recorded inputs."),
    ("mismatch", "Replay mismatch."),
    ("gate_failed", "Gate failed."),
    ("setup", "Setup needed."),
    ("app_matched", "Recorded cases matched"),
    ("app_incomplete", "App replay incomplete"),
];

const OLD_PASSES: [(&str, &str); 3] = [
    ("Verified and enabled in the copy", "on"),
    ("Verification passed", "passed"),
    ("Recorded cases matched", "app_matched"),
];

fn title(stage: &str) -> Option<&'static str> {
    TITLES.iter().find(|(s, _)| *s == stage).map(|(_, t)| *t)
}

pub fn is_title(line: &str) -> bool {
    line == NO_RESULT || line == UNCONFIRMED || TITLES.iter().any(|(_, t)| *t == line)
}

pub fn old_pass(headline: &str) -> bool {
    OLD_PASSES.iter().any(|(old, _)| *old == headline)
}

pub fn old_stage(headline: &str) -> &'static str {
    OLD_PASSES
        .iter()
        .find(|(old, stage)| *old == headline || title(stage) == Some(headline))
        .map_or("", |(_, stage)| stage)
}

pub fn old_title(headline: &str) -> String {
    if let Some((_, stage)) = OLD_PASSES.iter().find(|(old, _)| *old == headline) {
        return title(stage).unwrap_or(headline).into();
    }
    if headline == "Task prepared. No port verified yet." {
        return title("waiting_for_port").unwrap_or(headline).into();
    }
    match headline.strip_prefix("No verified result.") {
        Some(rest) => format!("No result.{rest}"),
        None => headline.into(),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub stage: String,
    pub matched: Option<u64>,
    pub cases: Option<u64>,
    pub new_inputs: Option<String>,
    pub uncovered: Option<Uncovered>,
    pub checks: Vec<Check>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    id: String,
    level: &'static str,
    outcome: &'static str,
    count: Option<u64>,
    against: Option<&'static str>,
}

impl Check {
    fn new(
        id: Option<&str>,
        level: &Value,
        outcome: &Value,
        count: Option<u64>,
        against: &Value,
    ) -> Self {
        Self {
            id: id
                .filter(|id| {
                    !id.is_empty()
                        && id.len() <= 60
                        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
                .unwrap_or("unnamed check")
                .into(),
            level: known(level, &LEVELS).unwrap_or("unknown"),
            outcome: known(outcome, &OUTCOMES).unwrap_or("unknown"),
            count,
            against: known(against, &["original", "reference-port", "spec"]),
        }
    }

    fn save(&self) -> Value {
        json!({
            "id": self.id,
            "level": self.level,
            "outcome": self.outcome,
            "count": self.count,
            "against": self.against,
        })
    }
}

impl std::fmt::Display for Check {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let outcome = self.outcome.replace('_', " ");
        write!(f, "[{}] {}: {outcome}", self.level, self.id)?;
        if self.level == "unknown" {
            return Ok(());
        }
        if let Some(n) = self.count {
            write!(f, ", {n} inputs")?;
        }
        match self.against {
            Some("original") => write!(f, ", against the original"),
            Some("reference-port") => {
                write!(f, ", against a reference port, not the original")
            }
            Some(_) => write!(f, ", against the spec, not the original"),
            None => write!(f, ", against an unknown target"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub text: String,
    pub facts: Option<Facts>,
}

impl From<String> for Report {
    fn from(text: String) -> Self {
        Self { text, facts: None }
    }
}

impl Facts {
    pub fn read(ok: bool, data: &Value) -> Self {
        let claims = claims(data);
        let mut facts = Self {
            stage: data["stage"].as_str().unwrap_or_default().into(),
            matched: data["matched"].as_u64(),
            cases: data["cases"].as_u64(),
            checks: claims
                .iter()
                .map(|c| {
                    Check::new(
                        Some(&c.id),
                        &c.level.into(),
                        &c.outcome.into(),
                        c.count,
                        &c.against,
                    )
                })
                .collect(),
            ..Default::default()
        };
        let held_out = claims.iter().find(|c| c.id == "held-out");
        if facts.gate_passed() {
            if differs(data, &claims)
                || facts.cases != facts.matched
                || facts.switched() && !(ok && facts.all_matched())
            {
                facts.stage.clear();
            } else {
                facts.new_inputs = Some(new_inputs(data, held_out));
            }
        } else if title(&facts.stage).is_none()
            || facts.stage.starts_with("app_")
            || facts.stage == "waiting_for_port" && !ok
        {
            facts.stage.clear();
        } else if held_out.is_some() {
            facts.new_inputs = Some(new_inputs(data, held_out));
        }
        facts
    }

    fn switched(&self) -> bool {
        matches!(self.stage.as_str(), "on" | "passed")
    }

    fn all_matched(&self) -> bool {
        self.cases.is_some_and(|n| n > 0) && self.cases == self.matched
    }

    pub fn gate_passed(&self) -> bool {
        self.switched() || self.stage == "slower"
    }

    pub fn passed(&self) -> bool {
        (self.switched() || self.stage == "app_matched") && self.confirmed()
    }

    fn confirmed(&self) -> bool {
        self.all_matched() && self.checks.iter().all(|c| c.outcome != "failed")
    }

    pub fn headline(&self) -> &'static str {
        if (self.gate_passed() || self.stage == "app_matched") && !self.confirmed() {
            return "No confirmed match";
        }
        self.title().unwrap_or("No confirmed result")
    }

    pub fn title(&self) -> Option<&'static str> {
        title(&self.stage)
    }

    pub fn save(&self) -> Value {
        let mut saved = json!({
            "stage": self.stage,
            "matched": self.matched,
            "cases": self.cases,
            "new_inputs": self.new_inputs,
        });
        if !self.checks.is_empty() {
            saved["checks"] = self.checks.iter().map(Check::save).collect();
        }
        saved
    }

    pub fn load(saved: &Value) -> Option<Self> {
        saved.as_object()?;
        Some(Self {
            stage: saved["stage"]
                .as_str()
                .filter(|s| title(s).is_some())
                .unwrap_or_default()
                .into(),
            matched: saved["matched"].as_u64(),
            cases: saved["cases"].as_u64(),
            new_inputs: saved["new_inputs"].as_str().map(String::from),
            checks: saved["checks"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|c| {
                    Check::new(
                        c["id"].as_str(),
                        &c["level"],
                        &c["outcome"],
                        c["count"].as_u64(),
                        &c["against"],
                    )
                })
                .collect(),
            ..Default::default()
        })
    }
}

pub fn unconfirmed(data: &Value) -> bool {
    matches!(data["stage"].as_str(), Some("on" | "passed" | "slower"))
        && differs(data, &claims(data))
}

fn differs(data: &Value, claims: &[Claim]) -> bool {
    !matches!(data["answer"], Value::Null) && data["answer"] != "matches"
        || claims.iter().any(|c| c.outcome == "failed")
        || data["held_out"]["failed"].as_u64().is_some_and(|n| n > 0)
}

const LEVELS: [&str; 5] = ["measured", "inferred", "tested", "bounded", "proven"];
const OUTCOMES: [&str; 5] = ["passed", "failed", "not_run", "unsupported", "warning"];

#[derive(Debug, PartialEq)]
struct Claim {
    id: String,
    outcome: &'static str,
    level: &'static str,
    count: Option<u64>,
    against: Value,
    detail: String,
    rests_on: Vec<String>,
}

fn known(value: &Value, words: &[&'static str]) -> Option<&'static str> {
    let value = value.as_str()?;
    words.iter().copied().find(|w| *w == value)
}

pub fn one_line(value: &Value) -> Option<String> {
    let text = match value {
        Value::Null => return None,
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let text: String = text
        .chars()
        .take(200)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn named(value: &Value, first: &str, second: &str) -> Option<String> {
    let name = one_line(value.get(first)?)?;
    Some(match one_line(&value[second]) {
        Some(more) => format!("{name} ({more})"),
        None => name,
    })
}

impl Claim {
    fn read(v: &Value) -> Self {
        let outcome = known(&v["outcome"], &OUTCOMES).unwrap_or("unknown");
        let count = v["inputs"]["count"].as_u64();
        let ran = matches!(outcome, "passed" | "failed" | "warning");
        let level = known(&v["level"], &LEVELS)
            .filter(|level| {
                ran && match *level {
                    "bounded" => {
                        named(&v["tool"], "name", "version").is_some()
                            && named(&v["bound"], "limit", "domain").is_some()
                    }
                    "proven" => named(&v["tool"], "name", "version").is_some(),
                    "tested" => count != Some(0),
                    _ => true,
                }
            })
            .unwrap_or("unknown");
        let mut parts = Vec::new();
        if level != "unknown" && outcome != "passed" {
            parts.push(outcome.to_string());
        }
        if level != "unknown" {
            parts.extend(count.map(|n| format!("{n} inputs")));
        }
        parts.extend(one_line(&v["scope"]));
        if level != "unknown" {
            parts.push(
                match v["against"].as_str() {
                    Some("original") => "against the original",
                    Some("reference-port") => "against a reference port, not the original",
                    Some("spec") => "against the spec, not the original",
                    _ => "against an unknown target",
                }
                .into(),
            );
            parts.extend(named(&v["bound"], "limit", "domain").map(|b| format!("up to {b}")));
            parts.extend(named(&v["tool"], "name", "version").map(|t| format!("by {t}")));
        }
        let reason = one_line(&v["reason"]);
        if level == "unknown" && reason.is_none() {
            parts.push(if count == Some(0) {
                "no inputs were tried".into()
            } else if matches!(outcome, "not_run" | "unsupported") {
                "not checked".into()
            } else {
                UNREADABLE.to_string()
            });
        }
        parts.extend(reason);
        Self {
            id: one_line(&v["id"]).unwrap_or_else(|| "unnamed check".into()),
            outcome,
            level,
            count,
            against: v["against"].clone(),
            detail: parts.join(", "),
            rests_on: v["rests_on"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(one_line)
                .collect(),
        }
    }
}

fn claims(data: &Value) -> Vec<Claim> {
    match &data["claims"] {
        Value::Null => Vec::new(),
        Value::Array(list) => list.iter().map(Claim::read).collect(),
        _ => vec![Claim::read(&json!({"id": "claims"}))],
    }
}

fn not_tried(data: &Value) -> Option<String> {
    let file = data["pick"]["file"].as_str()?;
    let language = match file.rsplit_once('.')?.1 {
        "go" => "Go",
        "java" => "Java",
        "rb" => "Ruby",
        "py" | "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "cts" | "tsx" => return None,
        _ => "this language",
    };
    Some(format!("not tried for {language}."))
}

fn tried(n: u64, accepted: u64) -> String {
    match accepted {
        0 => format!("{n} tried, no difference reported."),
        a => format!("{n} tried, {a} with a difference accepted as known."),
    }
}

fn new_inputs(data: &Value, claim: Option<&Claim>) -> String {
    if let Some(c) = claim {
        return match (c.outcome, c.count) {
            ("not_run" | "unsupported", _) | (_, Some(0)) => {
                not_tried(data).unwrap_or_else(|| "not tried.".into())
            }
            ("failed", _) => "tried, and at least one differs.".into(),
            ("passed", Some(n)) if c.level != "unknown" => {
                tried(n, data["held_out"]["accepted"].as_u64().unwrap_or(0))
            }
            _ => format!("unknown, {UNREADABLE}."),
        };
    }
    let held_out = &data["held_out"];
    if held_out.is_object() {
        let count = |key: &str| held_out[key].as_u64();
        let total = ["fresh", "explored", "perturbed"]
            .iter()
            .try_fold(0, |sum: u64, key| sum.checked_add(count(key)?))
            .and_then(|sum| sum.checked_add(count("boundary").unwrap_or(0)));
        return match (total, count("accepted").unwrap_or(0), count("failed")) {
            (Some(0), _, Some(0)) => {
                "not tried, every generated input was already recorded.".into()
            }
            (Some(n), accepted, Some(0)) => tried(n, accepted),
            _ => format!("unknown, {UNREADABLE}."),
        };
    }
    not_tried(data).unwrap_or_else(|| "unknown, Rust Anything did not report them.".into())
}

pub fn lines(data: &Value, facts: &Facts) -> Vec<String> {
    let claims = claims(data);
    let mut lines: Vec<String> = claims
        .iter()
        .filter(|c| c.id != "held-out" || c.level == "unknown" || facts.new_inputs.is_none())
        .map(|c| format!("[{}] {}: {}", c.level, c.id, c.detail))
        .collect();
    let mut rests_on: Vec<String> = Vec::new();
    for item in claims.into_iter().flat_map(|c| c.rests_on) {
        if !rests_on.contains(&item) {
            rests_on.push(item);
        }
    }
    if !rests_on.is_empty() {
        lines.push(format!("Rests on: {}", rests_on.join(", ")));
    }
    if facts.gate_passed() {
        lines.push(LIMITS.into());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim(id: &str, outcome: &str, level: &str) -> Value {
        json!({"id":id,"against":"original","outcome":outcome,"level":level,"scope":"all exports",
            "inputs":{"count":150,"source":"fresh","seed":7},"bound":null,"tool":null,
            "reason":null,"rests_on":[]})
    }

    fn run(claims: Value) -> (Facts, Vec<String>) {
        let data = json!({"stage":"on","cases":200,"matched":200,"claims":claims,
            "pick":{"file":"calc.py"}});
        let facts = Facts::read(true, &data);
        let lines = lines(&data, &facts);
        (facts, lines)
    }

    #[test]
    fn claims_are_shown_with_their_level_and_what_they_rest_on() {
        let mut behavior = claim("behavior", "passed", "tested");
        behavior["inputs"]["count"] = json!(200);
        behavior["rests_on"] = json!(["float-tolerance:1e-9", "domain:format.pattern"]);
        let mut held_out = claim("held-out", "passed", "tested");
        held_out["rests_on"] = json!(["float-tolerance:1e-9"]);
        let mut bench = claim("budgets", "not_run", "unknown");
        bench["scope"] = json!("bench budgets for 1 function");
        bench["inputs"] = Value::Null;
        bench["reason"] = json!("not timed");
        let (facts, lines) = run(json!([behavior, held_out, bench]));
        assert!(facts.passed());
        assert_eq!(
            facts.new_inputs.as_deref(),
            Some("150 tried, no difference reported.")
        );
        assert_eq!(
            lines,
            [
                "[tested] behavior: 200 inputs, all exports, against the original",
                "[unknown] budgets: bench budgets for 1 function, not timed",
                "Rests on: float-tolerance:1e-9, domain:format.pattern",
                LIMITS,
            ]
        );
    }

    #[test]
    fn a_check_that_did_not_run_or_cannot_be_read_is_unknown() {
        for (outcome, level) in [
            ("not_run", "tested"),
            ("unsupported", "proven"),
            ("timed_out", "tested"),
            ("passed", "certain"),
            ("passed", "proven"),
            ("passed", "bounded"),
            ("", ""),
        ] {
            let (_, lines) = run(json!([claim("equiv", outcome, level)]));
            assert!(lines[0].starts_with("[unknown] equiv: "), "{lines:?}");
            let (facts, _) = run(json!([claim("held-out", outcome, level)]));
            let tried = facts.new_inputs.unwrap();
            assert!(
                tried.starts_with("unknown") || tried == "not tried.",
                "{outcome} {level}: {tried}"
            );
        }
        let mut none = claim("equiv", "passed", "tested");
        none["inputs"]["count"] = json!(0);
        assert_eq!(
            run(json!([none])).1[0],
            "[unknown] equiv: all exports, no inputs were tried"
        );
        for odd in [
            json!("x"),
            json!({"id":"held-out"}),
            json!([7]),
            json!([{}]),
        ] {
            let (_, lines) = run(odd);
            assert!(
                lines[0].starts_with("[unknown] ") && lines[0].ends_with(UNREADABLE),
                "{lines:?}"
            );
        }
    }

    #[test]
    fn a_stronger_level_needs_the_tool_that_showed_it() {
        let mut bounded = claim("bounded", "passed", "bounded");
        bounded["tool"] = json!({"name":"kani","version":"0.60"});
        assert!(run(json!([bounded])).1[0].starts_with("[unknown]"));
        for partial in [json!({}), json!("length 4"), json!({"limit":" "})] {
            bounded["bound"] = partial;
            assert!(run(json!([bounded])).1[0].starts_with("[unknown]"));
        }
        bounded["bound"] = json!({"limit":"8 loop turns","domain":"every i64"});
        bounded["against"] = json!("reference-port");
        assert_eq!(
            run(json!([bounded])).1[0],
            "[bounded] bounded: 150 inputs, all exports, against a reference port, not the original, up to 8 loop turns (every i64), by kani (0.60)"
        );
    }

    #[test]
    fn a_failed_claim_is_never_shown_under_a_match() {
        for stage in ["on", "passed", "slower"] {
            let data = json!({"stage":stage,"cases":3,"matched":3,
                "claims":[claim("canary","failed","tested")]});
            let facts = Facts::read(true, &data);
            assert!(!facts.passed() && facts.title().is_none() && unconfirmed(&data));
        }
        let data = json!({"stage":"gate_failed","cases":3,"matched":3,
            "claims":[claim("held-out","failed","tested")]});
        let facts = Facts::read(false, &data);
        assert_eq!(facts.title(), Some("Gate failed."));
        assert_eq!(
            facts.new_inputs.as_deref(),
            Some("tried, and at least one differs.")
        );
    }

    #[test]
    fn an_answer_other_than_matches_is_never_shown_as_a_match() {
        for answer in ["differs", "not_ready", "unknown", "maybe"] {
            let data = json!({"stage":"passed","cases":3,"matched":3,"answer":answer});
            assert!(Facts::read(true, &data).title().is_none() && unconfirmed(&data));
        }
        let data = json!({"stage":"passed","cases":3,"matched":3,"answer":"matches"});
        assert!(Facts::read(true, &data).passed() && !unconfirmed(&data));
    }

    #[test]
    fn a_language_with_reported_inputs_is_not_called_untried() {
        let held_out = json!({"fresh":50,"explored":0,"perturbed":50,"accepted":0,"failed":0});
        let tried = |file: &str, held_out: Value| {
            let data = json!({"stage":"passed","cases":3,"matched":3,"pick":{"file":file},
                "held_out":held_out});
            Facts::read(true, &data).new_inputs.unwrap()
        };
        assert_eq!(
            tried("a.go", held_out.clone()),
            "100 tried, no difference reported."
        );
        assert_eq!(tried("a.go", Value::Null), "not tried for Go.");
        assert_eq!(tried("a.kt", Value::Null), "not tried for this language.");
        assert!(tried("a.ts", Value::Null).starts_with("unknown"));
        assert!(tried("a.ts", json!({"fresh":50})).starts_with("unknown"));
        let mut boundary = held_out.clone();
        boundary["boundary"] = json!(40);
        assert_eq!(
            tried("a.ts", boundary),
            "140 tried, no difference reported."
        );
        let mut accepted = held_out;
        accepted["accepted"] = json!(2);
        assert_eq!(
            tried("a.ts", accepted),
            "100 tried, 2 with a difference accepted as known."
        );
    }

    #[test]
    fn claim_text_stays_on_one_short_line() {
        let mut c = claim("bench", "not_run", "unknown");
        c["reason"] = json!(format!("a\nInput: private\r{}", "x".repeat(900)));
        let (_, lines) = run(json!([c]));
        assert!(!lines[0].contains(['\n', '\r']) && lines[0].chars().count() < 260);
    }

    #[test]
    fn fields_that_contradict_the_stage_are_not_a_result() {
        for (ok, data) in [
            (false, json!({"stage":"app_matched","cases":3,"matched":3})),
            (true, json!({"stage":"app_matched","cases":3,"matched":3})),
            (
                true,
                json!({"stage":"app_incomplete","cases":3,"matched":3}),
            ),
            (true, json!({"stage":"slower","cases":3,"matched":2})),
            (true, json!({"stage":"slower","cases":3,"matched":4})),
        ] {
            let facts = Facts::read(ok, &data);
            assert!(
                !facts.passed() && !facts.gate_passed() && facts.title().is_none(),
                "{data}"
            );
        }
        let slower = json!({"stage":"slower","cases":3,"matched":3});
        assert!(Facts::read(false, &slower).gate_passed());
    }

    #[test]
    fn counts_too_large_to_add_are_unknown() {
        let data = json!({"stage":"passed","cases":3,"matched":3,"pick":{"file":"a.py"},
            "held_out":{"fresh":u64::MAX,"explored":1,"perturbed":0,"accepted":0,"failed":0}});
        let tried = Facts::read(true, &data).new_inputs.unwrap();
        assert!(tried.starts_with("unknown"), "{tried}");
    }
}
