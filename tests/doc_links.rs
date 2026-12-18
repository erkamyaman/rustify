//! Checks the relative links in tracked Markdown: the target file must exist and
//! a `#fragment` must name a heading (or an `id`/`name` anchor) in it. Links
//! inside fenced code blocks and inline code are ignored, and `%20`-style
//! escapes are decoded before the file is looked up.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Lines of `text` that are outside fenced code blocks, as `(line number, line)`.
fn prose_lines(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for (i, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        let run = |c: char| trimmed.chars().take_while(|x| *x == c).count();
        let marker = [('`', run('`')), ('~', run('~'))]
            .into_iter()
            .find(|(_, n)| *n >= 3);
        match (fence, marker) {
            (None, Some((c, n))) if indent < 4 => fence = Some((c, n)),
            (Some((c, n)), Some((c2, n2)))
                if c == c2 && n2 >= n && trimmed[n2..].trim().is_empty() =>
            {
                fence = None
            }
            (None, _) => out.push((i + 1, line.to_string())),
            _ => {}
        }
    }
    out
}

/// Removes inline code spans so a link written as an example is not checked.
fn strip_code_spans(line: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '`' {
            let n = chars[i..].iter().take_while(|c| **c == '`').count();
            let close = (i + n..chars.len()).find(|&j| {
                chars[j] == '`'
                    && chars[j..].iter().take_while(|c| **c == '`').count() == n
                    && (j == 0 || chars[j - 1] != '`')
            });
            if let Some(j) = close {
                i = j + n;
                continue;
            }
            out.extend(std::iter::repeat_n('`', n));
            i += n;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Link destinations written as `](target)` or `[label]: target`.
fn link_targets(line: &str) -> Vec<String> {
    let line = strip_code_spans(line);
    let mut found = Vec::new();
    let mut rest = line.as_str();
    while let Some(at) = rest.find("](") {
        let after = &rest[at + 2..];
        let (target, used) = destination(after);
        if let Some(t) = target {
            found.push(t);
        }
        rest = &after[used.min(after.len())..];
    }
    let t = line.trim_start();
    if t.starts_with('[')
        && !t.starts_with("[^")
        && let Some(pos) = t.find("]:")
    {
        let (target, _) = destination(t[pos + 2..].trim_start());
        found.extend(target);
    }
    for attr in ["href=\"", "src=\""] {
        let mut r = line.as_str();
        while let Some(p) = r.find(attr) {
            let a = &r[p + attr.len()..];
            if let Some(end) = a.find('"') {
                found.push(a[..end].to_string());
                r = &a[end..];
            } else {
                break;
            }
        }
    }
    found
}

/// Reads one destination; returns it and how many bytes were used.
fn destination(s: &str) -> (Option<String>, usize) {
    let s_trim = s.trim_start();
    let skipped = s.len() - s_trim.len();
    if let Some(inner) = s_trim.strip_prefix('<') {
        return match inner.find('>') {
            Some(end) => (Some(inner[..end].to_string()), skipped + end + 2),
            None => (None, s.len()),
        };
    }
    let mut depth = 0usize;
    let mut end = s_trim.len();
    for (i, c) in s_trim.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => {
                end = i;
                break;
            }
            ')' => depth -= 1,
            c if c.is_whitespace() => {
                end = i;
                break;
            }
            _ => {}
        }
    }
    let target = &s_trim[..end];
    (
        if target.is_empty() {
            None
        } else {
            Some(target.to_string())
        },
        skipped + end,
    )
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// GitHub's heading anchor: lower case, markup dropped, spaces to hyphens.
fn slug(heading: &str) -> String {
    let mut plain = String::new();
    let mut chars = heading.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '`' | '*' | '~' => {}
            '[' => {}
            ']' => {
                if chars.peek() == Some(&'(') {
                    for d in chars.by_ref() {
                        if d == ')' {
                            break;
                        }
                    }
                }
            }
            _ => plain.push(c),
        }
    }
    plain
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// Every anchor a link may name in `text`, with GitHub's `-1`, `-2` suffixes.
fn anchors(text: &str) -> HashSet<String> {
    let mut set = HashSet::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (_, line) in prose_lines(text) {
        let t = line.trim_start();
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            let base = slug(t[hashes..].trim().trim_end_matches('#'));
            let n = seen.entry(base.clone()).or_insert(0);
            set.insert(if *n == 0 {
                base.clone()
            } else {
                format!("{base}-{n}")
            });
            *n += 1;
        }
        for attr in ["id=\"", "name=\""] {
            let mut r = line.as_str();
            while let Some(p) = r.find(attr) {
                let a = &r[p + attr.len()..];
                match a.find('"') {
                    Some(end) => {
                        set.insert(a[..end].to_string());
                        r = &a[end..];
                    }
                    None => break,
                }
            }
        }
    }
    set
}

fn is_external(target: &str) -> bool {
    let scheme = target.split(['/', '#', '?']).next().unwrap_or("");
    target.starts_with("//") || (scheme.contains(':') && !scheme.contains('\\'))
}

/// Problems in the Markdown files `files` (paths relative to `root`).
fn broken_links(root: &Path, files: &[PathBuf]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut cache: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    for file in files {
        let text = fs::read_to_string(root.join(file)).unwrap_or_default();
        let dir = file.parent().unwrap_or(Path::new(""));
        for (n, line) in prose_lines(&text) {
            for raw in link_targets(&line) {
                if is_external(&raw) || raw.starts_with('?') {
                    continue;
                }
                let (path_part, fragment) = match raw.split_once('#') {
                    Some((p, f)) => (p, Some(percent_decode(f))),
                    None => (raw.as_str(), None),
                };
                let path_part = percent_decode(path_part.split('?').next().unwrap_or(""));
                let target = if path_part.is_empty() {
                    file.clone()
                } else if let Some(abs) = path_part.strip_prefix('/') {
                    PathBuf::from(abs)
                } else {
                    dir.join(&path_part)
                };
                let full = root.join(&target);
                let shown = format!("{}:{n}", file.display());
                if !full.exists() {
                    problems.push(format!(
                        "{shown} links to {raw}, but {} does not exist",
                        target.display()
                    ));
                    continue;
                }
                let Some(fragment) = fragment.filter(|f| !f.is_empty()) else {
                    continue;
                };
                let is_md = full.is_file()
                    && target
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("md"));
                if !is_md {
                    continue;
                }
                let set = cache
                    .entry(target.clone())
                    .or_insert_with(|| anchors(&fs::read_to_string(&full).unwrap_or_default()));
                if !set.contains(&fragment.to_lowercase()) && !set.contains(&fragment) {
                    problems.push(format!(
                        "{shown} links to {raw}, but {} has no heading or anchor \"{fragment}\"",
                        target.display()
                    ));
                }
            }
        }
    }
    problems
}

fn tracked_markdown(root: &Path) -> Vec<PathBuf> {
    let out = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "-z", "--", "*.md"])
        .output()
        .expect("git is needed to list tracked Markdown");
    assert!(out.status.success(), "git ls-files failed");
    String::from_utf8(out.stdout)
        .unwrap()
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect()
}

#[test]
fn tracked_markdown_links_resolve() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = tracked_markdown(root);
    assert!(
        files.len() >= 4,
        "found only {} Markdown files",
        files.len()
    );
    let problems = broken_links(root, &files);
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

#[cfg(test)]
mod fixtures {
    use super::*;

    fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, Vec<PathBuf>) {
        let dir = tempfile::tempdir().unwrap();
        let mut md = Vec::new();
        for (name, body) in files {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, body).unwrap();
            if name.ends_with(".md") {
                md.push(PathBuf::from(name));
            }
        }
        (dir, md)
    }

    #[test]
    fn good_links_pass() {
        let (dir, md) = project(&[
            (
                "README.md",
                "# Title\n## Try it\n[a](docs/guide.md) [b](docs/guide.md#set-up) [c](#try-it)\n\
                 [d](docs/my%20notes.md) [e](<docs/my notes.md>) [f](https://example.com/x) [g](mailto:a@b.c)\n\
                 [h](docs/guide.md#set-up-1) [i](docs/)\n",
            ),
            (
                "docs/guide.md",
                "# Guide\n## Set up\n## Set up\n[back](../README.md#title)\n",
            ),
            ("docs/my notes.md", "notes\n"),
        ]);
        let problems = broken_links(dir.path(), &md);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn missing_files_and_anchors_are_named_with_file_and_line() {
        let (dir, md) = project(&[
            (
                "README.md",
                "# Title\n[a](docs/missing.md)\n[b](docs/guide.md#nope)\n[c](#gone)\n[d](docs/no%20such.md)\n",
            ),
            ("docs/guide.md", "# Guide\n"),
        ]);
        let problems = broken_links(dir.path(), &md);
        assert_eq!(problems.len(), 4, "{problems:?}");
        assert!(problems[0].starts_with("README.md:2 ") && problems[0].contains("docs"));
        assert!(problems[1].starts_with("README.md:3 ") && problems[1].contains("\"nope\""));
        assert!(problems[2].starts_with("README.md:4 ") && problems[2].contains("\"gone\""));
        assert!(problems[3].starts_with("README.md:5 ") && problems[3].contains("no such.md"));
    }

    #[test]
    fn fenced_code_and_code_spans_are_ignored() {
        let (dir, md) = project(&[(
            "README.md",
            "# T\n```md\n[x](missing.md)\n```\n~~~\n[y](missing2.md)\n~~~\n`[z](missing3.md)`\n\
             ````\n```\n[w](missing4.md)\n````\n[ok](README.md)\n",
        )]);
        let problems = broken_links(dir.path(), &md);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn a_link_after_a_closed_fence_is_checked() {
        let (dir, md) = project(&[("README.md", "```\ncode\n```\n[x](missing.md)\n")]);
        let problems = broken_links(dir.path(), &md);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("README.md:4 "));
    }

    #[test]
    fn heading_slugs_follow_github() {
        assert_eq!(slug("Try it"), "try-it");
        assert_eq!(slug("What's `new`? [Docs](x.md)"), "whats-new-docs");
        assert_eq!(slug("A_b - C"), "a_b---c");
    }

    #[test]
    fn html_anchors_and_reference_definitions_count() {
        let (dir, md) = project(&[
            (
                "a.md",
                "<a id=\"custom\"></a>\n[ref]: b.md#top\n[bad]: gone.md\n",
            ),
            ("b.md", "<a name=\"top\"></a>\n[x](a.md#custom)\n"),
        ]);
        let problems = broken_links(dir.path(), &md);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].starts_with("a.md:3 "));
    }
}
