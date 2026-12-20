//! Keeps the bundled Rust Anything version consistent. The docs and the badge name the one in the
//! published app; the workflows name the one the next build downloads, which is never older.

use std::fs;
use std::path::Path;

/// Text that comes right before a pinned version in the files we check.
const MARKERS: [&str; 5] = [
    "rust anything ",
    "rust-anything-v",
    "rust-anything/releases/download/v",
    "rust-anything/releases/tag/v",
    "rust_anything-",
];

const PUBLISHED: [&str; 3] = ["README.md", "docs/rustify.md", "docs/release.md"];
const BUILDS: [&str; 2] = [
    ".github/workflows/desktop.yml",
    ".github/workflows/checks.yml",
];

/// Every `(line, version)` pin found in `text`.
fn pins(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let lower = line.to_ascii_lowercase();
        // "6.1.0 or newer" is a minimum for people running the CLI, not the bundled version.
        if lower.contains("or newer") {
            continue;
        }
        for marker in MARKERS {
            for (at, _) in lower.match_indices(marker) {
                let rest = &line[at + marker.len()..];
                let version: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                let version = version.trim_end_matches('.');
                if version.contains('.') && version.starts_with(|c: char| c.is_ascii_digit()) {
                    found.push((i + 1, version.to_string()));
                }
            }
        }
    }
    found
}

/// Problems across `files` (name, content). The first pin found in the first
/// file that has one is the reference; every other pin must match it.
fn mismatches(files: &[(&str, String)]) -> Vec<String> {
    let mut reference: Option<(String, String)> = None;
    let mut problems = Vec::new();
    for (name, text) in files {
        for (line, version) in pins(text) {
            match &reference {
                None => reference = Some((name.to_string(), version)),
                Some((ref_file, ref_version)) if *ref_version != version => problems.push(format!(
                    "{name}:{line} pins Rust Anything {version} but {ref_file} pins {ref_version}. Update {name} to match."
                )),
                Some(_) => {}
            }
        }
    }
    problems
}

fn read(root: &Path, name: &str) -> String {
    fs::read_to_string(root.join(name)).unwrap_or_else(|e| panic!("cannot read {name}: {e}"))
}

#[test]
fn bundled_engine_version_is_the_same_everywhere() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let all = |names: &[&'static str]| -> Vec<(&str, String)> {
        names.iter().map(|f| (*f, read(root, f))).collect()
    };
    let (published, builds) = (all(&PUBLISHED), all(&BUILDS));
    let mut problems = mismatches(&published);
    problems.extend(mismatches(&builds));
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
    let (_, shipped) = pins(&published[0].1).remove(0);
    let (_, next) = pins(&builds[0].1).remove(0);
    assert!(
        numbers(&next) >= numbers(&shipped),
        "{} downloads Rust Anything {next}, older than the {shipped} in the published app",
        BUILDS[0]
    );
}

fn numbers(version: &str) -> Vec<u32> {
    version.split('.').map(|n| n.parse().unwrap()).collect()
}

#[test]
fn the_pin_scan_still_finds_the_pins() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for name in [
        ".github/workflows/desktop.yml",
        "README.md",
        "docs/rustify.md",
        "docs/release.md",
    ] {
        assert!(
            !pins(&read(root, name)).is_empty(),
            "{name} no longer has a pin the check can read; update MARKERS in tests/engine_pins.rs"
        );
    }
    let workflow = pins(&read(root, ".github/workflows/desktop.yml"));
    assert!(
        workflow.len() >= 2,
        "the workflow pins the version in the archive name and the URL"
    );
}

#[test]
fn a_stale_fixture_is_reported_with_its_file_and_line() {
    let workflow = "      - run: curl https://github.com/erkamyaman/rust-anything/releases/download/v6.1.0/x\n\
                    archive=\"rust-anything-v6.1.0-${triplet}.zip\"\n";
    let stale_readme = "Intro\nThe desktop bundles include Rust Anything 6.0.2. Install Git.\n";
    let stale_badge = "<img src=\"https://img.shields.io/badge/Rust_Anything-5.9.0-b34a1a\">\n";
    let files = [
        ("desktop.yml", workflow.to_string()),
        ("README.md", stale_readme.to_string()),
        ("badge.md", stale_badge.to_string()),
    ];
    let problems = mismatches(&files);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].starts_with("README.md:2 "), "{problems:?}");
    assert!(problems[0].contains("6.0.2") && problems[0].contains("6.1.0"));
    assert!(problems[1].starts_with("badge.md:1 "), "{problems:?}");
}

#[test]
fn matching_fixtures_pass_and_sentence_dots_are_not_part_of_a_version() {
    let files = [
        ("a.md", "Use Rust Anything 6.1.0. Then go on.\n".to_string()),
        (
            "b.md",
            "[tag](https://github.com/erkamyaman/rust-anything/releases/tag/v6.1.0)\n".to_string(),
        ),
    ];
    assert!(mismatches(&files).is_empty());
    assert_eq!(pins("Rust Anything 6.1.0."), vec![(1, "6.1.0".to_string())]);
    assert!(pins("Install Rust Anything 6.1.0 or newer.").is_empty());
    assert!(pins("Rust Anything is fast").is_empty());
}
