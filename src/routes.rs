//! Method and route coverage of the recorded HTTP cases.
//! Only the method and the path are read. Query strings, headers and bodies never are.
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Most routes listed before the rest are summarized.
const SHOWN: usize = 8;
/// Longest path shown, in characters.
const WIDTH: usize = 80;
/// Longest HTTP method shown, in characters.
const METHOD_WIDTH: usize = 24;

fn string_value(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if let Some(inner) = raw.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')) {
        return Some(inner.to_string());
    }
    raw.starts_with('"')
        .then(|| serde_json::from_str::<String>(raw).ok())
        .flatten()
}

/// Reads `method` and `path` from the `[request]` table of one recorded case.
fn request(spec: &str) -> Option<(String, String)> {
    let (mut method, mut path) = (None, None);
    let mut in_request = false;
    let mut open: Option<&str> = None;
    for line in spec.lines() {
        if let Some(quote) = open {
            // Inside a multi-line string such as a body: its lines are data, not keys.
            if line.contains(quote) {
                open = None;
            }
            continue;
        }
        let line = line.trim();
        if line.starts_with('[') {
            if in_request {
                break;
            }
            in_request = line == "[request]";
            continue;
        }
        if !in_request {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        for quote in ["\"\"\"", "'''"] {
            if value.starts_with(quote) && !value[3..].contains(quote) {
                open = Some(quote);
            }
        }
        match key.trim() {
            "method" if method.is_none() => method = string_value(value),
            "path" if path.is_none() => path = string_value(value),
            _ => {}
        }
    }
    let path = path?;
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let path: String = path.chars().filter(|c| !c.is_control()).collect();
    let path = if path.is_empty() {
        "/".to_string()
    } else {
        path
    };
    let path = if path.chars().count() > WIDTH {
        format!("{}…", path.chars().take(WIDTH).collect::<String>())
    } else {
        path
    };
    let method: String = method?
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .collect();
    if method.is_empty() {
        return None;
    }
    let method = if method.chars().count() > METHOD_WIDTH {
        format!("{}…", method.chars().take(METHOD_WIDTH).collect::<String>())
    } else {
        method
    };
    Some((method.to_ascii_uppercase(), path))
}

/// Lines for the run report, starting with a line break. Empty when no request was read.
pub(crate) fn notice(files: &[(PathBuf, Vec<u8>)]) -> String {
    let mut groups: BTreeMap<(String, String), u64> = BTreeMap::new();
    for (path, data) in files {
        if path.extension().is_some_and(|e| e == "toml")
            && let Some(key) = request(&String::from_utf8_lossy(data))
        {
            *groups.entry(key).or_default() += 1;
        }
    }
    let total: u64 = groups.values().sum();
    if total == 0 {
        return String::new();
    }
    let mut rows: Vec<_> = groups.into_iter().collect();
    rows.sort_by_key(|((method, path), n)| (std::cmp::Reverse(*n), method.clone(), path.clone()));
    let plural = |n: usize, one: &str, many: &str| {
        if n == 1 {
            one.to_string()
        } else {
            many.to_string()
        }
    };
    let mut out = format!(
        "\nRoutes recorded: {} {}, {total} {}.",
        rows.len(),
        plural(rows.len(), "route", "routes"),
        plural(total as usize, "request", "requests")
    );
    if rows.len() == 1 {
        out.push_str("\nEvery recorded request used the same method and path.");
    }
    for ((method, path), n) in rows.iter().take(SHOWN) {
        out.push_str(&format!(
            "\n{method} {path}: {n} {}",
            plural(*n as usize, "request", "requests")
        ));
    }
    if rows.len() > SHOWN {
        out.push_str(&format!("\nand {} more routes", rows.len() - SHOWN));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(name: &str, spec: &str) -> (PathBuf, Vec<u8>) {
        (
            PathBuf::from(format!("http/{name}.toml")),
            spec.as_bytes().to_vec(),
        )
    }
    fn get(path: &str) -> String {
        format!("[request]\nmethod = \"GET\"\npath = \"{path}\"\n\n[response]\nstatus = 200\n")
    }

    #[test]
    fn repeated_gets_and_a_post_are_grouped_by_method_and_path() {
        let post = "[request]\nmethod = \"POST\"\npath = \"/items\"\nbody = \"x=1\"\n\n[request.headers]\nAuthorization = \"Bearer TOPSECRET\"\n\n[response]\nstatus = 201\n";
        let files = vec![
            case("a", &get("/hello?token=SECRET1")),
            case("b", &get("/hello?token=SECRET2")),
            case("c", &get("/hello")),
            case("d", post),
            case("d", &get("/items")),
        ];
        assert_eq!(
            notice(&files),
            "\nRoutes recorded: 3 routes, 5 requests.\nGET /hello: 3 requests\nGET /items: 1 request\nPOST /items: 1 request"
        );
    }

    #[test]
    fn query_values_headers_and_bodies_are_never_shown() {
        let spec = "[request]\nmethod = \"POST\"\npath = \"/login?user=ann&pass=hunter2#frag\"\nbody = \"\"\"\npath = \"/hidden\"\nsecret\n\"\"\"\n\n[request.headers]\nCookie = \"sid=abc\"\n\n[response]\nstatus = 200\n";
        let got = notice(&[case("a", spec)]);
        for secret in [
            "hunter2", "ann", "frag", "hidden", "sid", "secret", "Cookie",
        ] {
            assert!(!got.contains(secret), "{secret} leaked: {got}");
        }
        assert!(got.contains("POST /login: 1 request"));
    }

    #[test]
    fn one_route_is_called_out() {
        let got = notice(&[case("a", &get("/")), case("b", &get("/?a=1"))]);
        assert!(got.contains("1 route, 2 requests."), "{got}");
        assert!(got.contains("same method and path"));
    }

    #[test]
    fn odd_input_is_skipped_or_cleaned() {
        assert_eq!(notice(&[]), "");
        let files = vec![
            case("junk", "not toml at all"),
            case("nopath", "[request]\nmethod = \"GET\"\n"),
            (
                PathBuf::from("http/a.body"),
                b"[request]\nmethod = \"GET\"\npath = \"/x\"".to_vec(),
            ),
            case("lower", "[request]\nmethod = 'get'\npath = '/p\\u{1b}'\n"),
        ];
        assert_eq!(
            notice(&files),
            "\nRoutes recorded: 1 route, 1 request.\nEvery recorded request used the same method and path.\nGET /p\\u{1b}: 1 request"
        );
        let long = format!("/{}", "a".repeat(200));
        let got = notice(&[case("l", &get(&long))]);
        assert!(got.contains('…') && got.len() < 200);
    }

    #[test]
    fn method_control_chars_and_oversized_values_are_sanitized() {
        let files = vec![
            case(
                "forged",
                "[request]\nmethod = \"GET\\nPOST /admin: 99 requests\"\npath = \"/ok\"\n",
            ),
            case(
                "ansi",
                "[request]\nmethod = \"post\\u001b[31m\"\npath = \"/items\"\n",
            ),
            case(
                "blank",
                "[request]\nmethod = \"\\n\\t \"\npath = \"/empty\"\n",
            ),
            case(
                "long",
                &format!(
                    "[request]\nmethod = \"{}\"\npath = \"/x\"\n",
                    "A".repeat(100)
                ),
            ),
        ];
        let got = notice(&files);
        assert!(!got.contains('\x1b'), "ANSI escape leaked: {got:?}");
        assert!(
            !got.lines().any(|l| l.starts_with("POST /admin")),
            "newline forged a route line: {got:?}"
        );
        assert!(
            !got.contains("/empty"),
            "blank method should be skipped: {got:?}"
        );
        assert!(got.contains("POST[31M /items: 1 request"), "{got:?}");
        assert!(
            got.contains(&format!("{}… /x: 1 request", "A".repeat(METHOD_WIDTH))),
            "{got:?}"
        );
    }

    #[test]
    fn long_lists_are_capped() {
        let files: Vec<_> = (0..12)
            .map(|i| case(&i.to_string(), &get(&format!("/r{i:02}"))))
            .collect();
        let got = notice(&files);
        assert!(got.contains("12 routes, 12 requests."));
        assert_eq!(got.lines().filter(|l| l.starts_with("GET ")).count(), SHOWN);
        assert!(got.ends_with("and 4 more routes"));
    }
}
