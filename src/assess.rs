use crate::job::Job;
use crate::projects::{Candidate, Class};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const ENDPOINT: &str = "https://mcp.rustanything.ai/mcp";
pub const PRO_PAGE: &str = "https://rustanything.ai/pro";

#[derive(Debug, Clone, Default)]
pub struct Unit {
    pub id: String,
    pub name: String,
    pub file: String,
    pub line: u64,
    pub p: f64,
    pub child_pct: Option<f64>,
    pub ns_per_call: Option<f64>,
    pub loc: Option<u64>,
    pub portable: bool,
    pub ceiling: Option<f64>,
    pub self_p: Option<f64>,
    pub inside: Vec<(String, f64)>,
    pub apart: Vec<String>,
    pub blocked: String,
    pub class: Option<(Class, String)>,
}

impl Unit {
    pub fn label(&self) -> String {
        format!("{} ({}:{})", self.name, self.file, self.line)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Measured {
    pub language: String,
    pub total_ms: f64,
    pub repo_pct: f64,
    pub units: Vec<Unit>,
    pub deps: Vec<String>,
    pub whole: Option<Whole>,
    pub answer: Option<Answer>,
    pub note: String,
}

#[derive(Debug, Clone, Default)]
pub struct Answer {
    pub title: String,
    pub why: String,
    pub next: String,
    pub class: Class,
    pub target: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ask {
    pub root: PathBuf,
    pub command: String,
    pub scope: &'static str,
}

pub fn starts(scope: &str) -> usize {
    if matches!(scope, "cli" | "http") {
        2
    } else {
        1
    }
}

#[derive(Debug, Clone, Default)]
pub struct Whole {
    pub scope: &'static str,
    pub files: u64,
    pub app_loc: u64,
    pub startup_ms: Option<f64>,
    pub runtime_rss_mb: Option<f64>,
    pub peak_rss_mb: Option<f64>,
}

#[derive(Clone, Default)]
pub struct State {
    pub scope: &'static str,
    pub target: String,
    pub key: String,
    pub key_draft: String,
    pub measuring: bool,
    pub scoring: bool,
    pub measured: Option<Measured>,
    pub scored: Option<Value>,
    pub preview: bool,
    pub error: String,
    pub job: Job,
}

impl State {
    pub fn target(&self) -> Option<f64> {
        let t = self.target.trim().trim_end_matches(['x', 'X']);
        let t = if t.is_empty() { "1.3" } else { t };
        t.parse::<f64>().ok().filter(|t| *t > 1.0 && *t <= 100.0)
    }
}

fn language(raw: &str) -> Option<&'static str> {
    Some(match raw.to_ascii_lowercase().as_str() {
        "ts" | "js" | "typescript" | "javascript" => "js",
        "python" => "python",
        "go" => "go",
        "java" => "java",
        "ruby" => "ruby",
        _ => return None,
    })
}

fn loc(path: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.lines().filter(|l| !l.trim().is_empty()).count() as u64)
}

pub fn from_profile(report: &Value, root: &Path, workload: &[String]) -> Result<Measured, String> {
    let raw = report["language"].as_str().unwrap_or_default();
    let language = language(raw)
        .ok_or_else(|| format!("Rust Anything Pro does not score {raw:?} projects yet."))?;
    let skip: Vec<&str> = workload
        .iter()
        .filter_map(|a| Path::new(a).file_name().and_then(|n| n.to_str()))
        .collect();
    let mut units: Vec<Unit> = Vec::new();
    let mut rows: Vec<&Value> = Vec::new();
    for h in report["hot"].as_array().into_iter().flatten() {
        let (Some(name), Some(file)) = (h["name"].as_str(), h["file"].as_str()) else {
            continue;
        };
        let file_name = Path::new(file)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(file);
        if h["unit"].is_null()
            || h["exported"] != true
            || skip.contains(&file_name)
            || units.iter().any(|u| u.name == name && u.file == file)
        {
            continue;
        }
        let blocked = blocked(h);
        units.push(Unit {
            id: format!("u{}", units.len() + 1),
            name: name.into(),
            file: file.into(),
            line: h["line"].as_u64().unwrap_or(0),
            p: (h["total_pct"].as_f64().unwrap_or(0.0) / 100.0).clamp(0.0, 1.0),
            child_pct: h["child_pct"].as_f64().filter(|c| *c > 0.0),
            ns_per_call: h["ns_per_call"].as_f64(),
            loc: loc(&root.join(file)),
            portable: blocked.is_empty(),
            blocked,
            ceiling: h["ceiling"].as_f64(),
            ..Default::default()
        });
        rows.push(h);
        if units.len() == 200 {
            break;
        }
    }
    let total_ms = report["total_ms"].as_f64().unwrap_or(0.0);
    add_overlap(&mut units, &rows, total_ms);
    if report["nesting"]["status"] == "complete" {
        add_apart(&mut units, &rows);
    }
    Ok(Measured {
        language: language.into(),
        total_ms,
        repo_pct: report["repo_pct"].as_f64().unwrap_or(0.0),
        units,
        deps: public_deps(root),
        ..Default::default()
    })
}

fn blocked(h: &Value) -> String {
    let waits = h["child_pct"].as_f64().unwrap_or(0.0);
    if let Some(why) = h["js_only"].as_str() {
        format!("Rust Anything keeps this function in the original: {why}.")
    } else if h["portable"] != true {
        "Its file has to stay in the original. rust-anything analyze says why.".into()
    } else if h["profile_separately"] == true {
        "Its time is spent in threads or a pool. Profile that work on its own first.".into()
    } else if waits >= 50.0 {
        format!("It spends {waits:.0}% of its time waiting for other programs.")
    } else if h["params"].as_array().is_some_and(Vec::is_empty) {
        "It takes no arguments, so there are no inputs to record.".into()
    } else {
        String::new()
    }
}

pub fn from_worth_it(result: &Value, root: &Path, workload: &[String]) -> Result<Measured, String> {
    if !result["profile"].is_object() {
        return Err("rust-anything worth-it answered without its profile.".into());
    }
    let mut m = from_profile(&result["profile"], root, workload)?;
    let candidates: Vec<Candidate> = result["candidates"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Candidate::read)
        .collect();
    for u in &mut m.units {
        match candidates
            .iter()
            .find(|c| c.name == u.name && c.file == u.file && c.line == u.line)
        {
            Some(c) => {
                u.portable = true;
                u.blocked.clear();
                u.class = Some((c.class, c.why.clone()));
            }
            None => {
                u.portable = false;
                if u.blocked.is_empty() {
                    u.blocked = "Rust Anything does not list it as a function to port.".into();
                }
            }
        }
    }
    let text = |k: &str| result[k].as_str().unwrap_or_default().to_string();
    m.answer = Some(Answer {
        title: verdict_title(&text("verdict")),
        why: text("why"),
        next: text("next"),
        class: Class::read(&result["class"]),
        target: result["target"].as_f64().unwrap_or_default(),
    });
    Ok(m)
}

pub fn verdict_title(value: &str) -> String {
    match value {
        "keep-the-original" => "Keep the original",
        "worth-a-closer-look" => "Worth a closer look",
        "only-a-larger-port" => "Only a larger port could pay off",
        "not-enough-evidence" => "Not enough evidence",
        other => other,
    }
    .into()
}

pub fn shadowed(units: &[Unit], i: usize) -> bool {
    units[..i]
        .iter()
        .any(|u| u.portable && u.name == units[i].name)
}

fn round4(x: f64) -> f64 {
    (x * 10_000.0).round() / 10_000.0
}

fn add_overlap(units: &mut [Unit], rows: &[&Value], total_ms: f64) {
    if total_ms <= 0.0 {
        return;
    }
    let shares: Vec<(String, f64)> = units.iter().map(|u| (u.id.clone(), round4(u.p))).collect();
    for (i, (unit, h)) in units.iter_mut().zip(rows).enumerate() {
        let p = shares[i].1;
        unit.self_p = h["self_ms"]
            .as_f64()
            .map(|own| round4(own / total_ms))
            .filter(|own| (0.0..=p).contains(own));
        for c in h["callers"].as_array().into_iter().flatten() {
            let Some(j) = rows
                .iter()
                .position(|r| ["file", "name", "line"].iter().all(|k| r[k] == c[k]))
            else {
                continue;
            };
            let share = round4(c["ms"].as_f64().unwrap_or(0.0) / total_ms);
            let (id, caller_p) = &shares[j];
            if j != i
                && share > 0.0
                && share <= p.min(*caller_p)
                && unit.inside.iter().all(|(known, _)| known != id)
            {
                unit.inside.push((id.clone(), share));
            }
        }
    }
}

fn add_apart(units: &mut [Unit], rows: &[&Value]) {
    let same = |a: &Value, b: &Value| ["file", "name", "line"].iter().all(|k| a[k] == b[k]);
    let ran_inside = |inner: &Value, outer: &Value| {
        inner["above"]
            .as_array()
            .map(|above| above.iter().any(|a| same(a, outer)))
    };
    for i in 0..units.len() {
        for j in i + 1..units.len() {
            let (a, b) = (&units[i], &units[j]);
            let listed = |u: &Unit, id: &str| u.inside.iter().any(|(known, _)| known == id);
            let never = ran_inside(rows[i], rows[j]) == Some(false)
                && ran_inside(rows[j], rows[i]) == Some(false);
            if never && !listed(a, &b.id) && !listed(b, &a.id) && round4(a.p) + round4(b.p) <= 1.0 {
                let (first, second) = (a.id.clone(), b.id.clone());
                units[i].apart.push(second);
                units[j].apart.push(first);
            }
        }
    }
}

pub fn share_of_run(plan: &Value) -> String {
    let pct = |v: &Value| v.as_f64().map(|x| format!("{:.0}", x * 100.0));
    match (pct(&plan["share"]["lo"]), pct(&plan["share"]["hi"])) {
        (Some(lo), Some(hi)) if lo != hi => format!("{lo}-{hi}%"),
        (Some(lo), Some(_)) => format!("{lo}%"),
        _ => format!("{}%", pct(&plan["p"]).unwrap_or_else(|| "0".into())),
    }
}

pub fn public_deps(root: &Path) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(text) = std::fs::read_to_string(root.join("package.json"))
        && let Ok(pkg) = serde_json::from_str::<Value>(&text)
        && let Some(deps) = pkg["dependencies"].as_object()
    {
        names.extend(deps.keys().cloned());
    }
    if let Ok(text) = std::fs::read_to_string(root.join("requirements.txt")) {
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with(['#', '-']) {
                continue;
            }
            let name: String = line
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                .collect();
            if !name.is_empty() {
                names.push(name);
            }
        }
    }
    if let Ok(text) = std::fs::read_to_string(root.join("go.mod")) {
        let mut block = false;
        for line in text.lines().map(str::trim) {
            let spec = if block {
                if line == ")" {
                    block = false;
                    continue;
                }
                line
            } else if line == "require (" {
                block = true;
                continue;
            } else if let Some(rest) = line.strip_prefix("require ") {
                rest
            } else {
                continue;
            };
            if let Some(module) = spec.split_whitespace().next()
                && !spec.contains("// indirect")
            {
                names.push(module.into());
            }
        }
    }
    names.sort();
    names.dedup();
    names.truncate(300);
    names
}

pub fn request(m: &Measured, target: f64) -> Value {
    let units: Vec<Value> = m
        .units
        .iter()
        .map(|u| {
            let mut v = json!({ "ref": u.id, "p": round4(u.p), "portable": u.portable });
            if let Some(n) = u.ns_per_call {
                v["ns_per_call"] = json!((n * 10.0).round() / 10.0);
            }
            if let Some(c) = u.child_pct {
                v["child_pct"] = json!((c * 10.0).round() / 10.0);
            }
            if let Some(l) = u.loc {
                v["loc"] = json!(l);
            }
            if let Some(own) = u.self_p {
                v["self_p"] = json!(own);
            }
            for (caller, share) in &u.inside {
                v["inside"][caller] = json!(share);
            }
            if !u.apart.is_empty() {
                v["apart"] = json!(u.apart);
            }
            v
        })
        .collect();
    let deps: Vec<Value> = m
        .deps
        .iter()
        .enumerate()
        .map(|(i, name)| json!({ "ref": format!("d{}", i + 1), "name": name }))
        .collect();
    let r1 = |x: f64| (x * 10.0).round() / 10.0;
    let mut measurement = json!({
        "tier": "measured",
        "total_ms": r1(m.total_ms),
        "repo_pct": r1(m.repo_pct),
    });
    let scope = match &m.whole {
        Some(w) => {
            measurement["runs"] = json!(1);
            measurement["files"] = json!(w.files);
            measurement["app_loc"] = json!(w.app_loc);
            for (key, value) in [
                ("startup_ms", w.startup_ms),
                ("runtime_rss_mb", w.runtime_rss_mb),
                ("peak_rss_mb", w.peak_rss_mb),
            ] {
                if let Some(v) = value {
                    measurement[key] = json!(r1(v));
                }
            }
            w.scope
        }
        None => "function",
    };
    json!({
        "schema": "rust-anything/worth-it-request@1",
        "goal": "speed",
        "scope": scope,
        "target": target,
        "language": m.language,
        "measurement": measurement,
        "units": units,
        "deps": deps,
    })
}

fn runtime(language: &str) -> Option<(&'static str, &'static [&'static str])> {
    match language {
        "python" => Some(("python3", &["-c", "pass"])),
        "js" => Some(("node", &["-e", "0"])),
        "ruby" => Some(("ruby", &["-e", "0"])),
        "java" => Some(("java", &["-version"])),
        _ => None,
    }
}

fn extensions(language: &str) -> &'static [&'static str] {
    match language {
        "python" => &["py"],
        "js" => &["js", "ts", "mjs", "cjs", "jsx", "tsx"],
        "go" => &["go"],
        "java" => &["java"],
        "ruby" => &["rb"],
        _ => &[],
    }
}

pub fn source_files(root: &Path, language: &str) -> Vec<PathBuf> {
    let exts = extensions(language);
    let listed = std::process::Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success());
    let Some(out) = listed else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(|p| root.join(p))
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| exts.contains(&e))
                && p.symlink_metadata().is_ok_and(|m| m.is_file())
        })
        .collect()
}

#[cfg(unix)]
fn run_peak_mb(job: &Job, program: &str, args: &[String], root: &Path) -> Option<(f64, f64)> {
    use std::process::Stdio;
    job.check().ok()?;
    let start = std::time::Instant::now();
    let child = crate::process(program)
        .args(args)
        .current_dir(root)
        .env("PATH", crate::tool_path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let pid = i32::try_from(child.id()).ok()?;
    let mut status = 0;
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    job.track(child.id(), true);
    let waited = unsafe { libc::wait4(pid, &mut status, 0, &mut usage) };
    job.track(child.id(), false);
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    if waited != pid {
        return None;
    }
    let bytes = if cfg!(target_os = "macos") {
        usage.ru_maxrss as f64
    } else {
        usage.ru_maxrss as f64 * 1024.0
    };
    Some((ms, bytes / 1_048_576.0))
}

#[cfg(not(unix))]
fn run_peak_mb(job: &Job, program: &str, args: &[String], root: &Path) -> Option<(f64, f64)> {
    let start = std::time::Instant::now();
    job.run(
        crate::process(program)
            .args(args)
            .current_dir(root)
            .env("PATH", crate::tool_path())
            .stdin(std::process::Stdio::null()),
    )
    .ok()?;
    Some((start.elapsed().as_secs_f64() * 1000.0, f64::NAN))
}

pub fn measure_whole(
    job: &Job,
    scope: &'static str,
    root: &Path,
    language: &str,
    workload: &[String],
) -> Whole {
    let files = source_files(root, language);
    let app_loc = files.iter().filter_map(|p| loc(p)).sum();
    let mut whole = Whole {
        scope,
        files: files.len() as u64,
        app_loc,
        ..Default::default()
    };
    if let Some((program, args)) = runtime(language) {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let mut samples: Vec<(f64, f64)> = (0..5)
            .filter_map(|_| run_peak_mb(job, program, &args, root))
            .collect();
        samples.sort_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((ms, rss)) = samples.get(samples.len() / 2) {
            whole.startup_ms = Some(*ms);
            whole.runtime_rss_mb = rss.is_finite().then_some(*rss);
        }
    } else if language == "go" {
        whole.startup_ms = Some(0.0);
    }
    if let Some((program, args)) = workload.split_first() {
        whole.peak_rss_mb = run_peak_mb(job, program, args, root)
            .map(|(_, rss)| rss)
            .filter(|r| r.is_finite());
    }
    whole
}

pub fn names(m: &Measured) -> BTreeMap<String, String> {
    let mut map: BTreeMap<String, String> =
        m.units.iter().map(|u| (u.id.clone(), u.label())).collect();
    for (i, d) in m.deps.iter().enumerate() {
        map.insert(format!("d{}", i + 1), d.clone());
    }
    map
}

pub fn with_names(text: &str, names: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}").map(|end| (&after[..end], end)) {
            Some((id, end)) if names.contains_key(id) => {
                out.push('`');
                out.push_str(&names[id].replace('`', "'"));
                out.push('`');
                rest = &after[end + 2..];
            }
            _ => {
                out.push_str("{{");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn key_path() -> Option<PathBuf> {
    dirs::config_dir()
        .filter(|p| p.is_absolute())
        .map(|p| p.join("rustify/pro-key"))
}

pub fn load_key() -> String {
    key_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|k| k.trim().to_string())
        .unwrap_or_default()
}

pub fn save_key(key: &str) -> Result<(), String> {
    let path = key_path().ok_or("No settings folder is available.")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    if key.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    }
    std::fs::write(&path, key).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn score(key: &str, request: &Value) -> Result<Value, String> {
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": "worth_it_score", "arguments": { "request": request } },
    });
    let mut response = ureq::post(ENDPOINT)
        .header("Authorization", &format!("Bearer {key}"))
        .header("Accept", "application/json, text/event-stream")
        .config()
        .http_status_as_error(false)
        .build()
        .send_json(&body)
        .map_err(|e| format!("Could not reach Rust Anything Pro: {e}"))?;
    let status = response.status().as_u16();
    let reply: Value = response
        .body_mut()
        .read_json()
        .map_err(|e| format!("Rust Anything Pro sent an unreadable reply ({status}): {e}"))?;
    if status == 401 || status == 403 {
        return Err(
            "Rust Anything Pro did not accept this key. Check it on rustanything.ai/pro.".into(),
        );
    }
    if let Some(e) = reply["error"]
        .as_str()
        .or(reply["error"]["message"].as_str())
    {
        return Err(e.to_string());
    }
    let result = &reply["result"];
    if result["isError"] == true {
        return Err(result["content"][0]["text"]
            .as_str()
            .unwrap_or("Scoring failed.")
            .to_string());
    }
    let scored = result["structuredContent"].clone();
    if scored["verdict"]["value"].is_string() {
        Ok(scored)
    } else {
        Err(format!(
            "Rust Anything Pro answered {status} without a verdict."
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Value {
        json!({
            "language": "python",
            "total_ms": 953.4,
            "repo_pct": 75.0,
            "command": ["python3", "bench.py"],
            "hot": [
                { "name": "<module>", "file": "bench.py", "line": 1, "unit": "bench.py", "exported": true, "total_pct": 97.0 },
                { "name": "title_case", "file": "textkit.py", "line": 4, "unit": "textkit.py", "exported": true,
                  "total_pct": 22.0, "ns_per_call": 2756.8, "portable": true, "ceiling": 1.29 },
                { "name": "helper", "file": "textkit.py", "line": 40, "unit": null, "exported": false, "total_pct": 9.0 },
                { "name": "parse_kv", "file": "textkit.py", "line": 30, "unit": "textkit.py", "exported": true,
                  "total_pct": 12.0, "portable": false, "ceiling": 1.14 }
            ]
        })
    }

    #[test]
    fn the_request_carries_refs_and_numbers_but_never_names() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("textkit.py"),
            "def title_case(s):\n\n    return s\n",
        )
        .unwrap();
        std::fs::write(
            root.path().join("requirements.txt"),
            "# pinned\nrequests==2.32\n-e ./local\n",
        )
        .unwrap();
        let m = from_profile(
            &profile(),
            root.path(),
            &["python3".into(), "bench.py".into()],
        )
        .unwrap();
        assert_eq!(
            m.units.iter().map(|u| u.name.as_str()).collect::<Vec<_>>(),
            ["title_case", "parse_kv"]
        );
        assert_eq!(m.units[0].loc, Some(2));
        let req = request(&m, 1.5).to_string();
        for secret in ["title_case", "parse_kv", "textkit", "bench.py"] {
            assert!(!req.contains(secret), "{secret} leaked into {req}");
        }
        assert!(
            req.contains("\"requests\"")
                && req.contains("\"u2\"")
                && req.contains("\"portable\":false")
        );
    }

    fn nested(callers: Value) -> Value {
        let row = |name: &str, line: u64, self_ms: f64, callers: Value| {
            json!({ "name": name, "file": "a.py", "line": line, "unit": "a.py", "exported": true,
                    "portable": true, "total_pct": 20.0, "self_ms": self_ms, "callers": callers })
        };
        json!({
            "language": "python",
            "total_ms": 1000.0,
            "command": ["python3", "bench.py"],
            "hot": [row("outer", 1, 0.0, json!([])), row("inner", 9, 200.0, callers)]
        })
    }

    fn units_of(report: &Value) -> Value {
        let m = from_profile(report, Path::new("/nonexistent"), &[]).unwrap();
        request(&m, 1.3)["units"].clone()
    }

    #[test]
    fn nested_functions_send_their_own_time_and_their_callers_by_ref() {
        let units = units_of(&nested(
            json!([{ "name": "outer", "file": "a.py", "line": 1, "ms": 200.0 }]),
        ));
        assert_eq!(units[0]["self_p"], 0.0);
        assert!(units[0].get("inside").is_none());
        assert_eq!(units[1]["self_p"], 0.2);
        assert_eq!(units[1]["inside"], json!({ "u1": 0.2 }));
        assert!(!units.to_string().contains("outer"));
    }

    #[test]
    fn impossible_or_unlisted_overlap_is_left_out() {
        let caller = |name: &str, line: u64, ms: f64| json!({ "name": name, "file": "a.py", "line": line, "ms": ms });
        for wrong in [
            caller("outer", 1, 900.0),
            caller("outer", 2, 200.0),
            caller("unlisted", 1, 200.0),
            caller("inner", 9, 200.0),
            caller("outer", 1, 0.0),
        ] {
            let units = units_of(&nested(json!([wrong])));
            assert!(units[1].get("inside").is_none(), "{wrong} gave {units}");
        }
        let mut report = nested(json!([]));
        report["hot"][1]["self_ms"] = json!(900.0);
        assert!(units_of(&report)[1].get("self_p").is_none());
        report["total_ms"] = json!(0.0);
        assert!(units_of(&report)[0].get("self_p").is_none());
    }

    fn with_above(above: [Value; 2], status: &str) -> Value {
        let mut report = nested(json!([]));
        for (row, above) in report["hot"].as_array_mut().unwrap().iter_mut().zip(above) {
            row["above"] = above;
        }
        report["nesting"] = json!({ "status": status });
        report
    }

    #[test]
    fn functions_that_never_run_inside_each_other_are_sent_as_apart() {
        let units = units_of(&with_above([json!([]), json!([])], "complete"));
        assert_eq!(units[0]["apart"], json!(["u2"]));
        assert_eq!(units[1]["apart"], json!(["u1"]));

        let outer = json!([{ "name": "outer", "file": "a.py", "line": 1 }]);
        let mut full = with_above([json!([]), json!([])], "complete");
        for row in full["hot"].as_array_mut().unwrap() {
            row["total_pct"] = json!(60.0);
        }
        for report in [
            with_above([json!([]), outer], "complete"),
            with_above([json!([]), json!([])], "unknown"),
            with_above([json!([]), Value::Null], "complete"),
            nested(json!([])),
            full,
        ] {
            for u in units_of(&report).as_array().unwrap() {
                assert!(u.get("apart").is_none(), "{report}");
            }
        }
    }

    #[test]
    fn a_function_that_go_would_refuse_is_not_portable_and_says_why() {
        let why = |key: &str, value: Value| {
            let mut report = profile();
            report["hot"][1][key] = value;
            let m = from_profile(&report, Path::new("/nonexistent"), &[]).unwrap();
            let u = m.units.iter().find(|u| u.name == "title_case").unwrap();
            assert_eq!(u.portable, u.blocked.is_empty());
            assert_eq!(
                request(&m, 1.3)["units"][usize::from(u.id == "u2")]["portable"],
                u.portable
            );
            u.blocked.clone()
        };
        assert_eq!(why("params", json!(["s"])), "");
        assert!(why("js_only", json!("takes or returns a function")).contains("takes or returns"));
        assert!(why("portable", json!(false)).contains("has to stay"));
        assert!(why("params", json!([])).contains("no arguments"));
        assert!(why("child_pct", json!(80.0)).contains("80%"));
        assert!(why("profile_separately", json!(true)).contains("on its own"));
    }

    #[test]
    fn the_verdict_and_the_table_come_from_one_result() {
        let result = json!({
            "schema": "rust-anything/worth-it@1", "target": 1.2, "class": "experimental",
            "verdict": "worth-a-closer-look", "why": "Up to 1.29x.", "next": "Port one.",
            "candidates": [{ "name": "parse_kv", "file": "textkit.py", "line": 30, "share": 12.0,
                             "ceiling": 1.14, "class": "experimental", "why": "caution" }],
            "profile": profile(),
        });
        let m = from_worth_it(&result, Path::new("/nonexistent"), &[]).unwrap();
        let answer = m.answer.unwrap();
        assert_eq!(answer.title, "Worth a closer look");
        assert_eq!(answer.class, Class::Experimental);
        let shown: Vec<_> = m
            .units
            .iter()
            .skip(1)
            .map(|u| (u.portable, u.blocked.is_empty()))
            .collect();
        assert_eq!(shown, [(false, false), (true, true)]);
    }

    #[test]
    fn a_profile_without_own_times_keeps_the_old_request() {
        let units = units_of(&profile());
        for u in units.as_array().unwrap() {
            assert!(u.get("self_p").is_none() && u.get("inside").is_none());
        }
    }

    #[test]
    fn a_plan_shows_its_share_as_a_range_only_when_it_is_one() {
        let shown = |plan: Value| share_of_run(&plan);
        assert_eq!(
            shown(json!({ "p": 0.2, "share": { "lo": 0.2, "hi": 0.6 } })),
            "20-60%"
        );
        assert_eq!(
            shown(json!({ "p": 0.4, "share": { "lo": 0.4, "hi": 0.4 } })),
            "40%"
        );
        assert_eq!(shown(json!({ "p": 0.34 })), "34%");
    }

    #[test]
    fn names_come_back_only_for_known_refs() {
        let m = Measured {
            units: vec![Unit {
                id: "u1".into(),
                name: "f".into(),
                file: "a.py".into(),
                line: 3,
                ..Default::default()
            }],
            deps: vec!["requests".into()],
            ..Default::default()
        };
        let text = with_names("port {{u1}} then {{d1}}, not {{u9}} or {{", &names(&m));
        assert_eq!(text, "port `f (a.py:3)` then `requests`, not {{u9}} or {{");
    }

    #[test]
    fn targets_default_to_1_3_and_reject_nonsense() {
        let at = |t: &str| {
            State {
                target: t.into(),
                ..Default::default()
            }
            .target()
        };
        assert_eq!(at(""), Some(1.3));
        assert_eq!(at("2x"), Some(2.0));
        assert_eq!(at("0.5"), None);
        assert_eq!(at("1"), None);
        assert_eq!(at("fast"), None);
    }

    #[test]
    fn go_modules_list_direct_requirements_only() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("go.mod"),
            "module x\n\nrequire github.com/a/b v1.0.0\nrequire (\n\tgithub.com/c/d v0.1.0\n\tgithub.com/e/f v1.2.0 // indirect\n)\n",
        )
        .unwrap();
        assert_eq!(
            public_deps(root.path()),
            ["github.com/a/b", "github.com/c/d"]
        );
    }
}

#[cfg(test)]
mod live {
    #[test]
    #[ignore = "needs RUSTIFY_PRO_KEY and the network"]
    fn scores_against_rust_anything_pro() {
        let key = std::env::var("RUSTIFY_PRO_KEY").unwrap();
        let m = super::Measured {
            language: "python".into(),
            total_ms: 950.0,
            repo_pct: 75.0,
            units: vec![super::Unit {
                id: "u1".into(),
                p: 0.22,
                portable: true,
                loc: Some(80),
                ..Default::default()
            }],
            deps: vec!["requests".into()],
            ..Default::default()
        };
        let v = super::score(&key, &super::request(&m, 1.15)).unwrap();
        assert!(v["verdict"]["value"].is_string(), "{v}");
        assert!(super::score("rak_wrong", &super::request(&m, 1.15)).is_err());
    }
}

#[cfg(test)]
mod whole_tests {
    use super::*;

    #[test]
    fn a_whole_app_request_carries_scope_size_and_memory_but_no_names() {
        let root = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(root.path())
                .output()
                .unwrap()
        };
        git(&["init", "-q"]);
        std::fs::write(
            root.path().join("app.py"),
            "import sys\n\nprint(sys.argv)\n",
        )
        .unwrap();
        std::fs::write(root.path().join("notes.txt"), "not code\n").unwrap();
        git(&["add", "-A"]);
        let whole = measure_whole(
            &Job::default(),
            "cli",
            root.path(),
            "python",
            &["python3".into(), "app.py".into()],
        );
        assert_eq!((whole.files, whole.app_loc), (1, 2));
        assert!(whole.startup_ms.is_some_and(|ms| ms > 0.0));
        if cfg!(unix) {
            assert!(whole.peak_rss_mb.is_some_and(|mb| mb > 1.0));
        }
        let m = Measured {
            language: "python".into(),
            total_ms: 40.0,
            whole: Some(whole),
            ..Default::default()
        };
        let req = request(&m, 1.5);
        assert_eq!(req["scope"], "cli");
        assert_eq!(req["measurement"]["app_loc"], 2);
        assert!(!req.to_string().contains("app.py"));
    }
}
