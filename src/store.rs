use serde_json::Value;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const RESULT: &str = "rust-anything/worth-it@1";

#[derive(Debug, PartialEq)]
pub enum Saved {
    Missing,
    Good(Value),
    Damaged(String),
}

pub fn read(path: &Path, schema: &str) -> Saved {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Saved::Missing,
        Err(e) => return Saved::Damaged(e.to_string()),
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(data) if data["schema"] == schema => Saved::Good(data),
        Ok(_) => Saved::Damaged("it is not in a format this version knows".into()),
        Err(e) => Saved::Damaged(e.to_string()),
    }
}

pub fn write(path: &Path, schema: &str, data: &Value) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    if let Saved::Damaged(_) = read(path, schema) {
        set_aside(path)?;
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&mut tmp, data)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

fn set_aside(path: &Path) -> io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let free = (1..1000)
        .map(|n| path.with_file_name(format!("{name}.damaged-{n}")))
        .find(|p| p.symlink_metadata().is_err())
        .ok_or(io::ErrorKind::AlreadyExists)?;
    fs::rename(path, free)
}

fn result_path(dir: &Path, root: &Path) -> PathBuf {
    let hash = root
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
        });
    let name: String = root
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(40)
        .collect();
    dir.join(format!("{name}-{hash:016x}.json"))
}

pub fn save_result(dir: &Path, root: &Path, result: &Value) -> Result<(), String> {
    write(&result_path(dir, root), RESULT, result)
        .map_err(|e| format!("Could not save this result in {}. {e}", dir.display()))
}

#[derive(Debug, Default, Clone)]
pub struct Results {
    pub files: Vec<(PathBuf, PathBuf)>,
    pub damaged: Vec<String>,
}

pub fn results(dir: &Path) -> Results {
    let mut out = Results::default();
    let mut paths: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    paths.sort();
    for path in paths {
        let why = match read(&path, RESULT) {
            Saved::Missing => continue,
            Saved::Damaged(why) => why,
            Saved::Good(data) => match data["root"].as_str() {
                Some(root) => {
                    out.files.push((PathBuf::from(root), path));
                    continue;
                }
                None => "it does not name its project".into(),
            },
        };
        out.damaged.push(format!(
            "A saved result is damaged and was not used: {why}. Rustify kept the file: {}",
            path.display()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn results_survive_and_a_damaged_file_is_kept_and_named() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("results");
        let shop = Path::new("/work/shop");
        let good = json!({"schema": RESULT, "root": "/work/shop"});
        save_result(&dir, shop, &good).unwrap();
        save_result(&dir, Path::new("/other/shop"), &good).unwrap();
        assert_eq!(results(&dir).files.len(), 2);
        assert!(results(&dir).damaged.is_empty());

        let path = result_path(&dir, shop);
        for broken in ["{\"schema\":\"rust-any", "{}", "[1]"] {
            fs::write(&path, broken).unwrap();
            let seen = results(&dir);
            assert_eq!(seen.files.len(), 1, "{broken}");
            assert_eq!(seen.damaged.len(), 1, "{broken}");
            assert!(seen.damaged[0].contains(&path.display().to_string()));
            assert_eq!(fs::read_to_string(&path).unwrap(), broken);
        }
        save_result(&dir, shop, &good).unwrap();
        assert_eq!(results(&dir).files.len(), 2);
        let kept = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .find(|e| e.file_name().to_string_lossy().ends_with(".damaged-1"))
            .unwrap();
        assert_eq!(fs::read_to_string(kept.path()).unwrap(), "[1]");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
    }

    #[test]
    fn a_write_that_cannot_finish_leaves_the_old_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("queue.json");
        write(&path, "a@1", &json!({"schema": "a@1", "n": 1})).unwrap();
        let blocked = tmp.path().join("queue.json/inside.json");
        assert!(write(&blocked, "a@1", &json!({})).is_err());
        assert_eq!(
            read(&path, "a@1"),
            Saved::Good(json!({"schema": "a@1", "n": 1}))
        );
        assert_eq!(read(&tmp.path().join("none"), "a@1"), Saved::Missing);
    }
}
