//! Local session persistence: append-only JSONL under
//! `.autobuild/sessions/session.jsonl`. Local-first means the file lives
//! in the workspace, `/clear` deletes it, and nothing is uploaded.

use crate::mcp::json_escape;
use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

/// Named-session support: the legacy implicit transcript stays
/// `sessions/session.jsonl`; `--session <name>` selects
/// `sessions/<name>.jsonl`. Names are validated to a safe
/// filename alphabet so they can never escape the sessions
/// directory or collide with dotfiles.
pub const MAX_SESSION_NAME_CHARS: usize = 64;

pub fn validate_session_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("session name must not be empty".into());
    }
    if name.chars().count() > MAX_SESSION_NAME_CHARS {
        return Err(format!(
            "session name must be at most {MAX_SESSION_NAME_CHARS} characters"
        ));
    }
    let first_ok = name
        .chars()
        .next()
        .map(|c| c.is_ascii_alphanumeric())
        .unwrap_or(false);
    let rest_ok = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !first_ok || !rest_ok {
        return Err(format!(
            "invalid session name '{name}': must start with an ASCII letter or digit and contain only letters, digits, '.', '_' or '-'"
        ));
    }
    Ok(())
}

pub struct SessionStore {
    pub path: PathBuf,
    pub name: String,
}

fn is_symlink_path(path: &std::path::Path) -> bool {
    path.symlink_metadata()
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// Shared symlink guard for every session operation: the
/// `.autobuild` base dir, the `sessions/` parent, and the
/// session file itself must not be symlinks (a planted link
/// would redirect reads/writes/deletes outside the
/// workspace). Missing components are not symlinks.
fn session_symlink_blocked(path: &std::path::Path) -> bool {
    if let Some(parent) = path.parent() {
        if let Some(base) = parent.parent() {
            if is_symlink_path(base) {
                return true;
            }
        }
        if is_symlink_path(parent) {
            return true;
        }
    }
    is_symlink_path(path)
}

/// True when an existing directory component of the session
/// path (.autobuild or sessions/) is not a directory (FIFO,
/// regular file, device): the store is unusable and must
/// read as blocked, not as an empty store - a FIFO parked
/// at sessions/ otherwise makes every read path miss with
/// ENOTDIR and doctor reports a misleading zero entries.
/// Missing components are not blocked (append creates them).
fn session_component_non_regular(path: &std::path::Path) -> bool {
    let parent = path.parent();
    let base = parent.and_then(|p| p.parent());
    let component_bad = |c: &std::path::Path| {
        c.symlink_metadata()
            .map(|m| !m.file_type().is_dir())
            .unwrap_or(false)
    };
    base.map(component_bad).unwrap_or(false)
        || parent.map(component_bad).unwrap_or(false)
}

/// True when a directory component of the session path
/// (.autobuild or sessions/) exists as a directory but
/// cannot be opened (e.g. mode 000): stat of
/// the child then fails EACCES, exists() reads false, and
/// the open-error clause above never fires - the store
/// would masquerade as empty. A missing component (append
/// creates it) or a child that still opens (ACLs) is not
/// blocked.
fn session_parent_unreadable(path: &std::path::Path) -> bool {
    let parent = path.parent();
    let base = parent.and_then(|p| p.parent());
    let component_bad = |c: &std::path::Path| {
        c.symlink_metadata()
            .map(|m| m.file_type().is_dir())
            .unwrap_or(false)
            && std::fs::File::open(c).is_err()
    };
    (base.map(component_bad).unwrap_or(false)
        || parent.map(component_bad).unwrap_or(false))
        && std::fs::File::open(path).is_err()
}

fn symlink_refused() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        "refusing to follow symlinked session path",
    )
}

/// True when the path exists but is not a regular file (FIFO,
/// device, socket, directory). Opening a FIFO blocks until
/// the other end opens (fifo(7)) and reads carry no timeout,
/// so a planted pipe at the session path must be refused by
/// metadata before any open - startup counting included.
/// Missing paths are not non-regular (append creates them).
fn is_non_regular_path(path: &std::path::Path) -> bool {
    path.symlink_metadata()
        .map(|m| !m.file_type().is_file())
        .unwrap_or(false)
}

fn non_regular_refused() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        "refusing non-regular session path",
    )
}

impl SessionStore {
    pub fn new(workspace: &std::path::Path) -> Self {
        Self {
            path: workspace
                .join(".autobuild")
                .join("sessions")
                .join("session.jsonl"),
            name: "session".to_string(),
        }
    }

    /// Open a named session transcript (`--session <name>`).
    /// The name "session" maps to the legacy default file so
    /// explicit and implicit default sessions share one store.
    pub fn named(workspace: &Path, name: &str) -> Result<Self, String> {
        validate_session_name(name)?;
        let file = if name == "session" {
            "session.jsonl".to_string()
        } else {
            format!("{name}.jsonl")
        };
        Ok(Self {
            path: workspace
                .join(".autobuild")
                .join("sessions")
                .join(file),
            name: name.to_string(),
        })
    }

    /// List saved session transcripts (regular, non-symlinked
    /// `*.jsonl` files with valid names), sorted by name with
    /// their entry counts. `Err("blocked")` reports a symlinked,
    /// non-directory, or unreadable store without pretending it
    /// is empty.
    pub fn list(workspace: &Path) -> Result<Vec<(String, usize)>, &'static str> {
        let base = workspace.join(".autobuild");
        let dir = base.join("sessions");
        if is_symlink_path(&base) || is_symlink_path(&dir) {
            return Err("blocked");
        }
        for component in [&base, &dir] {
            if let Ok(meta) = component.symlink_metadata() {
                if !meta.file_type().is_dir() {
                    return Err("blocked");
                }
            }
        }
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err("blocked"),
        };
        let mut out: Vec<(String, usize)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = path.symlink_metadata() else {
                continue;
            };
            if !meta.file_type().is_file() {
                continue;
            }
            let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(stem) = fname.strip_suffix(".jsonl") else {
                continue;
            };
            if validate_session_name(stem).is_err() {
                continue;
            }
            let Ok(store) = SessionStore::named(workspace, stem) else {
                continue;
            };
            out.push((stem.to_string(), store.count()));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    pub fn append(&self, role: &str, content: &str) -> std::io::Result<()> {
        // Never follow symlinks into the session location: a
        // planted .autobuild/, sessions/, or session-file
        // symlink would redirect writes outside the workspace
        // (or append onto an arbitrary file). Callers ignore
        // append errors, so refusal degrades to "not persisted".
        // (Residual TOCTOU between check and open is accepted
        // for a local single-user store; the check still stops
        // every pre-planted link.)
        if session_symlink_blocked(&self.path) {
            return Err(symlink_refused());
        }
        if session_component_non_regular(&self.path) {
            return Err(non_regular_refused());
        }
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                // Transcripts hold prompts/code: owner-only dirs.
                let _ = std::fs::set_permissions(
                    parent,
                    std::fs::Permissions::from_mode(0o700),
                );
                if let Some(ab) = parent.parent() {
                    let _ = std::fs::set_permissions(
                        ab,
                        std::fs::Permissions::from_mode(0o700),
                    );
                }
            }
        }
        if is_non_regular_path(&self.path) {
            return Err(non_regular_refused());
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
        }
        // Torn-tail repair: a crash mid-append can leave the
        // last line unterminated. Writing the next entry onto
        // that fragment would merge both into one corrupt line
        // (which extract_string may even half-parse), losing
        // the new entry too. If the file's last byte is not a
        // newline, terminate the fragment first. One-byte
        // bounded probe; check failure keeps legacy behavior.
        let needs_newline = std::fs::File::open(&self.path)
            .and_then(|mut rf| {
                use std::io::{Read as _, Seek as _, SeekFrom};
                let len = rf.metadata()?.len();
                if len == 0 {
                    return Ok(false);
                }
                rf.seek(SeekFrom::End(-1))?;
                let mut b = [0u8; 1];
                rf.read_exact(&mut b)?;
                Ok(b[0] != b'\n')
            })
            .unwrap_or(false);
        if needs_newline {
            writeln!(f)?;
        }
        writeln!(
            f,
            "{{\"role\":\"{}\",\"content\":\"{}\"}}",
            json_escape(role),
            json_escape(content)
        )?;
        // Durability: session appends are per-turn and cheap;
        // sync so an acknowledged turn survives a crash/power
        // loss instead of evaporating with OS page cache.
        f.sync_all()
    }

    pub fn count(&self) -> usize {
        self.count_inner(u64::MAX).0
    }

    /// True when every store operation will refuse: a symlinked
    /// path component, a non-regular session file, a non-
    /// directory path component, an unreadable parent
    /// directory, or an existing file that cannot be opened
    /// (permission denied - the open is only attempted after the
    /// non-regular/symlink checks pass, so a FIFO can never block
    /// here). Display surfaces must say "blocked", not report a
    /// misleading zero-entry count indistinguishable from an
    /// empty store.
    pub fn blocked(&self) -> bool {
        session_symlink_blocked(&self.path)
            || is_non_regular_path(&self.path)
            || session_component_non_regular(&self.path)
            || (self.path.exists() && std::fs::File::open(&self.path).is_err())
            || session_parent_unreadable(&self.path)
    }

    /// Count parseable entries scanning at most `max_bytes` of
    /// the transcript. Returns (count, truncated): when the cap
    /// stops the scan early the count is a lower bound and
    /// truncated is true. A final over-cap line that ends the
    /// file is still counted (not truncated). Startup display
    /// uses this so a huge transcript cannot tax every launch.
    pub fn count_capped(&self, max_bytes: u64) -> (usize, bool) {
        self.count_inner(max_bytes)
    }

    fn count_inner(&self, max_bytes: u64) -> (usize, bool) {
        if session_symlink_blocked(&self.path)
            || is_non_regular_path(&self.path)
            || session_component_non_regular(&self.path)
        {
            return (0, false);
        }
        // Stream lines instead of reading the whole transcript into
        // one String just to count entries on every startup.
        let Ok(file) = std::fs::File::open(&self.path) else {
            return (0, false);
        };
        let mut count = 0usize;
        let mut consumed: u64 = 0;
        let mut it = std::io::BufReader::new(file).split(b'\n').peekable();
        while let Some(raw) = it.next() {
            let Ok(raw) = raw else { continue };
            consumed += raw.len() as u64 + 1;
            let over_cap = consumed > max_bytes;
            if over_cap && it.peek().is_some() {
                return (count, true);
            }
            let line = String::from_utf8_lossy(&raw).into_owned();
            // Count parseable entries only (same validity as
            // load_recent): a torn final append from an
            // interrupted write is not an entry on disk.
            if extract_string(&line, "role").is_some()
                && extract_string(&line, "content").is_some()
            {
                count += 1;
            }
            if over_cap {
                return (count, false);
            }
        }
        (count, false)
    }

    pub fn load(&self) -> Vec<(String, String)> {
        self.load_recent(usize::MAX)
    }

    /// Last `max_entries` parsed entries, streamed line by line
    /// with bounded memory (resume only ever sends the last 6
    /// turns; materializing a months-long transcript to keep 12
    /// entries was pure startup waste).
    /// Bounded transcript export (`autobuild traces` CLI and
    /// `/traces` REPL): serialized JSONL entries in store
    /// order. Refuses by name instead of partially exporting:
    /// "blocked" for symlinked/non-regular/unreadable paths, "cap" when
    /// the 64MiB counting scan caps (store too large to
    /// certify complete). Missing store exports empty.
    pub fn export_lines(&self) -> Result<Vec<String>, &'static str> {
        if self.blocked() {
            return Err("blocked");
        }
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let (_n, capped) = self.count_capped(64 * 1024 * 1024);
        if capped {
            return Err("cap");
        }
        Ok(self
            .load_recent(usize::MAX)
            .iter()
            .map(|(role, content)| {
                format!(
                    "{{\"role\":\"{}\",\"content\":\"{}\"}}",
                    crate::mcp::json_escape(role),
                    crate::mcp::json_escape(content)
                )
            })
            .collect())
    }

    pub fn load_recent(&self, max_entries: usize) -> Vec<(String, String)> {
        use std::io::{Seek, SeekFrom};
        if max_entries == 0
            || session_symlink_blocked(&self.path)
            || is_non_regular_path(&self.path)
            || session_component_non_regular(&self.path)
        {
            return Vec::new();
        }
        let Ok(mut file) = std::fs::File::open(&self.path) else {
            return Vec::new();
        };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        // Bounded tail window with adaptive expansion: resume
        // needs only the last entries, but the transcript grows
        // append-only forever, so scanning it whole on every
        // startup is O(file) waste. Start with a 256KiB tail;
        // while fewer than max_entries parseable entries were
        // found there (huge entries, or start landed mid-line),
        // quadruple the window. Correctness: stopping early
        // only when >= max entries parsed means the deque holds
        // exactly the last max_entries; the window==len pass is
        // the old full scan.
        let mut window = len.min(256 * 1024);
        loop {
            let start = len - window;
            let mut out: VecDeque<(String, String)> = VecDeque::new();
            if file.seek(SeekFrom::Start(start)).is_err() && start > 0 {
                window = len;
                continue;
            }
            let mut reader = std::io::BufReader::new(&mut file);
            if start > 0 {
                // Discard the partial first line (or, if the seek
                // landed exactly on a boundary, one complete line;
                // the adaptive growth above absorbs either case).
                let mut discard = Vec::new();
                let _ = reader.read_until(b'\n', &mut discard);
            }
            // Byte-split + lossy decode (not .lines()): one invalid
            // UTF-8 byte (foreign transcripts) must not drop the
            // whole entry; it loads with replacement chars instead.
            for raw in reader.split(b'\n') {
                let Ok(raw) = raw else { continue };
                let line = String::from_utf8_lossy(&raw).into_owned();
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
            if out.len() >= max_entries || start == 0 {
                return out.into_iter().collect();
            }
            window = window.saturating_mul(4).min(len);
            if window == 0 {
                return out.into_iter().collect();
            }
        }
    }

    pub fn clear(&self) -> std::io::Result<()> {
        // Mirror append()'s symlink refusals: a planted
        // symlinked .autobuild/ or sessions/ must not let
        // /clear delete a session.jsonl outside the workspace.
        if session_symlink_blocked(&self.path) {
            return Err(symlink_refused());
        }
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
/// Opening-quote index of the string value for a TOP-LEVEL key,
/// via a depth/escape-aware scan: nested keys and key-like text
/// inside string values never match (same rule as agent arg
/// lookup and MCP extraction, cycles 91–93).
fn top_level_string_quote(line: &str, key: &str) -> Option<usize> {
    let mut depth: i32 = 0;
    let mut in_str = false;
    let mut esc = false;
    let mut str_start = 0usize;
    let mut i = 0usize;
    while i < line.len() {
        let c = line[i..].chars().next()?;
        let clen = c.len_utf8();
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
                if depth == 1 && &line[str_start + 1..i] == key {
                    let mut j = i + 1;
                    while j < line.len() {
                        let c = line[j..].chars().next()?;
                        if !c.is_whitespace() {
                            break;
                        }
                        j += c.len_utf8();
                    }
                    if line[j..].starts_with(':') {
                        let mut v = j + 1;
                        while v < line.len() {
                            let c = line[v..].chars().next()?;
                            if !c.is_whitespace() {
                                break;
                            }
                            v += c.len_utf8();
                        }
                        if line[v..].starts_with('"') {
                            return Some(v);
                        }
                        return None;
                    }
                }
            }
            i += clen;
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                str_start = i;
            }
            '{' | '[' => depth += 1,
            '}' | ']' => depth -= 1,
            _ => {}
        }
        i += clen;
    }
    None
}

fn extract_string(line: &str, key: &str) -> Option<String> {
    let quote_idx = top_level_string_quote(line, key)?;
    let start = quote_idx + 1;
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
                    // Surrogate pairs (cycle 603 fuzz
                    // finding): a high surrogate followed by
                    // a \uDC00-\uDFFF escape is one astral
                    // scalar; decoding halves separately
                    // yields replacement chars instead.
                    let mut pushed = false;
                    if (0xD800..0xDC00).contains(&code) {
                        let mut peek = chars.clone();
                        if peek.next() == Some('\\') && peek.next() == Some('u') {
                            let hex2: String = peek.by_ref().take(4).collect();
                            if let Some(lo) = u32::from_str_radix(&hex2, 16)
                                .ok()
                                .filter(|v| (0xDC00..0xE000).contains(v))
                            {
                                let c = 0x10000 + ((code - 0xD800) << 10) + (lo - 0xDC00);
                                out.push(char::from_u32(c).unwrap_or('\u{FFFD}'));
                                chars = peek;
                                pushed = true;
                            }
                        }
                    }
                    if !pushed {
                        out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                    }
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
    fn session_component_non_regular_pins() {
        // Direct pins (cycle 943): a non-directory
        // .autobuild/sessions component (regular file or
        // FIFO parked where the directory belongs) must read
        // as blocked everywhere - previously every read path
        // missed with ENOTDIR and doctor reported a
        // misleading zero entries. Missing components and
        // regular directories stay unblocked.
        let dir = std::env::temp_dir().join(format!("ab-compnr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = SessionStore::new(&dir);
        assert!(!session_component_non_regular(&store.path));
        assert!(!store.blocked());

        std::fs::create_dir_all(store.path.parent().unwrap()).unwrap();
        assert!(!session_component_non_regular(&store.path));
        assert!(!store.blocked());

        // sessions/ as a regular file.
        std::fs::remove_dir_all(store.path.parent().unwrap()).unwrap();
        std::fs::write(store.path.parent().unwrap(), "not a dir").unwrap();
        assert!(session_component_non_regular(&store.path));
        assert!(store.blocked());
        assert_eq!(store.count_capped(100), (0, false));
        assert_eq!(store.export_lines(), Err("blocked"));
        assert!(store
            .append("user", "x")
            .unwrap_err()
            .to_string()
            .contains("refusing non-regular"));
        std::fs::remove_file(store.path.parent().unwrap()).unwrap();

        // .autobuild/ as a regular file.
        std::fs::remove_dir_all(dir.join(".autobuild")).unwrap();
        std::fs::write(dir.join(".autobuild"), "not a dir").unwrap();
        assert!(session_component_non_regular(&store.path));
        assert!(store.blocked());
        std::fs::remove_file(dir.join(".autobuild")).unwrap();

        #[cfg(unix)]
        {
            std::fs::create_dir_all(store.path.parent().unwrap()).unwrap();
            std::fs::remove_dir(store.path.parent().unwrap()).unwrap();
            let st = std::process::Command::new("mkfifo")
                .arg(store.path.parent().unwrap())
                .status()
                .expect("spawn mkfifo");
            assert!(st.success(), "mkfifo failed");
            assert!(session_component_non_regular(&store.path));
            assert!(store.blocked());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(unix)]
    fn session_parent_unreadable_pins() {
        // Direct pins (cycle 949): an unreadable sessions/
        // directory (mode 000) makes child stat fail EACCES,
        // so exists() reads false and the open-error clause
        // never fires - the store masqueraded as empty.
        // Skips when permission bits do not deny (root).
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("ab-parunread-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = SessionStore::new(&dir);
        // Missing components: not blocked.
        assert!(!session_parent_unreadable(&store.path));
        assert!(!store.blocked());
        std::fs::create_dir_all(store.path.parent().unwrap()).unwrap();
        assert!(!session_parent_unreadable(&store.path));
        assert!(!store.blocked());

        let sessions = store.path.parent().unwrap().to_path_buf();
        std::fs::set_permissions(&sessions, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::File::open(&sessions).is_ok() {
            std::fs::set_permissions(&sessions, std::fs::Permissions::from_mode(0o755))
                .unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        assert!(session_parent_unreadable(&store.path));
        assert!(store.blocked());
        assert_eq!(store.export_lines(), Err("blocked"));
        std::fs::set_permissions(&sessions, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!store.blocked());

        // .autobuild/ itself unreadable: same masquerade.
        let base = dir.join(".autobuild");
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::File::open(&base).is_err() {
            assert!(session_parent_unreadable(&store.path));
            assert!(store.blocked());
        }
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!store.blocked());
        let _ = std::fs::remove_dir_all(&dir);
    }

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
    fn append_repairs_torn_final_line() {
        // A crash mid-append leaves a torn last line with no
        // trailing newline. The NEXT append must repair the
        // boundary instead of concatenating onto the fragment —
        // otherwise the new entry merges into the torn line and
        // becomes unparseable too, silently losing a whole turn
        // on top of the torn one (sessions are saved
        // continuously precisely so resume never loses work).
        use std::io::Write as _;
        let dir = std::env::temp_dir().join(format!("ab-appendtorn-{}", std::process::id()));
        let store = SessionStore::new(&dir);
        store.append("user", "q1").unwrap();
        {
            let mut f = std::fs::OpenOptions::new().append(true).open(&store.path).unwrap();
            f.write_all(b"{\"role\":\"user\",\"content\":\"unterminated").unwrap();
        }
        store.append("assistant", "a2").unwrap();
        assert_eq!(store.count(), 2, "post-torn append must survive as its own line");
        let recent = store.load_recent(12);
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0], ("user".to_string(), "q1".to_string()));
        assert_eq!(recent[1], ("assistant".to_string(), "a2".to_string()));
        // And a clean append after that adds no blank-line damage.
        store.append("user", "q3").unwrap();
        assert_eq!(store.count(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bom_prefixed_transcript_still_loads() {
        // A foreign/hand-edited transcript may start with a
        // UTF-8 BOM; the first entry must not vanish from
        // count/load (BOM is only a stream-start signature).
        let dir = std::env::temp_dir().join(format!("ab-sessbom-{}", std::process::id()));
        let store = SessionStore::new(&dir);
        store.append("user", "q1").unwrap();
        store.append("assistant", "a1").unwrap();
        let bytes = std::fs::read(&store.path).unwrap();
        let mut bommed = vec![0xef, 0xbb, 0xbf];
        bommed.extend_from_slice(&bytes);
        std::fs::write(&store.path, bommed).unwrap();
        assert_eq!(store.count(), 2, "BOM first entry not counted");
        assert_eq!(store.load_recent(12).len(), 2, "BOM first entry not loaded");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_store_mutation_never_panics() {
        // Session-store mutation net (cycle 623):
        // structure-aware mutated JSONL bytes (byte
        // flips incl. invalid UTF-8 and NUL, insertions,
        // truncations, duplications, occasional >256KiB
        // single-line entries exercising the tail-window
        // growth) must never panic any loader, and the
        // cross-loader invariants must hold: count() ==
        // load().len(), load_recent(n) is the suffix of
        // load(), export_lines length matches load().
        // Deterministic seed.
        let dir = std::env::temp_dir().join(format!("ab-sessionfuzz-{}", std::process::id()));
        let store = SessionStore::new(&dir);
        std::fs::create_dir_all(store.path.parent().unwrap()).unwrap();
        let base_line = |role: &str, content: &str| -> Vec<u8> {
            format!(
                "{{\"role\":\"{}\",\"content\":\"{}\"}}\n",
                crate::mcp::json_escape(role),
                crate::mcp::json_escape(content)
            )
            .into_bytes()
        };
        let mut base: Vec<u8> = Vec::new();
        base.extend(base_line("user", "hello"));
        base.extend(base_line("assistant", "wörld 🎉 \"quoted\" \\ slash"));
        base.extend(base_line("user", "é and \\u00e9 escape"));
        base.extend(base_line("assistant", "plain tail entry"));
        let pool: &[u8] = &[0x00, 0xFF, 0x22, 0x5C, 0x0A, 0x7B, 0xC3, 0x28];
        let mut state: u64 = 0xA076_1D64_78BD_642F;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let mut with_entries = 0usize;
        for iter in 0..2000 {
            let mut data: Vec<u8> = if iter % 50 == 49 {
                // Giant-entry variant: one entry past the
                // 256KiB initial tail window, then small ones.
                let mut d = base_line("user", &"x".repeat(300_000));
                d.extend(base_line("assistant", "after giant"));
                d.extend(base_line("user", "tail"));
                d
            } else {
                base.clone()
            };
            let ops = 1 + (next() % 3);
            for _ in 0..ops {
                if data.is_empty() {
                    break;
                }
                match next() % 4 {
                    0 => {
                        let pos = (next() as usize) % data.len();
                        data[pos] = pool[(next() as usize) % pool.len()];
                    }
                    1 => {
                        let pos = (next() as usize) % (data.len() + 1);
                        data.insert(pos, pool[(next() as usize) % pool.len()]);
                    }
                    2 => {
                        let pos = (next() as usize) % (data.len() + 1);
                        data.truncate(pos);
                    }
                    _ => {
                        let pos = (next() as usize) % data.len();
                        let chunk: Vec<u8> = data[pos..].iter().take(24).copied().collect();
                        let at = (next() as usize) % (data.len() + 1);
                        for (j, b) in chunk.iter().enumerate() {
                            data.insert(at + j, *b);
                        }
                    }
                }
            }
            std::fs::write(&store.path, &data).unwrap();
            let full = store.load();
            if !full.is_empty() {
                with_entries += 1;
            }
            assert_eq!(store.count(), full.len(), "count/load diverge at iter {iter}");
            for n in [1usize, 3, 6] {
                let tail = store.load_recent(n);
                let expect: Vec<(String, String)> = full
                    .iter()
                    .skip(full.len().saturating_sub(n))
                    .cloned()
                    .collect();
                assert_eq!(tail, expect, "load_recent({n}) not suffix of load at iter {iter}");
            }
            let exported = store.export_lines().expect("regular readable store must export");
            assert_eq!(exported.len(), full.len(), "export/load length diverge at iter {iter}");
        }
        assert!(with_entries > 500, "mutation corpus barely parsed entries: {with_entries}");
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
    fn session_blocked_predicates_pins() {
        // Direct pins (cycle 855): the blocked predicates
        // behind every store operation had only composed
        // matrix coverage. Semantics: symlink_metadata-based
        // (dangling links count), missing components are
        // neither symlinks nor non-regular, and the blocked
        // check walks file, parent, and grandparent.
        let dir = std::env::temp_dir().join(format!("ab-sesspred-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let base = dir.join(".autobuild");
        let sdir = base.join("sessions");
        let file = sdir.join("session.jsonl");
        std::fs::create_dir_all(&sdir).unwrap();
        std::fs::write(&file, "x\n").unwrap();

        assert!(!is_symlink_path(&file));
        assert!(!is_symlink_path(&dir.join("missing")));
        assert!(!is_non_regular_path(&file));
        assert!(!is_non_regular_path(&dir.join("missing")));
        assert!(is_non_regular_path(&sdir));
        assert!(!session_symlink_blocked(&file));

        #[cfg(unix)]
        {
            // Symlinked session file (regular target and dangling).
            let link = sdir.join("link.jsonl");
            std::os::unix::fs::symlink(&file, &link).unwrap();
            assert!(is_symlink_path(&link));
            assert!(is_non_regular_path(&link));
            assert!(session_symlink_blocked(&link));
            let dangling = sdir.join("dangling.jsonl");
            std::os::unix::fs::symlink(dir.join("no-such-target"), &dangling).unwrap();
            assert!(is_symlink_path(&dangling));
            assert!(session_symlink_blocked(&dangling));

            // Symlinked sessions/ parent blocks the real file too.
            let real_sessions = dir.join("real-sessions");
            std::fs::rename(&sdir, &real_sessions).unwrap();
            std::os::unix::fs::symlink(&real_sessions, &sdir).unwrap();
            assert!(session_symlink_blocked(&file));

            // Symlinked .autobuild base blocks everything under it.
            let real_base = dir.join("real-autobuild");
            std::fs::rename(&base, &real_base).unwrap();
            std::os::unix::fs::symlink(&real_base, &base).unwrap();
            assert!(session_symlink_blocked(&file));
        }

        // Refusal errors carry their exact kinds/messages.
        let e = symlink_refused();
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
        assert_eq!(e.to_string(), "refusing to follow symlinked session path");
        let e = non_regular_refused();
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
        assert_eq!(e.to_string(), "refusing non-regular session path");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn append_torn_tail_differential_fuzz() {
        // append/clear differential net (cycle 697):
        // append refuses symlinked or non-regular session
        // paths with exact messages, creates parent dirs,
        // repairs a torn tail (file not ending in newline:
        // terminator written first so the new entry is not
        // glued onto the fragment), serializes via
        // json_escape, and fsyncs. clear mirrors the
        // symlink refusal and tolerates a missing file.
        // Generated seed bytes (terminated, torn, garbage,
        // invalid-UTF8 tails) x append sequences are
        // cross-checked byte-for-byte and via load().
        fn line_of(role: &str, content: &str) -> String {
            format!(
                "{{\"role\":\"{}\",\"content\":\"{}\"}}",
                crate::mcp::json_escape(role),
                crate::mcp::json_escape(content)
            )
        }
        let base = std::env::temp_dir().join(format!("ab-appendln-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let sdir = base.join(".autobuild").join("sessions");
        std::fs::create_dir_all(&sdir).unwrap();
        let file = sdir.join("session.jsonl");
        let store = SessionStore::new(&base);
        let seeds: Vec<(Vec<u8>, Vec<(String, String)>)> = vec![
            (Vec::new(), vec![]),
            (b"\n".to_vec(), vec![]),
            (
                format!("{}\n", line_of("user", "seeded")).into_bytes(),
                vec![("user".into(), "seeded".into())],
            ),
            (
                line_of("user", "seeded").into_bytes(),
                vec![("user".into(), "seeded".into())],
            ),
            (b"{\"role\":\"user\",\"cont".to_vec(), vec![]),
            (b"{\"role\":\"user\",\"cont\n".to_vec(), vec![]),
            (b"garbage-no-newline".to_vec(), vec![]),
            (vec![0xff, 0xfe], vec![]),
            (b"x".to_vec(), vec![]),
            (
                format!("{}\n{{\"role\":\"user\",\"cont", line_of("assistant", "first")).into_bytes(),
                vec![("assistant".into(), "first".into())],
            ),
        ];
        let appends_pool: Vec<(String, String)> = vec![
            ("user".into(), "hello".into()),
            ("assistant".into(), "with \"quotes\" and \\ backslash".into()),
            ("user".into(), "multi\nline\tcontent é".into()),
            ("system".into(), String::new()),
            ("user".into(), "y".repeat(300)),
        ];
        let mut state: u64 = 0x6170_7065_6e64_7474;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let mut compared = 0usize;
        for (seed, seed_entries) in &seeds {
            for trial in 0..12 {
                std::fs::write(&file, seed).unwrap();
                let mut want_bytes: Vec<u8> = seed.clone();
                let mut want_entries: Vec<(String, String)> = seed_entries.clone();
                let n = (next() % 4) as usize;
                for _ in 0..n {
                    let (role, content) = &appends_pool[(next() as usize) % appends_pool.len()];
                    store.append(role, content).unwrap();
                    if !want_bytes.is_empty() && *want_bytes.last().unwrap() != b'\n' {
                        want_bytes.push(b'\n');
                    }
                    want_bytes.extend_from_slice(line_of(role, content).as_bytes());
                    want_bytes.push(b'\n');
                    want_entries.push((role.clone(), content.clone()));
                }
                let got_bytes = std::fs::read(&file).unwrap();
                assert_eq!(got_bytes, want_bytes, "bytes trial={trial}");
                assert_eq!(store.load(), want_entries, "load trial={trial}");
                compared += 1;
            }
        }
        assert!(compared >= 100, "barely compared: {compared}");
        // Missing file: append creates dirs + file.
        let _ = std::fs::remove_dir_all(base.join(".autobuild"));
        store.append("user", "created").unwrap();
        assert_eq!(store.load(), vec![("user".to_string(), "created".to_string())]);
        // clear: removes, tolerates missing, append recreates.
        store.clear().unwrap();
        assert_eq!(store.load(), Vec::<(String, String)>::new());
        store.clear().unwrap();
        store.append("user", "after clear").unwrap();
        assert_eq!(store.load().len(), 1);
        // Blocked: symlinked session file refuses append+clear
        // with the exact message and leaves the target intact.
        #[cfg(unix)]
        {
            let _ = std::fs::remove_dir_all(base.join(".autobuild"));
            std::fs::create_dir_all(&sdir).unwrap();
            std::fs::write(sdir.join("real.jsonl"), "sentinel\n").unwrap();
            std::os::unix::fs::symlink(sdir.join("real.jsonl"), &file).unwrap();
            let e = store.append("user", "x").unwrap_err();
            assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
            assert!(e.to_string().contains("refusing to follow symlinked session path"), "{e}");
            let e = store.clear().unwrap_err();
            assert!(e.to_string().contains("refusing to follow symlinked session path"), "{e}");
            assert_eq!(std::fs::read_to_string(sdir.join("real.jsonl")).unwrap(), "sentinel\n");
            let _ = std::fs::remove_file(&file);
            // Blocked: symlinked sessions dir.
            let _ = std::fs::remove_dir_all(base.join(".autobuild"));
            std::fs::create_dir_all(base.join(".autobuild")).unwrap();
            let elsewhere = base.join("elsewhere");
            std::fs::create_dir_all(&elsewhere).unwrap();
            std::os::unix::fs::symlink(&elsewhere, &sdir).unwrap();
            let e = store.append("user", "x").unwrap_err();
            assert!(e.to_string().contains("refusing to follow symlinked session path"), "{e}");
            assert!(!elsewhere.join("session.jsonl").exists());
            let _ = std::fs::remove_file(&sdir);
        }
        // Non-regular: directory at the session path.
        let _ = std::fs::remove_dir_all(base.join(".autobuild"));
        std::fs::create_dir_all(&sdir).unwrap();
        std::fs::create_dir_all(&file).unwrap();
        let e = store.append("user", "x").unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
        assert!(e.to_string().contains("refusing non-regular session path"), "{e}");
        assert!(store.clear().is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn blocked_path_matrix_differential_fuzz() {
        // blocked() path-component matrix net (cycle 701):
        // every session operation refuses when any component
        // of .autobuild/sessions/session.jsonl is a symlink,
        // or the session path exists but is non-regular
        // (directory/FIFO): blocked() true, load/load_recent
        // empty, count (0,false), export Err("blocked"),
        // append Err with the exact refusal (never opens a
        // FIFO, never follows a link), clear mirrors the
        // symlink refusal. Clean regular stores are never
        // blocked. (Residual TOCTOU between check and open
        // is accepted for the local single-user store.)
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let base = std::env::temp_dir().join(format!("ab-blocked-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&base);
            std::fs::create_dir_all(&base).unwrap();
            let store = SessionStore::new(&base);
            let ab = base.join(".autobuild");
            let sdir = ab.join("sessions");
            let file = sdir.join("session.jsonl");
            let assert_blocked = |label: &str, store: &SessionStore| {
                assert!(store.blocked(), "{label} blocked()");
                assert_eq!(store.load(), Vec::<(String, String)>::new(), "{label} load");
                assert_eq!(store.load_recent(6), Vec::<(String, String)>::new(), "{label} recent");
                assert_eq!(store.count_capped(1000), (0, false), "{label} count");
                assert_eq!(store.count(), 0, "{label} count()");
                assert_eq!(store.export_lines(), Err("blocked"), "{label} export");
            };
            // Clean store: not blocked, operations work.
            store.append("user", "seed").unwrap();
            assert!(!store.blocked());
            assert_eq!(store.load().len(), 1);
            // 1) Symlinked session FILE (target inside workspace).
            let _ = std::fs::remove_dir_all(&ab);
            std::fs::create_dir_all(&sdir).unwrap();
            std::fs::write(sdir.join("real.jsonl"), "{}\n").unwrap();
            symlink(sdir.join("real.jsonl"), &file).unwrap();
            assert_blocked("file-link", &store);
            let e = store.append("user", "x").unwrap_err();
            assert!(e.to_string().contains("refusing to follow symlinked session path"), "{e}");
            assert_eq!(std::fs::read_to_string(sdir.join("real.jsonl")).unwrap(), "{}\n");
            let _ = std::fs::remove_file(&file);
            // 2) Symlinked sessions DIR.
            let _ = std::fs::remove_dir_all(&sdir);
            let elsewhere = base.join("elsewhere");
            std::fs::create_dir_all(&elsewhere).unwrap();
            symlink(&elsewhere, &sdir).unwrap();
            assert_blocked("sessions-link", &store);
            assert_eq!(store.append("user", "x").unwrap_err().to_string().contains("symlinked"), true);
            assert!(!elsewhere.join("session.jsonl").exists());
            let _ = std::fs::remove_file(&sdir);
            // 3) Symlinked .autobuild DIR.
            let _ = std::fs::remove_dir_all(&ab);
            let ab_else = base.join("ab-elsewhere");
            std::fs::create_dir_all(ab_else.join("sessions")).unwrap();
            std::fs::write(ab_else.join("sessions").join("session.jsonl"), "{}\n").unwrap();
            symlink(&ab_else, &ab).unwrap();
            assert_blocked("autobuild-link", &store);
            let _ = std::fs::remove_file(&ab);
            // 4) Directory at the session path (non-regular).
            std::fs::create_dir_all(&file).unwrap();
            assert_blocked("dir-as-file", &store);
            let e = store.append("user", "x").unwrap_err();
            assert!(e.to_string().contains("refusing non-regular session path"), "{e}");
            let _ = std::fs::remove_dir_all(&file);
            // 5) FIFO at the session path (non-regular): every
            // operation must refuse BEFORE any open (no hang).
            let st = std::process::Command::new("mkfifo").arg(&file).status().unwrap();
            assert!(st.success());
            assert_blocked("fifo", &store);
            let e = store.append("user", "x").unwrap_err();
            assert!(e.to_string().contains("refusing non-regular session path"), "{e}");
            let _ = std::fs::remove_file(&file);
            // 6) Dangling symlink at the session path: symlink
            // metadata still reports a link -> blocked even
            // though the target does not exist.
            symlink(sdir.join("does-not-exist.jsonl"), &file).unwrap();
            assert_blocked("dangling-link", &store);
            let _ = std::fs::remove_file(&file);
            // 7) Regular file restored: unblocked again.
            std::fs::write(&file, "{}\n").unwrap();
            assert!(!store.blocked());
            let _ = std::fs::remove_dir_all(&base);
        }
    }

    #[test]
    fn load_recent_scaling_differential_fuzz() {
        // load_recent adaptive-window scaling net
        // (cycle 700): load_recent starts from a 256KiB tail
        // window, discards the partial first line, and
        // quadruples the window until max_entries parseable
        // entries are collected or the whole file is scanned.
        // For every generated store (small entries, single
        // entries larger than the initial window at head/
        // middle/tail, garbage interleaves, invalid UTF-8,
        // torn final lines), load_recent(k) must equal the
        // last-k suffix of the full load() for k in
        // {0,1,2,6,100,usize::MAX}.
        let base = std::env::temp_dir().join(format!("ab-tailwin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let sdir = base.join(".autobuild").join("sessions");
        std::fs::create_dir_all(&sdir).unwrap();
        let file = sdir.join("session.jsonl");
        let store = SessionStore::new(&base);
        let line_of = |role: &str, content: &str| {
            format!(
                "{{\"role\":\"{}\",\"content\":\"{}\"}}",
                crate::mcp::json_escape(role),
                crate::mcp::json_escape(content)
            )
        };
        let mut checked = 0usize;
        let mut check = |label: &str, bytes: &[u8]| {
            std::fs::write(&file, bytes).unwrap();
            let full = store.load();
            for k in [0usize, 1, 2, 6, 100, usize::MAX] {
                let got = store.load_recent(k);
                let want: Vec<(String, String)> =
                    full.iter().skip(full.len().saturating_sub(k)).cloned().collect();
                assert_eq!(got, want, "{label} k={k} fulllen={}", full.len());
                checked += 1;
            }
        };
        // Small store.
        check(
            "small",
            format!("{}\n{}\n", line_of("user", "a"), line_of("assistant", "b")).as_bytes(),
        );
        // Many small entries well past one window.
        let mut big = String::new();
        for i in 0..4000 {
            big.push_str(&line_of("user", &format!("entry-{i}")));
            big.push('\n');
        }
        check("many_small", big.as_bytes());
        // One huge entry in the middle (>256KiB), entries after it.
        let mut mid = String::new();
        mid.push_str(&line_of("user", "before"));
        mid.push('\n');
        mid.push_str(&line_of("assistant", &"h".repeat(300_000)));
        mid.push('\n');
        mid.push_str(&line_of("user", "after1"));
        mid.push('\n');
        mid.push_str(&line_of("assistant", "after2"));
        mid.push('\n');
        check("huge_middle", mid.as_bytes());
        // Huge entry as the very last line (forces expansion
        // even for k=1 when the window starts mid-entry).
        let mut tail_huge = String::new();
        for i in 0..50 {
            tail_huge.push_str(&line_of("user", &format!("e{i}")));
            tail_huge.push('\n');
        }
        tail_huge.push_str(&line_of("assistant", &"t".repeat(400_000)));
        tail_huge.push('\n');
        check("huge_tail", tail_huge.as_bytes());
        // Huge entry first, then smalls (window starts inside it).
        let mut head_huge = line_of("user", &"x".repeat(500_000));
        head_huge.push('\n');
        for i in 0..10 {
            head_huge.push_str(&line_of("assistant", &format!("s{i}")));
            head_huge.push('\n');
        }
        check("huge_head", head_huge.as_bytes());
        // Garbage interleaved past the window; expansion must
        // scan past unparseable lines to find k entries.
        let mut garb = String::new();
        garb.push_str(&line_of("user", "only-valid-early"));
        garb.push('\n');
        for _ in 0..3000 {
            garb.push_str("not json at all\n");
        }
        check("garbage_after", garb.as_bytes());
        // All garbage, large.
        check("all_garbage", &b"junk line\n".repeat(40_000));
        // Empty and newline-only.
        check("empty", b"");
        check("newlines", b"\n\n\n");
        // Torn final line (no trailing newline) after valids.
        let mut torn = String::new();
        for i in 0..3000 {
            torn.push_str(&line_of("user", &format!("t{i}")));
            torn.push('\n');
        }
        torn.push_str("{\"role\":\"user\",\"content\":\"torn");
        check("torn_tail", torn.as_bytes());
        // Invalid UTF-8 inside a valid-shaped line past the window.
        let mut inv = Vec::new();
        for i in 0..3000 {
            inv.extend_from_slice(line_of("user", &format!("v{i}")).as_bytes());
            inv.push(b'\n');
        }
        inv.extend_from_slice(b"{\"role\":\"user\",\"content\":\"bad");
        inv.push(0xff);
        inv.extend_from_slice(b"bytes\"}\n");
        inv.extend_from_slice(line_of("assistant", "final").as_bytes());
        inv.push(b'\n');
        check("invalid_utf8_tail", &inv);
        assert!(checked >= 60, "barely checked: {checked}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn count_export_differential_fuzz() {
        // count_capped / export_lines differential net
        // (cycle 696): count_inner streams split(b'\n')
        // segments accumulating consumed = len+1 per line;
        // when consumed exceeds the cap the scan stops -
        // returning (count, true) truncated WITHOUT counting
        // the over-cap line if another segment follows, or
        // counting it and returning (count, false) when it
        // is the final line. export_lines refuses "blocked"
        // on symlinked/non-regular paths, probes the 64MiB
        // counting cap, and reserializes parsed entries.
        // Generated stores (valid + known-unparseable lines
        // in varied orders) are cross-checked against a
        // segment-level simulation at boundary caps.
        fn segments(content: &[u8]) -> Vec<&[u8]> {
            if content.is_empty() {
                return Vec::new();
            }
            let mut segs: Vec<&[u8]> = content.split(|&b| b == b'\n').collect();
            if content[content.len() - 1] == b'\n' {
                segs.pop();
            }
            segs
        }
        fn count_ref(content: &[u8], parseable: &[bool], max: u64) -> (usize, bool) {
            let segs = segments(content);
            assert_eq!(segs.len(), parseable.len());
            let mut count = 0usize;
            let mut consumed: u64 = 0;
            for (i, raw) in segs.iter().enumerate() {
                consumed += raw.len() as u64 + 1;
                let over = consumed > max;
                if over && i + 1 < segs.len() {
                    return (count, true);
                }
                if parseable[i] {
                    count += 1;
                }
                if over {
                    return (count, false);
                }
            }
            (count, false)
        }
        let base = std::env::temp_dir().join(format!("ab-countexp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let store_dir = base.join(".autobuild").join("sessions");
        std::fs::create_dir_all(&store_dir).unwrap();
        let file = store_dir.join("session.jsonl");
        let store = SessionStore::new(&base);
        let esc = crate::mcp::json_escape;
        let valid = |role: &str, content: &str| {
            format!("{{\"role\":\"{}\",\"content\":\"{}\"}}", esc(role), esc(content))
        };
        // (line, parseable-by-construction)
        let pool: Vec<(String, bool)> = vec![
            (valid("user", "hello"), true),
            (valid("assistant", "hi there é\nsecond line"), true),
            (String::new(), false),
            ("garbage not json".to_string(), false),
            (valid("user", "x").replace(",\"content\":\"x\"", ""), false),
            ("{\"content\":\"orphan\"}".to_string(), false),
            (valid("system", ""), true),
            ("{\"role\":\"user\",\"content\":\"unterminated}".to_string(), false),
            (valid("user", &"y".repeat(500)), true),
        ];
        let mut state: u64 = 0x636f_756e_7465_7870;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let mut compared = 0usize;
        for case in 0..60 {
            let nlines = (next() % 9) as usize;
            let mut lines: Vec<(String, bool)> = Vec::new();
            for _ in 0..nlines {
                lines.push(pool[(next() as usize) % pool.len()].clone());
            }
            // An empty final line without a trailing newline
            // is byte-identical to a trailing newline after
            // the previous line (split() yields no segment
            // for it), so force the trailing newline then.
            let trailing_nl = next() % 2 == 0
                || lines.last().map(|(l, _)| l.is_empty()).unwrap_or(false);
            let mut content = String::new();
            for (i, (l, _)) in lines.iter().enumerate() {
                if i > 0 {
                    content.push('\n');
                }
                content.push_str(l);
            }
            if trailing_nl && !lines.is_empty() {
                content.push('\n');
            }
            std::fs::write(&file, &content).unwrap();
            let flags: Vec<bool> = lines.iter().map(|(_, p)| *p).collect();
            // Boundary caps: 0, tiny, and each cumulative
            // consumed value -1 / exact / +1.
            let mut caps: Vec<u64> = vec![0, 1, 7, u64::MAX];
            let mut cum: u64 = 0;
            for (l, _) in &lines {
                cum += l.len() as u64 + 1;
                caps.push(cum.saturating_sub(1));
                caps.push(cum);
                caps.push(cum + 1);
            }
            for cap in caps {
                let got = store.count_capped(cap);
                let want = count_ref(content.as_bytes(), &flags, cap);
                assert_eq!(got, want, "case={case} cap={cap}");
                compared += 1;
            }
            assert_eq!(store.count(), count_ref(content.as_bytes(), &flags, u64::MAX).0, "count case={case}");
            assert_eq!(store.count(), store.load().len(), "count==load case={case}");
            // export_lines reserializes exactly the parsed
            // entries in order.
            let want_entries: Vec<(String, String)> = lines
                .iter()
                .zip(flags.iter())
                .filter(|(_, p)| **p)
                .map(|((l, _), _)| {
                    let role = extract_string(l, "role").unwrap();
                    let content_e = extract_string(l, "content").unwrap();
                    (role, content_e)
                })
                .collect();
            let exported = store.export_lines().unwrap();
            let want_lines: Vec<String> = want_entries
                .iter()
                .map(|(r, c)| format!("{{\"role\":\"{}\",\"content\":\"{}\"}}", esc(r), esc(c)))
                .collect();
            assert_eq!(exported, want_lines, "export case={case}");
        }
        assert!(compared >= 500, "barely compared: {compared}");
        // Round-trip: exported lines reload to the same entries.
        let base2 = std::env::temp_dir().join(format!("ab-countexp2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base2);
        std::fs::create_dir_all(base2.join(".autobuild").join("sessions")).unwrap();
        let store2 = SessionStore::new(&base2);
        std::fs::write(&file, format!("{}\n{}\n", valid("user", "round trip"), valid("assistant", "with \"quotes\" and \\ slash"))).unwrap();
        let exported = store.export_lines().unwrap();
        std::fs::write(
            base2.join(".autobuild").join("sessions").join("session.jsonl"),
            exported.join("\n") + "\n",
        )
        .unwrap();
        assert_eq!(store2.load(), store.load());
        // Missing store: count (0,false), export Ok(empty).
        let _ = std::fs::remove_file(&file);
        assert_eq!(store.count_capped(100), (0, false));
        assert_eq!(store.export_lines().unwrap(), Vec::<String>::new());
        assert_eq!(store.load(), Vec::<(String, String)>::new());
        // Blocked: directory in place of the session file.
        std::fs::create_dir_all(&file).unwrap();
        assert!(store.blocked());
        assert_eq!(store.count_capped(100), (0, false));
        assert_eq!(store.export_lines(), Err("blocked"));
        let _ = std::fs::remove_dir_all(&file);
        // Blocked: symlinked session file (unix).
        #[cfg(unix)]
        {
            std::fs::write(store_dir.join("real.jsonl"), "{}\n").unwrap();
            std::os::unix::fs::symlink(store_dir.join("real.jsonl"), &file).unwrap();
            assert!(store.blocked());
            assert_eq!(store.export_lines(), Err("blocked"));
            let _ = std::fs::remove_file(&file);
        }
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&base2);
    }

    #[test]
    fn extract_string_exact_differential_fuzz() {
        // extract_string exactness net (cycle 685): the
        // cycle-603 net proved no-panic plus hand round-trips.
        // The session decoder differs from the agent decoder
        // (unknown escapes pass through as the literal char,
        // bad/short \u hex becomes U+FFFD and decoding
        // CONTINUES, \b/\f are not special). Generated valid
        // documents (serde-style escaping built by hand,
        // nested decoy keys, duplicates, whitespace variants)
        // must round-trip exactly; mutated documents are
        // cross-checked against a char-level reference
        // restatement of scanner + decoder.
        fn value_start_ref(line: &str, key: &str) -> Option<usize> {
            let mut depth: i32 = 0;
            let mut in_str = false;
            let mut esc = false;
            let mut str_start = 0usize;
            let idxs: Vec<(usize, char)> = line.char_indices().collect();
            let mut pos = 0usize;
            while pos < idxs.len() {
                let (i, c) = idxs[pos];
                if in_str {
                    if esc {
                        esc = false;
                    } else if c == '\\' {
                        esc = true;
                    } else if c == '"' {
                        in_str = false;
                        if depth == 1 && &line[str_start + 1..i] == key {
                            let mut j = pos + 1;
                            while j < idxs.len() && idxs[j].1.is_whitespace() {
                                j += 1;
                            }
                            if j < idxs.len() && idxs[j].1 == ':' {
                                j += 1;
                                while j < idxs.len() && idxs[j].1.is_whitespace() {
                                    j += 1;
                                }
                                if j < idxs.len() && idxs[j].1 == '"' {
                                    return Some(idxs[j].0);
                                }
                                return None;
                            }
                        }
                    }
                    pos += 1;
                    continue;
                }
                match c {
                    '"' => {
                        in_str = true;
                        str_start = i;
                    }
                    '{' | '[' => depth += 1,
                    '}' | ']' => depth -= 1,
                    _ => {}
                }
                pos += 1;
            }
            None
        }
        fn decode_ref(line: &str, key: &str) -> Option<String> {
            let start = value_start_ref(line, key)?;
            let chars: Vec<char> = line[start..].chars().collect();
            let mut out = String::new();
            let mut i = 1usize; // opening quote consumed
            while i < chars.len() {
                let c = chars[i];
                if c == '"' {
                    return Some(out);
                }
                if c == '\\' {
                    i += 1;
                    if i >= chars.len() {
                        return None;
                    }
                    let e = chars[i];
                    i += 1;
                    match e {
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        'u' => {
                            let take = 4.min(chars.len() - i);
                            let hex: String = chars[i..i + take].iter().collect();
                            let mut code =
                                u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
                            i += take;
                            let mut pushed = false;
                            if (0xD800..0xDC00).contains(&code)
                                && i + 1 < chars.len()
                                && chars[i] == '\\'
                                && chars[i + 1] == 'u'
                            {
                                let take2 = 4.min(chars.len() - (i + 2));
                                let hex2: String =
                                    chars[i + 2..i + 2 + take2].iter().collect();
                                if let Ok(lo) = u32::from_str_radix(&hex2, 16) {
                                    if (0xDC00..0xE000).contains(&lo) {
                                        code = 0x10000
                                            + (((code - 0xD800) << 10) | (lo - 0xDC00));
                                        i += 6;
                                        pushed = true;
                                    }
                                }
                            }
                            let _ = pushed;
                            out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                        }
                        other => out.push(other),
                    }
                    continue;
                }
                out.push(c);
                i += 1;
            }
            None
        }
        fn esc_json(s: &str, rng: &mut impl FnMut() -> u64) -> String {
            let mut out = String::from("\"");
            for c in s.chars() {
                let cp = c as u32;
                if c == '"' {
                    out.push_str("\\\"");
                } else if c == '\\' {
                    out.push_str("\\\\");
                } else if c == '\n' {
                    out.push_str("\\n");
                } else if c == '\r' {
                    out.push_str("\\r");
                } else if c == '\t' {
                    out.push_str("\\t");
                } else if cp < 0x20 {
                    out.push_str(&format!("\\u{:04x}", cp));
                } else if cp >= 0x7f && rng() % 2 == 0 {
                    if cp > 0xFFFF {
                        let v = cp - 0x10000;
                        out.push_str(&format!(
                            "\\u{:04x}\\u{:04x}",
                            0xD800 + (v >> 10),
                            0xDC00 + (v & 0x3FF)
                        ));
                    } else {
                        out.push_str(&format!("\\u{:04x}", cp));
                    }
                } else {
                    out.push(c);
                }
            }
            out.push('"');
            out
        }
        let mut state: u64 = 0x6578_7472_7374_7231;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let content_pool: &[char] = &[
            'a', 'Z', '0', ' ', '"', '\\', '\n', '\r', '\t', '\u{8}', '\u{c}', 'é', '𝄞', 'İ',
            '\u{1}',
        ];
        let mut roundtrips = 0usize;
        for _ in 0..1800 {
            let n = (next() % 30) as usize;
            let content: String = (0..n)
                .map(|_| content_pool[(next() as usize) % content_pool.len()])
                .collect();
            let role = ["user", "assistant"][(next() as usize) % 2];
            let ws = [" ", "\t", "\u{a0}", ""][(next() as usize) % 4];
            let doc = match next() % 4 {
                0 => format!(
                    "{{\"role\":{ws}{},\"content\":{ws}{}}}",
                    esc_json(role, &mut next),
                    esc_json(&content, &mut next)
                ),
                1 => format!(
                    "{{\"meta\":{{\"role\":\"fake\",\"content\":\"decoy\"}},\"role\":{},\"content\":{}}}",
                    esc_json(role, &mut next),
                    esc_json(&content, &mut next)
                ),
                2 => format!(
                    "{{\"content\":{},\"content\":\"second\",\"role\":{}}}",
                    esc_json(&content, &mut next),
                    esc_json(role, &mut next)
                ),
                _ => format!(
                    "{{\"arr\":[\"content\",{{\"content\":\"nested\"}}],\"content\":{},\"role\":{}}}",
                    esc_json(&content, &mut next),
                    esc_json(role, &mut next)
                ),
            };
            assert_eq!(
                extract_string(&doc, "content").as_deref(),
                Some(content.as_str()),
                "roundtrip doc={doc:?}"
            );
            assert_eq!(
                extract_string(&doc, "role").as_deref(),
                Some(role),
                "role doc={doc:?}"
            );
            roundtrips += 1;
            // Mutated variants vs reference decoder.
            let mut chars: Vec<char> = doc.chars().collect();
            for _ in 0..(1 + (next() % 3)) {
                if chars.is_empty() {
                    break;
                }
                let i = (next() as usize) % chars.len();
                match next() % 3 {
                    0 => chars[i] = ['"', '\\', 'u', '{', '}', ':', 'x'][(next() % 7) as usize],
                    1 => {
                        chars.remove(i);
                    }
                    _ => chars.insert(i, '\\'),
                }
            }
            let mutated: String = chars.into_iter().collect();
            for key in ["content", "role", "missing"] {
                assert_eq!(
                    extract_string(&mutated, key),
                    decode_ref(&mutated, key),
                    "mutated key={key} doc={mutated:?}"
                );
            }
        }
        assert!(roundtrips > 1500);
        // Session-decoder specifics pinned.
        assert_eq!(extract_string(r#"{"content":"a\bb"}"#, "content"), Some("abb".to_string()));
        assert_eq!(extract_string(r#"{"content":"a\fb"}"#, "content"), Some("afb".to_string()));
        assert_eq!(extract_string(r#"{"content":"a\xb"}"#, "content"), Some("axb".to_string()));
        assert_eq!(extract_string(r#"{"content":"\u12"}"#, "content"), None);
        assert_eq!(extract_string(r#"{"content":123}"#, "content"), None);
        assert_eq!(extract_string(r#"{"outer":{"content":"nested"}}"#, "content"), None);
    }

    #[test]
    fn extract_string_survives_mutation_fuzz_and_roundtrips() {
        // Stress net (cycle 603): mutated session lines must
        // never panic extract_string, and properly escaped
        // content (including \uXXXX surrogate pairs for
        // astral characters) must round-trip exactly.
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let alphabet: &[u8] = b"{}[]\",:0123456789truefalsn\\u :\xc3\xa9";
        for _ in 0..4000 {
            let mut bytes: Vec<u8> = Vec::new();
            for _ in 0..(next() % 80) {
                bytes.push(alphabet[(next() as usize) % alphabet.len()]);
            }
            let text = String::from_utf8_lossy(&bytes).into_owned();
            for key in ["role", "content"] {
                if let Some(v) = extract_string(&text, key) {
                    assert!(!v.is_empty() || text.contains("\"\""), "empty extract from non-empty value: {text}");
                }
            }
        }
        // Escaped round-trips, including surrogate pairs:
        // build the JSON string content with \uXXXX escapes
        // for every non-ASCII/control char (astral planes as
        // surrogate pairs, as strict JSON writers emit).
        let samples: &[&str] = &[
            "plain",
            "with \"quotes\" and \\backslash\\",
            "tab\tnewline\ncarriage\rreturn",
            "café \u{4e2d}\u{6587}",
            "emoji \u{1f600} pair \u{1d11e}",
            "lone \u{1} control",
        ];
        for s in samples {
            let mut esc = String::from("{\"role\":\"user\",\"content\":\"");
            for c in s.chars() {
                let cp = c as u32;
                if cp < 0x20 || cp >= 0x7f {
                    if cp > 0xFFFF {
                        let v = cp - 0x10000;
                        esc.push_str(&format!("\\u{:04x}\\u{:04x}", 0xD800 + (v >> 10), 0xDC00 + (v & 0x3FF)));
                    } else {
                        esc.push_str(&format!("\\u{cp:04x}"));
                    }
                } else if c == '"' || c == '\\' {
                    esc.push('\\');
                    esc.push(c);
                } else {
                    esc.push(c);
                }
            }
            esc.push_str("\"}");
            assert_eq!(
                extract_string(&esc, "content").as_deref(),
                Some(*s),
                "escaped round-trip failed for {s:?}: {esc}"
            );
        }
    }

    #[test]
    fn extract_string_ignores_nested_same_name_keys() {
        // extract_string substring-searched for "key" anywhere:
        // a nested object carrying role/content before the real
        // top-level keys hijacked the parsed entry (role=fake
        // drops the turn in seed pairing; content=evil injects).
        let line = r#"{"meta":{"role":"fake","content":"evil"},"role":"user","content":"real"}"#;
        assert_eq!(extract_string(line, "role").unwrap(), "user");
        assert_eq!(extract_string(line, "content").unwrap(), "real");
        // Normal writer order still parses.
        let line2 = "{\"role\":\"assistant\",\"content\":\"hi\\nthere\"}";
        assert_eq!(extract_string(line2, "role").unwrap(), "assistant");
        assert_eq!(extract_string(line2, "content").unwrap(), "hi\nthere");
        // Multibyte whitespace after colons must not panic the
        // byte-wise skip (NBSP is_whitespace but 2 bytes).
        let line3 = "{\"role\":\u{a0}\"user\",\"content\":\u{2003}\"hi\"}";
        assert_eq!(extract_string(line3, "role").unwrap(), "user");
        assert_eq!(extract_string(line3, "content").unwrap(), "hi");
    }

    #[test]
    fn extract_round_trips_escapes() {
        let line = "{\"role\":\"user\",\"content\":\"a\\n\\\"b\\\"\"}";
        assert_eq!(extract_string(line, "content").unwrap(), "a\n\"b\"");
    }

    #[cfg(unix)]
    #[test]
    fn session_store_refuses_symlinked_paths() {
        // append() followed symlinks: a planted .autobuild (or
        // sessions/, or the session file itself) symlink
        // redirected session writes outside the workspace, or
        // appended JSONL onto an arbitrary target file. Refuse
        // (callers already ignore append errors: no persist,
        // no escape). Reads likewise treat a symlinked session
        // file as absent instead of resuming foreign content.
        let base = std::env::temp_dir().join(format!("ab-sesslink-{}", std::process::id()));
        let ws = base.join("ws");
        let outside = base.join("outside");
        std::fs::create_dir_all(ws.join(".autobuild").join("sessions")).unwrap();
        std::fs::create_dir_all(outside.join("sessions")).unwrap();
        // 1. Symlinked .autobuild dir -> outside.
        let ws1 = base.join("ws1");
        std::fs::create_dir_all(&ws1).unwrap();
        std::os::unix::fs::symlink(&outside, ws1.join(".autobuild")).unwrap();
        let store1 = SessionStore::new(&ws1);
        assert!(store1.append("user", "hi").is_err(), "append followed .autobuild symlink");
        assert!(
            !outside.join("sessions").join("session.jsonl").exists(),
            "session written outside the workspace"
        );
        // 2. Symlinked session file -> victim file.
        let victim = base.join("victim.txt");
        std::fs::write(&victim, "ORIGINAL\n").unwrap();
        std::os::unix::fs::symlink(&victim, ws.join(".autobuild").join("sessions").join("session.jsonl")).unwrap();
        let store = SessionStore::new(&ws);
        assert!(store.append("user", "hi").is_err(), "append followed session-file symlink");
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "ORIGINAL\n");
        assert_eq!(store.count(), 0, "count read through symlink");
        assert!(store.load_recent(12).is_empty(), "load read through symlink");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn session_store_refuses_non_regular_path() {
        // Symlinked session paths are refused (above), but a
        // FIFO planted at the session path blocked every open:
        // count_capped at REPL startup, load_recent on resume,
        // and append on the first turn (fifo(7): opening blocks
        // until the other end opens; no read timeout exists).
        // Non-regular paths must be refused by metadata like
        // symlinks: reads as absent, append as an error.
        let base = std::env::temp_dir().join(format!("ab-sessfifo-{}", std::process::id()));
        let ws = base.join("ws");
        std::fs::create_dir_all(ws.join(".autobuild").join("sessions")).unwrap();
        let store = SessionStore::new(&ws);
        let st = std::process::Command::new("mkfifo")
            .arg(&store.path)
            .status()
            .expect("mkfifo available");
        assert!(st.success(), "mkfifo failed");
        use std::sync::mpsc;
        use std::time::Duration;
        // count_capped (REPL startup splash)
        let (tx, rx) = mpsc::channel();
        let w = ws.clone();
        std::thread::spawn(move || {
            let _ = tx.send(format!("{:?}", SessionStore::new(&w).count_capped(1024)));
        });
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(s) => assert_eq!(s, "(0, false)", "count on FIFO path"),
            Err(_) => panic!("count_capped blocked opening a FIFO session path"),
        }
        // load_recent (resume)
        let (tx, rx) = mpsc::channel();
        let w = ws.clone();
        std::thread::spawn(move || {
            let _ = tx.send(SessionStore::new(&w).load_recent(12).len().to_string());
        });
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(s) => assert_eq!(s, "0", "load_recent on FIFO path"),
            Err(_) => panic!("load_recent blocked opening a FIFO session path"),
        }
        // append (first turn)
        let (tx, rx) = mpsc::channel();
        let w = ws.clone();
        std::thread::spawn(move || {
            let _ = tx.send(
                SessionStore::new(&w)
                    .append("user", "hi")
                    .map_err(|e| e.to_string()),
            );
        });
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => panic!("append to FIFO session path succeeded"),
            Ok(Err(e)) => assert!(e.contains("non-regular"), "{e}"),
            Err(_) => panic!("append blocked opening a FIFO session path"),
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn clear_refuses_symlinked_paths() {
        // append/count/load refuse symlinked session paths, but
        // clear() deleted blindly: a planted .autobuild symlink
        // let /clear delete session.jsonl outside the workspace.
        let base = std::env::temp_dir().join(format!("ab-sessclear-{}", std::process::id()));
        let outside = base.join("outside");
        std::fs::create_dir_all(outside.join("sessions")).unwrap();
        let victim = outside.join("sessions").join("session.jsonl");
        std::fs::write(&victim, "keep me\n").unwrap();
        // 1. Symlinked .autobuild dir -> outside.
        let ws1 = base.join("ws1");
        std::fs::create_dir_all(&ws1).unwrap();
        std::os::unix::fs::symlink(&outside, ws1.join(".autobuild")).unwrap();
        let store1 = SessionStore::new(&ws1);
        assert!(store1.clear().is_err(), "clear followed .autobuild symlink");
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep me\n");
        // 2. Symlinked session file -> victim file.
        let ws2 = base.join("ws2");
        std::fs::create_dir_all(ws2.join(".autobuild").join("sessions")).unwrap();
        std::os::unix::fs::symlink(&victim, ws2.join(".autobuild").join("sessions").join("session.jsonl")).unwrap();
        let store2 = SessionStore::new(&ws2);
        assert!(store2.clear().is_err(), "clear followed session-file symlink");
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep me\n");
        // 3. Normal clear still works.
        let store3 = SessionStore::new(&ws2);
        let _ = std::fs::remove_file(ws2.join(".autobuild").join("sessions").join("session.jsonl"));
        store3.append("user", "hi").unwrap();
        assert!(store3.path.exists());
        store3.clear().unwrap();
        assert!(!store3.path.exists(), "normal clear failed");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn session_reads_refuse_symlinked_parents() {
        // append/clear refuse symlinked .autobuild/sessions
        // parents, but count/load only checked the final file
        // component: a symlinked sessions/ dir fed an outside
        // transcript into resume/counts. All four operations
        // must share the same path guard.
        let base = std::env::temp_dir().join(format!("ab-sessparlink-{}", std::process::id()));
        let outside_ws = base.join("outside");
        let ws = base.join("ws");
        std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
        let foreign = SessionStore::new(&outside_ws);
        foreign.append("user", "foreign q").unwrap();
        foreign.append("assistant", "foreign a").unwrap();
        std::os::unix::fs::symlink(
            outside_ws.join(".autobuild").join("sessions"),
            ws.join(".autobuild").join("sessions"),
        )
        .unwrap();
        let store = SessionStore::new(&ws);
        assert_eq!(store.count(), 0, "count read through symlinked sessions/ dir");
        assert!(
            store.load_recent(12).is_empty(),
            "load_recent read through symlinked sessions/ dir"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn load_tolerates_invalid_utf8_lossily() {
        // .lines() errors on any invalid UTF-8 byte, silently
        // dropping the whole entry (count and load alike),
        // while lessons/read tools decode lossily. A foreign
        // transcript with one latin-1 byte must load with a
        // replacement char, not vanish.
        use std::io::Write as _;
        let dir = std::env::temp_dir().join(format!("ab-sessutf8-{}", std::process::id()));
        let store = SessionStore::new(&dir);
        store.append("user", "clean before").unwrap();
        {
            let mut f = std::fs::OpenOptions::new().append(true).open(&store.path).unwrap();
            f.write_all(b"{\"role\":\"user\",\"content\":\"caf\xe9 prompt\"}\n").unwrap();
        }
        store.append("assistant", "clean after").unwrap();
        assert_eq!(store.count(), 3, "invalid-utf8 entry not counted");
        let loaded = store.load_recent(12);
        assert_eq!(loaded.len(), 3, "invalid-utf8 entry dropped: {loaded:?}");
        assert_eq!(loaded[1].0, "user");
        assert!(loaded[1].1.contains('\u{FFFD}'), "lossy replacement missing: {:?}", loaded[1].1);
        assert!(loaded[1].1.contains("prompt"), "content mangled: {:?}", loaded[1].1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_recent_tail_matches_full_load_on_huge_transcript() {
        // Characterization for bounded tail reads: load_recent(12)
        // must return exactly the last 12 entries even when they
        // are individually huge (multi-MB tail) and when huge
        // entries precede a small tail. This held under the old
        // full-file scan; the tail-window implementation must
        // preserve it while reading less on the common path.
        let dir = std::env::temp_dir().join(format!("ab-sesstail-{}", std::process::id()));
        let store = SessionStore::new(&dir);
        let big = "x".repeat(300_000);
        for i in 0..5 {
            store.append("user", &format!("huge-{i}-{big}")).unwrap();
        }
        for i in 0..20 {
            store.append(if i % 2 == 0 { "user" } else { "assistant" }, &format!("small-{i}")).unwrap();
        }
        let recent = store.load_recent(12);
        let all = store.load();
        assert_eq!(recent.len(), 12);
        assert_eq!(recent, all[all.len() - 12..].to_vec());
        // Huge-tail case: 12 entries of ~300KB each at the end.
        let dir2 = std::env::temp_dir().join(format!("ab-sesstail2-{}", std::process::id()));
        let store2 = SessionStore::new(&dir2);
        store2.append("user", "tiny first").unwrap();
        for i in 0..12 {
            let role = if i % 2 == 0 { "user" } else { "assistant" };
            store2.append(role, &format!("tail-{i}-{big}")).unwrap();
        }
        let recent2 = store2.load_recent(12);
        assert_eq!(recent2.len(), 12, "huge tail entries lost: {}", recent2.len());
        assert!(recent2[0].1.starts_with("tail-0-"), "wrong tail start: {:.20}", recent2[0].1);
        assert!(recent2[11].1.starts_with("tail-11-"));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_store_is_blocked_not_empty() {
        // A permission-denied (but regular) session file read
        // as an empty store everywhere: doctor counted 0
        // entries like a fresh workspace, traces exported
        // empty, resume seeded nothing - indistinguishable
        // from missing. blocked() must include unreadable
        // existing files so every display surface names it.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-sessperm-{}", std::process::id()));
        let store = SessionStore::new(&dir);
        store.append("user", "q").unwrap();
        std::fs::set_permissions(&store.path, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::File::open(&store.path).is_ok() {
            // Privileged (root): mode bits do not block reads.
            let _ = std::fs::set_permissions(&store.path, std::fs::Permissions::from_mode(0o644));
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        assert!(store.blocked(), "unreadable existing store not blocked");
        assert_eq!(store.export_lines(), Err("blocked"));
        assert_eq!(store.count(), 0);
        let _ = std::fs::set_permissions(&store.path, std::fs::Permissions::from_mode(0o644));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_lines_empty_blocked_and_populated() {
        // Shared export used by `autobuild traces` (CLI) and
        // /traces (REPL): missing store exports empty, blocked
        // refuses by name, populated round-trips entries.
        let dir = std::env::temp_dir().join(format!("ab-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = SessionStore::new(&dir);
        assert_eq!(store.export_lines(), Ok(Vec::new()));
        store.append("user", "q \"quoted\"").unwrap();
        store.append("assistant", "a\tb").unwrap();
        let lines = store.export_lines().unwrap();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].contains("q"), "{lines:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn count_capped_bounds_startup_scan() {
        // count() streamed the whole transcript (two extraction
        // scans per line) on every REPL start just to print
        // "N entr(ies)". Capped counting must stay exact on
        // small files, count a final over-cap line when it is
        // the last line, and flag truncation when more lines
        // follow beyond the cap.
        let dir = std::env::temp_dir().join(format!("ab-sesscount-{}", std::process::id()));
        let store = SessionStore::new(&dir);
        store.append("user", "q1").unwrap();
        store.append("assistant", "a1").unwrap();
        store.append("user", "q2").unwrap();
        assert_eq!(store.count_capped(16 * 1024 * 1024), (3, false));
        assert_eq!(store.count_capped(10), (0, true));
        assert_eq!(store.count(), 3);
        let _ = std::fs::remove_dir_all(&dir);
        // Single huge final line over cap: counted, not truncated.
        let dir2 = std::env::temp_dir().join(format!("ab-sesscount2-{}", std::process::id()));
        let store2 = SessionStore::new(&dir2);
        store2.append("user", &"x".repeat(1000)).unwrap();
        assert_eq!(store2.count_capped(10), (1, false));
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn top_level_string_quote_pins() {
        // Direct pins (cycle 832): the quote locator behind
        // extract_string had no direct tests (only exercised
        // through the decoder nets). It returns the byte
        // index of the value's opening quote for a depth-1
        // key, skips nested/key-as-value strings, and
        // refuses immediately when the matched value is not
        // a string.
        assert_eq!(top_level_string_quote(r#"{"role":"user"}"#, "role"), Some(8));
        assert_eq!(top_level_string_quote(r#"{"role": "user"}"#, "role"), Some(9));
        assert_eq!(top_level_string_quote(r#"{"role" :"user"}"#, "role"), Some(9));
        assert_eq!(
            top_level_string_quote(r#"{"a":{"role":"x"},"role":"user"}"#, "role"),
            Some(25)
        );
        assert_eq!(
            top_level_string_quote(r#"{"a":"b\"c","role":"user"}"#, "role"),
            Some(19)
        );
        assert_eq!(
            top_level_string_quote(r#"{"role":"user","role":"admin"}"#, "role"),
            Some(8)
        );
        assert_eq!(
            top_level_string_quote(r#"{"x":"role","role":"user"}"#, "role"),
            Some(19)
        );
        assert_eq!(top_level_string_quote(r#"{"role":5}"#, "role"), None);
        assert_eq!(top_level_string_quote(r#"{"role":null}"#, "role"), None);
        assert_eq!(top_level_string_quote(r#""role":"user""#, "role"), None);
        assert_eq!(top_level_string_quote(r#"{"Role":"user"}"#, "role"), None);
        // Unterminated value: the locator returns the opening
        // quote regardless (extract_string fails downstream).
        assert_eq!(top_level_string_quote(r#"{"role":"user}"#, "role"), Some(8));
        assert_eq!(top_level_string_quote("", "role"), None);
        assert_eq!(top_level_string_quote(r#"{}"#, "role"), None);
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
    #[test]
    fn named_sessions_validate_and_isolate() {
        assert!(validate_session_name("session").is_ok());
        assert!(validate_session_name("work-2026.01_a").is_ok());
        for bad in ["", ".", "..", "../x", "a/b", ".hidden", "-lead", "_lead", "with space", "a\\b", "é"] {
            assert!(validate_session_name(bad).is_err(), "accepted {bad:?}");
        }
        let long = "a".repeat(MAX_SESSION_NAME_CHARS + 1);
        assert!(validate_session_name(&long).is_err());
        assert!(validate_session_name(&"a".repeat(MAX_SESSION_NAME_CHARS)).is_ok());
        let dir = std::env::temp_dir().join(format!("ab-namedsess-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let default = SessionStore::new(&dir);
        assert_eq!(default.name, "session");
        let explicit = SessionStore::named(&dir, "session").unwrap();
        assert_eq!(explicit.path, default.path);
        let work = SessionStore::named(&dir, "work").unwrap();
        assert_eq!(work.path, dir.join(".autobuild/sessions/work.jsonl"));
        work.append("user", "work prompt").unwrap();
        work.append("assistant", "work reply").unwrap();
        default.append("user", "default prompt").unwrap();
        assert_eq!(work.load().len(), 2);
        assert_eq!(default.load().len(), 1);
        let listed = SessionStore::list(&dir).unwrap();
        assert_eq!(listed, vec![("session".to_string(), 1), ("work".to_string(), 2)]);
        // Junk, symlinks and non-regular files are not sessions.
        let sdir = dir.join(".autobuild/sessions");
        std::fs::write(sdir.join("notjsonl.txt"), "x").unwrap();
        std::fs::write(sdir.join("bad name.jsonl"), "x").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(
                dir.join("secret"),
                sdir.join("link.jsonl"),
            )
            .unwrap();
        }
        std::fs::create_dir_all(sdir.join("adir.jsonl")).unwrap();
        let listed = SessionStore::list(&dir).unwrap();
        assert_eq!(listed, vec![("session".to_string(), 1), ("work".to_string(), 2)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

}
