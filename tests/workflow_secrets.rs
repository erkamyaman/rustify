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
    for (i, line) in text.lines().enumerate() {
        if !line.contains("secrets.") {
            continue;
        }
        if !dispatch_only {
            found.push(format!(
                "{name}:{} reads a secret, but {name} does not run on workflow_dispatch alone",
                i + 1
            ));
        }
        if !is_env_value(line) {
            found.push(format!(
                "{name}:{} uses a secret outside a step's env: (write NAME: ${{{{ secrets.NAME }}}})",
                i + 1
            ));
        }
    }
    found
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
