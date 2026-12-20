//! Keeps signing material away from pull requests. Only a workflow that runs on `workflow_dispatch`
//! alone may read secrets, only as a step's `env:` value, and no workflow runs on
//! `pull_request_target`, which hands secrets to code from forks.

use std::fs;
use std::path::Path;

/// Problems in one workflow file.
fn problems(name: &str, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    if text.contains("pull_request_target") {
        found.push(format!(
            "{name} runs on pull_request_target, which gives fork code the secrets"
        ));
    }
    let dispatch_only = text
        .lines()
        .any(|line| line.trim_end() == "on: workflow_dispatch");
    let in_step_env = step_env_lines(text);
    for (i, line) in text.lines().enumerate() {
        if !reads_secrets(line) {
            continue;
        }
        if !dispatch_only {
            found.push(format!(
                "{name}:{} reads a secret, but {name} does not run on workflow_dispatch alone",
                i + 1
            ));
        }
        if !(in_step_env[i] && is_env_value(line)) {
            found.push(format!(
                "{name}:{} uses a secret outside a step's env: (write NAME: ${{{{ secrets.NAME }}}} under a step's env:)",
                i + 1
            ));
        }
    }
    found
}

/// True when a `${{ ... }}` expression on the line names the `secrets` context, in any form:
/// `secrets.NAME`, `secrets['NAME']`, `toJSON(secrets)`. Comments are skipped.
fn reads_secrets(line: &str) -> bool {
    if line.trim_start().starts_with('#') {
        return false;
    }
    let mut rest = line;
    while let Some(start) = rest.find("${{") {
        let after = &rest[start + 3..];
        let end = after.find("}}").unwrap_or(after.len());
        let expr = &after[..end];
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        for (at, _) in expr.match_indices("secrets") {
            let before = expr[..at].chars().next_back();
            let next = expr[at + 7..].chars().next();
            if !before.is_some_and(word) && !next.is_some_and(word) {
                return true;
            }
        }
        rest = &after[end..];
    }
    false
}

/// For each line, whether it sits inside an `env:` mapping that belongs to a list item of
/// `steps:` (indentation-aware, no YAML parser). Job-level and workflow-level `env:` are false.
fn step_env_lines(text: &str) -> Vec<bool> {
    // Open ancestors: (indent, name). A list item is named "-".
    let mut stack: Vec<(usize, String)> = Vec::new();
    let mut flags = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end();
        let body = line.trim_start();
        if body.is_empty() || body.starts_with('#') {
            flags.push(false);
            continue;
        }
        let mut indent = line.len() - body.len();
        let mut content = body;
        if let Some(rest) = body.strip_prefix("- ") {
            while stack
                .last()
                .is_some_and(|(i, n)| *i > indent || (*i == indent && n == "-"))
            {
                stack.pop();
            }
            stack.push((indent, "-".to_string()));
            content = rest.trim_start();
            indent += body.len() - content.len();
        } else {
            while stack.last().is_some_and(|(i, _)| *i >= indent) {
                stack.pop();
            }
        }
        let ancestors: Vec<&str> = stack.iter().map(|(_, n)| n.as_str()).collect();
        flags.push(ancestors.ends_with(&["steps", "-", "env"]));
        let key_end = content
            .find(": ")
            .or_else(|| content.strip_suffix(':').map(str::len));
        if let Some(end) = key_end {
            stack.push((indent, content[..end].to_string()));
        }
    }
    flags
}

/// `NAME: ${{ secrets.OTHER }}` with upper-case names and nothing else on the line.
fn is_env_value(line: &str) -> bool {
    let upper = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    };
    let Some((key, value)) = line.trim().split_once(": ") else {
        return false;
    };
    let secret = value
        .strip_prefix("${{ secrets.")
        .and_then(|rest| rest.strip_suffix(" }}"));
    upper(key) && secret.is_some_and(upper)
}

#[test]
fn no_workflow_exposes_secrets_to_pull_requests() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/workflows");
    let mut all = Vec::new();
    let mut read = 0;
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "yml" || e == "yaml") {
            let name = format!(".github/workflows/{}", path.file_name().unwrap().display());
            all.extend(problems(&name, &fs::read_to_string(&path).unwrap()));
            read += 1;
        }
    }
    assert!(read > 0, "no workflows found in {}", dir.display());
    assert!(all.is_empty(), "\n{}", all.join("\n"));
}

#[test]
fn the_desktop_workflow_reads_the_signing_secrets() {
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/workflows/desktop.yml"),
    )
    .unwrap();
    assert!(
        text.contains("${{ secrets.MACOS_CERTIFICATE_P12 }}"),
        "the scan would pass without checking anything"
    );
}

#[test]
fn a_secret_in_a_pull_request_workflow_is_reported() {
    let workflow = "on:\n  pull_request:\njobs:\n  a:\n    steps:\n      - env:\n          KEY: ${{ secrets.KEY }}\n";
    let found = problems("pr.yml", workflow);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("pr.yml:7 "), "{found:?}");
}

#[test]
fn a_secret_outside_env_or_pull_request_target_is_reported() {
    let inline =
        "on: workflow_dispatch\njobs:\n  a:\n    steps:\n      - run: echo ${{ secrets.KEY }}\n";
    let found = problems("inline.yml", inline);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("outside a step's env"), "{found:?}");
    let target = "on:\n  pull_request_target:\njobs: {}\n";
    assert_eq!(problems("target.yml", target).len(), 1);
}

#[test]
fn a_dispatch_workflow_with_env_secrets_passes() {
    let workflow = "on: workflow_dispatch\njobs:\n  a:\n    steps:\n      - env:\n          NOTARY_KEY_ID: ${{ secrets.NOTARY_KEY_ID }}\n        run: true\n";
    assert!(problems("ok.yml", workflow).is_empty());
}

#[test]
fn a_job_or_workflow_level_env_secret_is_reported() {
    let job = "on: workflow_dispatch\njobs:\n  a:\n    env:\n      KEY: ${{ secrets.KEY }}\n    steps:\n      - run: true\n";
    let found = problems("job.yml", job);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("job.yml:5 "), "{found:?}");
    let top = "on: workflow_dispatch\nenv:\n  KEY: ${{ secrets.KEY }}\njobs: {}\n";
    assert_eq!(problems("top.yml", top).len(), 1);
}

#[test]
fn step_env_secrets_pass_in_every_step_shape() {
    let first = "on: workflow_dispatch\njobs:\n  a:\n    steps:\n      - env:\n          KEY: ${{ secrets.KEY }}\n        run: true\n";
    assert!(problems("first.yml", first).is_empty());
    let later = "on: workflow_dispatch\njobs:\n  a:\n    env:\n      PLAIN: x\n    steps:\n      - run: true\n      - name: sign\n        env:\n          KEY: ${{ secrets.KEY }}\n          OTHER: ${{ secrets.OTHER }}\n        run: true\n";
    assert!(problems("later.yml", later).is_empty());
    let after = "on: workflow_dispatch\njobs:\n  a:\n    steps:\n      - name: sign\n        env:\n          PLAIN: x\n        run: true\n    env:\n      KEY: ${{ secrets.KEY }}\n";
    assert_eq!(problems("after.yml", after).len(), 1);
}

#[test]
fn bracket_and_object_secret_forms_are_reported() {
    for expr in ["secrets['KEY']", "toJSON(secrets)", "secrets.KEY"] {
        let pr = format!(
            "on:\n  pull_request:\njobs:\n  a:\n    steps:\n      - run: echo ${{{{ {expr} }}}}\n"
        );
        assert!(!problems("pr.yml", &pr).is_empty(), "{expr} passed");
        let dispatch = format!(
            "on: workflow_dispatch\njobs:\n  a:\n    steps:\n      - run: echo ${{{{ {expr} }}}}\n"
        );
        assert!(!problems("d.yml", &dispatch).is_empty(), "{expr} passed");
    }
    let prose = "on: workflow_dispatch\njobs:\n  a:\n    steps:\n      # secrets live here\n      - run: echo \"no signing secrets\"\n";
    assert!(problems("prose.yml", prose).is_empty());
}
