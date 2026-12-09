//! Local session persistence: append-only JSONL under
//! `.autobuild/sessions/session.jsonl`. Local-first means the file lives
//! in the workspace, `/clear` deletes it, and nothing is uploaded.

use crate::mcp::json_escape;
use std::collections::VecDeque;
use std::io::{BufRead, Write};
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
        // Stream lines instead of reading the whole transcript into
        // one String just to count entries on every startup.
        let Ok(file) = std::fs::File::open(&self.path) else {
            return 0;
        };
        std::io::BufReader::new(file)
            .lines()
            .filter_map(|l| l.ok())
            // Count parseable entries only (same validity as
            // load_recent): a torn final append from an
            // interrupted write is not an entry on disk.
            .filter(|l| {
                extract_string(l, "role").is_some() && extract_string(l, "content").is_some()
            })
            .count()
    }

    pub fn load(&self) -> Vec<(String, String)> {
        self.load_recent(usize::MAX)
    }

    /// Last `max_entries` parsed entries, streamed line by line
    /// with bounded memory (resume only ever sends the last 6
    /// turns; materializing a months-long transcript to keep 12
    /// entries was pure startup waste).
    pub fn load_recent(&self, max_entries: usize) -> Vec<(String, String)> {
        if max_entries == 0 {
            return Vec::new();
        }
        let Ok(file) = std::fs::File::open(&self.path) else {
            return Vec::new();
        };
        let mut out: VecDeque<(String, String)> = VecDeque::new();
        for line in std::io::BufReader::new(file).lines() {
            let Ok(line) = line else { continue };
            let (Some(role), Some(content)) =
                (extract_string(&line, "role"), extract_string(&line, "content"))
            else {
                continue;
            };
            out.push_back((role, content));
            while out.len() > max_entries {
                out.pop_front();
            }
        }
        out.into_iter().collect()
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
    fn count_skips_torn_or_malformed_lines() {
        // A crash/interruption mid-append leaves a torn final
        // line. count() (shown at startup as entries on disk)
        // must count parseable entries only — the same validity
        // load_recent applies — not every non-empty line.
        use std::io::Write as _;
        let dir = std::env::temp_dir().join(format!("ab-counttorn-{}", std::process::id()));
        let store = SessionStore::new(&dir);
        store.append("user", "q1").unwrap();
        store.append("assistant", "a1").unwrap();
        {
            let mut f = std::fs::OpenOptions::new().append(true).open(&store.path).unwrap();
            f.write_all(b"{\"role\":\"user\",\"content\":\"unterminated").unwrap();
        }
        assert_eq!(store.count(), 2, "torn line counted as an entry");
        assert_eq!(store.load_recent(12).len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_recent_keeps_only_tail() {
        // Resume only ever sends the last 6 turns: loading must not
        // materialize the whole transcript (or count it by reading
        // it all into one String) on every session start.
        let dir = std::env::temp_dir().join(format!("ab-loadrecent-{}", std::process::id()));
        let store = SessionStore::new(&dir);
        for i in 0..100 {
            store.append("user", &format!("q{i}")).unwrap();
            store.append("assistant", &format!("a{i}")).unwrap();
        }
        assert_eq!(store.count(), 200);
        let recent = store.load_recent(12);
        assert_eq!(recent.len(), 12);
        assert_eq!(recent[0], ("user".to_string(), "q94".to_string()));
        assert_eq!(recent[11], ("assistant".to_string(), "a99".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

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
