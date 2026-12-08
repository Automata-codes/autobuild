//! Local session persistence: append-only JSONL under
//! `.autobuild/sessions/session.jsonl`. Local-first means the file lives
//! in the workspace, `/clear` deletes it, and nothing is uploaded.

use crate::mcp::json_escape;
use std::io::Write;
use std::path::PathBuf;

pub struct SessionStore {
    pub path: PathBuf,
}

impl SessionStore {
    pub fn new(workspace: &std::path::Path) -> Self {
        Self {
            path: workspace
                .join(".autobuild")
                .join("sessions")
                .join("session.jsonl"),
        }
    }

    pub fn append(&self, role: &str, content: &str) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        writeln!(
            f,
            "{{\"role\":\"{}\",\"content\":\"{}\"}}",
            json_escape(role),
            json_escape(content)
        )
    }

    pub fn count(&self) -> usize {
        std::fs::read_to_string(&self.path)
            .map(|t| t.lines().filter(|l| !l.trim().is_empty()).count())
            .unwrap_or(0)
    }

    pub fn load(&self) -> Vec<(String, String)> {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return Vec::new();
        };
        text.lines()
            .filter_map(|line| {
                let role = extract_string(line, "role")?;
                let content = extract_string(line, "content")?;
                Some((role, content))
            })
            .collect()
    }

    pub fn clear(&self) -> std::io::Result<()> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}

/// Extract a JSON string value after `"key":` in our own written
/// format, tolerating whitespace after the colon (JSON written by
/// other tools uses `{"role": "user"}` and must not be dropped).
fn extract_string(line: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let kpos = line.find(&needle)? + needle.len();
    let rest = &line[kpos..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    let start = line.len() - after.len() + 1;
    let mut out = String::new();
    let mut chars = line[start..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
                    out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_round_trips_escapes() {
        let line = "{\"role\":\"user\",\"content\":\"a\\n\\\"b\\\"\"}";
        assert_eq!(extract_string(line, "content").unwrap(), "a\n\"b\"");
    }

    #[test]
    fn load_tolerates_whitespace_after_colon() {
        // JSON written by other tools uses spaces ({"role": "user"});
        // resume must not silently drop those entries.
        let dir = std::env::temp_dir().join(format!("ab-sessions-{}", std::process::id()));
        let store = SessionStore::new(&dir);
        std::fs::create_dir_all(store.path.parent().unwrap()).unwrap();
        std::fs::write(
            &store.path,
            "{\"role\": \"user\", \"content\": \"question 0\"}\n\
             {\"role\": \"assistant\", \"content\": \"answer 0\"}\n",
        )
        .unwrap();
        let loaded = store.load();
        assert_eq!(
            loaded,
            vec![
                ("user".to_string(), "question 0".to_string()),
                ("assistant".to_string(), "answer 0".to_string())
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
        let _ = store.clear();
    }
}
