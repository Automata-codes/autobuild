//! Structured timeline for UI surfaces: bounded line diffs captured
//! from real before/after workspace bytes, JSON (de)serialization for
//! the `ToolCompleted.edits_json` event field, event-stream activity
//! reconstruction, and per-path aggregation for review cards.
//!
//! Everything here is pure except the `snapshot_before`/`finalize_edits`
//! helpers, which read workspace files through `sandbox::resolve_inside`
//! (same symlink/escape guards as tools). No text is invented: an edit
//! with no readable before/after content yields no preview.

use crate::events::{Event, EventKind};
use crate::json::Json;
use crate::provider::ToolCall;
use std::path::Path;

/// Maximum diff lines kept in one preview (counts remain exact for the
/// whole file; `truncated` says the preview was cut).
pub const MAX_DIFF_LINES: usize = 48;
/// Maximum aggregate diff lines across repeated edits of one path.
pub const MAX_AGGREGATE_DIFF_LINES: usize = 64;
/// Files larger than this skip preview extraction (never read whole
/// huge files into UI state).
const MAX_PREVIEW_FILE_BYTES: u64 = 512 * 1024;
/// DP cell guard for exact LCS (mid-region after prefix/suffix trim).
const MAX_LCS_CELLS: usize = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    /// ' ' context, '+' added, '-' removed.
    pub kind: char,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEdit {
    pub path: String,
    pub adds: usize,
    pub dels: usize,
    pub created: bool,
    pub deleted: bool,
    pub diff: Vec<DiffLine>,
    pub truncated: bool,
}

impl FileEdit {
    pub fn to_json(&self) -> Json {
        let mut o = Json::object();
        o.insert("path", Json::str(self.path.clone()));
        o.insert("adds", Json::num(self.adds));
        o.insert("dels", Json::num(self.dels));
        o.insert("created", Json::bool(self.created));
        o.insert("deleted", Json::bool(self.deleted));
        o.insert("truncated", Json::bool(self.truncated));
        let mut lines = Json::array();
        for l in &self.diff {
            let mut lo = Json::object();
            lo.insert("kind", Json::str(l.kind.to_string()));
            lo.insert("text", Json::str(l.text.clone()));
            lines.insert_push(lo);
        }
        o.insert("diff", lines);
        o
    }

    pub fn from_json(v: &Json) -> Option<Self> {
        let path = v.get("path")?.as_str()?.to_string();
        let adds = v.get("adds").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        let dels = v.get("dels").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        let created = v.get("created").and_then(|x| x.as_bool()).unwrap_or(false);
        let deleted = v.get("deleted").and_then(|x| x.as_bool()).unwrap_or(false);
        let truncated = v
            .get("truncated")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        let mut diff = Vec::new();
        if let Some(arr) = v.get("diff").and_then(|x| x.as_array()) {
            for item in arr.iter().take(MAX_AGGREGATE_DIFF_LINES) {
                let kind = item
                    .get("kind")
                    .and_then(|x| x.as_str())
                    .and_then(|s| s.chars().next())
                    .unwrap_or(' ');
                let text = item
                    .get("text")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                diff.push(DiffLine { kind, text });
            }
        }
        Some(Self {
            path,
            adds,
            dels,
            created,
            deleted,
            diff,
            truncated,
        })
    }
}

/// Tiny extension so `Json::array()` can be built without reaching
/// into the enum from this module.
trait JsonArrayPush {
    fn insert_push(&mut self, v: Json);
}
impl JsonArrayPush for Json {
    fn insert_push(&mut self, v: Json) {
        if let Json::Array(a) = self {
            a.push(v);
        }
    }
}

pub fn edits_to_json(edits: &[FileEdit]) -> String {
    let mut arr = Json::array();
    for e in edits {
        arr.insert_push(e.to_json());
    }
    arr.to_string_compact()
}

pub fn edits_from_json(s: &str) -> Vec<FileEdit> {
    let Ok(Json::Array(items)) = Json::parse(s) else {
        return Vec::new();
    };
    items.iter().filter_map(FileEdit::from_json).collect()
}

fn clip_line(s: &str, max_chars: usize) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect();
    if cleaned.chars().count() <= max_chars {
        return cleaned;
    }
    let kept: String = cleaned.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{kept}…")
}

/// Full diff + exact add/del counts for the middle region, bounded
/// event collection for the preview.
fn diff_middle(
    a: &[&str],
    b: &[&str],
    preview_cap: usize,
) -> (Vec<DiffLine>, usize, usize, bool) {
    let n = a.len();
    let m = b.len();
    if n == 0 && m == 0 {
        return (Vec::new(), 0, 0, false);
    }
    if n.saturating_mul(m) > MAX_LCS_CELLS {
        // Very large rewrite: counts from the changed region, bounded
        // preview (first `preview_cap` lines).
        let mut ev = Vec::new();
        let mut truncated = false;
        for line in a {
            if ev.len() < preview_cap {
                ev.push(DiffLine {
                    kind: '-',
                    text: clip_line(line, 200),
                });
            } else {
                truncated = true;
            }
        }
        for line in b {
            if ev.len() < preview_cap {
                ev.push(DiffLine {
                    kind: '+',
                    text: clip_line(line, 200),
                });
            } else {
                truncated = true;
            }
        }
        return (ev, m, n, truncated);
    }
    let width = m + 1;
    let mut dp = vec![0u32; (n + 1) * width];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * width + j] = if a[i] == b[j] {
                dp[(i + 1) * width + j + 1] + 1
            } else {
                dp[(i + 1) * width + j].max(dp[i * width + j + 1])
            };
        }
    }
    let mut events = Vec::new();
    let mut adds = 0usize;
    let mut dels = 0usize;
    let mut truncated = false;
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if a[i] == b[j] {
            if events.len() < preview_cap {
                events.push(DiffLine {
                    kind: ' ',
                    text: clip_line(a[i], 200),
                });
            }
            i += 1;
            j += 1;
        } else if dp[(i + 1) * width + j] >= dp[i * width + j + 1] {
            dels += 1;
            if events.len() < preview_cap {
                events.push(DiffLine {
                    kind: '-',
                    text: clip_line(a[i], 200),
                });
            } else {
                truncated = true;
            }
            i += 1;
        } else {
            adds += 1;
            if events.len() < preview_cap {
                events.push(DiffLine {
                    kind: '+',
                    text: clip_line(b[j], 200),
                });
            } else {
                truncated = true;
            }
            j += 1;
        }
    }
    while i < n {
        dels += 1;
        if events.len() < preview_cap {
            events.push(DiffLine {
                kind: '-',
                text: clip_line(a[i], 200),
            });
        } else {
            truncated = true;
        }
        i += 1;
    }
    while j < m {
        adds += 1;
        if events.len() < preview_cap {
            events.push(DiffLine {
                kind: '+',
                text: clip_line(b[j], 200),
            });
        } else {
            truncated = true;
        }
        j += 1;
    }
    (events, adds, dels, truncated)
}

/// Compute a bounded, exact-stat line diff between two text images.
/// `None` on either side means the file did not exist. Returns `None`
/// when content is unchanged (and neither created nor deleted).
pub fn compute_edit(
    path: &str,
    before: Option<&str>,
    after: Option<&str>,
    max_lines: usize,
) -> Option<FileEdit> {
    let created = before.is_none() && after.is_some();
    let deleted = before.is_some() && after.is_none();
    let b = before.unwrap_or("");
    let a = after.unwrap_or("");
    if !created && !deleted && b == a {
        return None;
    }
    let b_lines: Vec<&str> = b.lines().collect();
    let a_lines: Vec<&str> = a.lines().collect();
    let mut pre = 0usize;
    while pre < b_lines.len() && pre < a_lines.len() && b_lines[pre] == a_lines[pre] {
        pre += 1;
    }
    let mut suf = 0usize;
    while suf < b_lines.len().saturating_sub(pre)
        && suf < a_lines.len().saturating_sub(pre)
        && b_lines[b_lines.len() - 1 - suf] == a_lines[a_lines.len() - 1 - suf]
    {
        suf += 1;
    }
    let mid_b = &b_lines[pre..b_lines.len() - suf];
    let mid_a = &a_lines[pre..a_lines.len() - suf];
    let cap = max_lines.max(1);
    let (mid_events, adds, dels, mid_truncated) = diff_middle(mid_b, mid_a, cap);
    let pre_ctx = pre.min(2);
    let suf_ctx = suf.min(2);
    let reserve_ctx = if mid_truncated || mid_events.len() > cap.saturating_sub(pre_ctx + suf_ctx) {
        pre_ctx
    } else {
        pre_ctx + suf_ctx
    };
    let budget = cap.saturating_sub(reserve_ctx);
    let mut diff: Vec<DiffLine> = Vec::new();
    for line in &b_lines[pre - pre_ctx..pre] {
        diff.push(DiffLine {
            kind: ' ',
            text: clip_line(line, 200),
        });
    }
    let mut truncated = mid_truncated;
    let mut used = 0usize;
    for ev in mid_events {
        if used < budget {
            diff.push(ev);
            used += 1;
        } else {
            truncated = true;
        }
    }
    if !truncated && suf_ctx > 0 {
        for line in &b_lines[b_lines.len() - suf..b_lines.len() - suf + suf_ctx] {
            diff.push(DiffLine {
                kind: ' ',
                text: clip_line(line, 200),
            });
        }
    }
    while diff.len() > cap {
        diff.pop();
        truncated = true;
    }
    Some(FileEdit {
        path: path.to_string(),
        adds,
        dels,
        created,
        deleted,
        diff,
        truncated,
    })
}

/// Merge repeated edits of the same path in order: stats summed,
/// created/deleted unioned, diff lines concatenated up to the aggregate
/// cap.
pub fn aggregate_edits(edits: &[FileEdit]) -> Vec<FileEdit> {
    let mut out: Vec<FileEdit> = Vec::new();
    for e in edits {
        if let Some(existing) = out.iter_mut().find(|x| x.path == e.path) {
            existing.adds = existing.adds.saturating_add(e.adds);
            existing.dels = existing.dels.saturating_add(e.dels);
            existing.created |= e.created;
            existing.deleted |= e.deleted;
            for l in &e.diff {
                if existing.diff.len() < MAX_AGGREGATE_DIFF_LINES {
                    existing.diff.push(l.clone());
                } else {
                    existing.truncated = true;
                }
            }
            existing.truncated |= e.truncated;
        } else {
            let mut copy = e.clone();
            if copy.diff.len() > MAX_AGGREGATE_DIFF_LINES {
                copy.diff.truncate(MAX_AGGREGATE_DIFF_LINES);
                copy.truncated = true;
            }
            out.push(copy);
        }
    }
    out
}

fn normalize_rel(raw: &str) -> String {
    let mut p = raw.trim();
    while let Some(rest) = p.strip_prefix("./") {
        p = rest;
    }
    p.to_string()
}

/// Paths a tool call may mutate (empty for non-mutating tools).
pub fn call_edit_paths(call: &ToolCall) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    match call.name.as_str() {
        "edit_file" | "write_file" | "append_file" => {
            if let Some(p) = crate::agent::arg_string(&call.arguments, "path") {
                let p = normalize_rel(&p);
                if !p.is_empty() {
                    out.push(p);
                }
            }
        }
        "apply_patch" => {
            if let Some(patch) = crate::agent::arg_string(&call.arguments, "patch") {
                if let Ok(files) = crate::registry::parse_patch(&patch) {
                    for f in files {
                        let p = f.new_path.or(f.old_path).unwrap_or_default();
                        let p = normalize_rel(&p);
                        if !p.is_empty() && !out.contains(&p) {
                            out.push(p);
                        }
                    }
                }
            }
        }
        _ => {}
    }
    out
}

fn read_opt(workspace: &Path, rel: &str) -> (bool, Option<String>) {
    let Ok(path) = crate::sandbox::resolve_inside(workspace, rel) else {
        return (false, None);
    };
    let meta = match std::fs::metadata(&path) {
        Ok(m) => m,
        Err(_) => return (false, None),
    };
    if !meta.is_file() {
        return (false, None);
    }
    if meta.len() > MAX_PREVIEW_FILE_BYTES {
        return (true, None);
    }
    match std::fs::read(&path) {
        Ok(bytes) if !crate::sandbox::looks_binary(&bytes) => {
            (true, Some(String::from_utf8_lossy(&bytes).into_owned()))
        }
        _ => (true, None),
    }
}

#[derive(Debug, Clone)]
pub struct BeforeFile {
    pub path: String,
    pub existed: bool,
    pub text: Option<String>,
}

/// Snapshot the pre-execution content of every path a mutating call
/// can touch. Non-mutating calls return empty.
pub fn snapshot_before(workspace: &Path, call: &ToolCall) -> Vec<BeforeFile> {
    call_edit_paths(call)
        .into_iter()
        .map(|path| {
            let (existed, text) = read_opt(workspace, &path);
            BeforeFile {
                path,
                existed,
                text,
            }
        })
        .collect()
}

/// Build edit previews from before snapshots + current on-disk
/// content (after execution). Skips unreadable images honestly rather
/// than mislabelling an existing large file as created.
pub fn finalize_edits(workspace: &Path, before: &[BeforeFile]) -> Vec<FileEdit> {
    let mut out = Vec::new();
    for b in before {
        let (after_exists, after_text) = read_opt(workspace, &b.path);
        if (b.existed && b.text.is_none()) || (after_exists && after_text.is_none()) {
            continue;
        }
        let before_img = if b.existed {
            Some(b.text.as_deref().unwrap_or(""))
        } else {
            None
        };
        let after_img = if after_exists {
            Some(after_text.as_deref().unwrap_or(""))
        } else {
            None
        };
        if let Some(e) = compute_edit(&b.path, before_img, after_img, MAX_DIFF_LINES) {
            out.push(e);
        }
    }
    out
}

/// Live observer callback payload for UI seams (TUI/web).
#[derive(Debug, Clone, Copy)]
pub struct ToolHook<'a> {
    /// "requested" or "completed".
    pub phase: &'a str,
    pub tool: &'a str,
    pub call_id: &'a str,
    pub brief: &'a str,
    /// "" | "ok" | "error" (completed only).
    pub outcome: &'a str,
    /// First line of the tool result (completed only).
    pub detail: &'a str,
    pub edits: &'a [FileEdit],
}

/// One tool call reconstructed from the typed event stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolActivity {
    pub call_id: String,
    pub tool: String,
    pub brief: String,
    /// "" pending, "ok" or "error".
    pub outcome: String,
    pub detail: String,
    pub edits: Vec<FileEdit>,
}

impl ToolActivity {
    pub fn to_json(&self) -> Json {
        let mut o = Json::object();
        o.insert("call_id", Json::str(self.call_id.clone()));
        o.insert("tool", Json::str(self.tool.clone()));
        o.insert("brief", Json::str(self.brief.clone()));
        o.insert(
            "label",
            Json::str(tool_action_label(&self.tool, &self.brief)),
        );
        o.insert(
            "state",
            Json::str(if self.outcome.is_empty() {
                "requested"
            } else {
                self.outcome.as_str()
            }),
        );
        o.insert("detail", Json::str(self.detail.clone()));
        let mut edits = Json::array();
        for e in &self.edits {
            edits.insert_push(e.to_json());
        }
        o.insert("edits", edits);
        o
    }
}

/// Reconstruct ordered tool activities from a turn's events. Events
/// without a matching request still surface (never hide real work).
pub fn build_activities(events: &[Event]) -> Vec<ToolActivity> {
    let mut out: Vec<ToolActivity> = Vec::new();
    for e in events {
        match e.kind {
            EventKind::ToolRequested => {
                let tool = e
                    .data
                    .get("tool")
                    .cloned()
                    .unwrap_or_else(|| "tool".to_string());
                let call_id = e.data.get("call_id").cloned().unwrap_or_default();
                let brief = e
                    .data
                    .get("brief")
                    .cloned()
                    .unwrap_or_else(|| e.message.clone());
                out.push(ToolActivity {
                    call_id,
                    tool,
                    brief,
                    outcome: String::new(),
                    detail: String::new(),
                    edits: Vec::new(),
                });
            }
            EventKind::ToolCompleted => {
                let tool = e
                    .data
                    .get("tool")
                    .cloned()
                    .unwrap_or_else(|| "tool".to_string());
                let call_id = e.data.get("call_id").cloned().unwrap_or_default();
                let outcome = e
                    .data
                    .get("outcome")
                    .cloned()
                    .unwrap_or_else(|| "ok".to_string());
                let edits = e
                    .data
                    .get("edits_json")
                    .map(|s| edits_from_json(s))
                    .unwrap_or_default();
                let slot = out
                    .iter()
                    .rposition(|a| !call_id.is_empty() && a.call_id == call_id && a.outcome.is_empty())
                    .or_else(|| {
                        out.iter()
                            .rposition(|a| a.tool == tool && a.outcome.is_empty())
                    });
                match slot {
                    Some(i) => {
                        let a = &mut out[i];
                        a.outcome = outcome;
                        a.detail = e.message.clone();
                        a.edits = edits;
                    }
                    None => out.push(ToolActivity {
                        call_id,
                        tool,
                        brief: e.message.clone(),
                        outcome,
                        detail: e.message.clone(),
                        edits,
                    }),
                }
            }
            _ => {}
        }
    }
    out
}

/// Verification evidence recorded in `events`, or None when the loop
/// recorded none. A `Verified: ... passed` summary line (direct path)
/// is honoured only when it says passed; "NOT RUN" never becomes pass.
pub fn verify_from_events(events: &[Event], summary: &str) -> Option<(String, bool)> {
    for e in events {
        if e.kind == EventKind::EvidenceRecorded {
            return Some((e.message.clone(), true));
        }
    }
    for line in summary.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("Verified:") {
            let rest = rest.trim().trim_end_matches('.').trim();
            let lower = rest.to_ascii_lowercase();
            if lower.contains("not run") {
                return None;
            }
            if lower.contains("passed") {
                return Some((format!("Verified: {rest}"), true));
            }
            return Some((format!("Verified: {rest}"), false));
        }
    }
    None
}

/// Combined edits for a turn's events (aggregated per path).
pub fn edits_from_events(events: &[Event]) -> Vec<FileEdit> {
    let mut all = Vec::new();
    for a in build_activities(events) {
        all.extend(a.edits);
    }
    aggregate_edits(&all)
}

/// Human labels for tool calls in the Codex transcript idiom, built
/// strictly from real call data (tool name + brief/target + edits).
pub fn tool_edit_title(tool: &str, edits: &[FileEdit]) -> String {
    if edits.len() == 1 {
        let e = &edits[0];
        let verb = if e.created {
            "Created"
        } else if e.deleted {
            "Deleted"
        } else {
            "Edited"
        };
        format!("{} {} (+{} -{})", verb, e.path, e.adds, e.dels)
    } else if edits.len() > 1 {
        let adds: usize = edits.iter().map(|e| e.adds).sum();
        let dels: usize = edits.iter().map(|e| e.dels).sum();
        format!("Edited {} files (+{} -{})", edits.len(), adds, dels)
    } else {
        let _ = tool;
        String::new()
    }
}

/// Codex-like one-line tool description for non-edit tools.
pub fn tool_action_label(tool: &str, brief: &str) -> String {
    let raw = brief.trim();
    // Briefs are emitted as `key=value` (path=/pattern=/command=/...).
    let value = raw
        .split_once('=')
        .map(|(_, v)| v.trim().to_string())
        .unwrap_or_else(|| raw.to_string());
    match tool {
        "read_file" => format!("Read {}", if value.is_empty() { "(file)" } else { &value }),
        "list_files" => {
            if value.is_empty() {
                "Listed files".to_string()
            } else {
                format!("Listed {}", value)
            }
        }
        "grep" => format!("Searched {}", if value.is_empty() { "(pattern)" } else { &value }),
        "stat_file" => format!("Inspected {}", if value.is_empty() { "(path)" } else { &value }),
        "run_shell" => format!("Ran {}", if value.is_empty() { "(command)" } else { &value }),
        "web_search" => format!("Searched web for {}", if value.is_empty() { "(query)" } else { &value }),
        "web_fetch" => format!("Fetched {}", if value.is_empty() { "(url)" } else { &value }),
        "spawn_swarm" => format!("Spawned workers {}", value),
        "git" => format!("Git {}", if value.is_empty() { "status" } else { &value }),
        "browser" => format!("Browser {}", value),
        "apply_patch" | "edit_file" | "write_file" | "append_file" => {
            format!("Edited {}", if value.is_empty() { "(files)" } else { &value })
        }
        other => {
            if value.is_empty() {
                other.to_string()
            } else {
                format!("{} {}", other, value)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Event;

    #[test]
    fn diff_exact_counts_and_preview() {
        let before = "line1\nline2\nline3\n";
        let after = "line1\nline2 changed\nextra\nline3\n";
        let e = compute_edit("a.txt", Some(before), Some(after), MAX_DIFF_LINES).unwrap();
        assert_eq!(e.adds, 2, "{e:?}");
        assert_eq!(e.dels, 1, "{e:?}");
        assert!(!e.created && !e.deleted);
        let kinds: Vec<char> = e.diff.iter().map(|l| l.kind).collect();
        assert!(kinds.contains(&'-') && kinds.contains(&'+'), "{e:?}");
        assert!(e.diff.iter().any(|l| l.kind == '-' && l.text == "line2"));
        assert!(e.diff.iter().any(|l| l.kind == '+' && l.text == "extra"));
    }

    #[test]
    fn created_deleted_and_unchanged() {
        let c = compute_edit("new.txt", None, Some("a\nb\n"), 40).unwrap();
        assert!(c.created && !c.deleted);
        assert_eq!((c.adds, c.dels), (2, 0));
        let d = compute_edit("gone.txt", Some("a\nb\n"), None, 40).unwrap();
        assert!(d.deleted && !d.created);
        assert_eq!((d.adds, d.dels), (0, 2));
        assert!(compute_edit("same.txt", Some("a\n"), Some("a\n"), 40).is_none());
    }

    #[test]
    fn huge_rewrite_preview_is_bounded_with_exact_counts() {
        let before: String = (0..500).map(|i| format!("old{i}\n")).collect();
        let after: String = (0..500).map(|i| format!("new{i}\n")).collect();
        let e = compute_edit("big.txt", Some(&before), Some(&after), 10).unwrap();
        assert_eq!(e.adds, 500);
        assert_eq!(e.dels, 500);
        assert!(e.truncated);
        assert!(e.diff.len() <= 10, "{}", e.diff.len());
    }

    #[test]
    fn edits_json_roundtrip() {
        let e = FileEdit {
            path: "src/a.rs".into(),
            adds: 2,
            dels: 1,
            created: false,
            deleted: false,
            diff: vec![
                DiffLine { kind: '-', text: "old".into() },
                DiffLine { kind: '+', text: "new".into() },
                DiffLine { kind: '+', text: "more".into() },
            ],
            truncated: false,
        };
        let js = edits_to_json(&[e.clone()]);
        let back = edits_from_json(&js);
        assert_eq!(back, vec![e]);
        assert!(edits_from_json("not json").is_empty());
    }

    #[test]
    fn aggregate_merges_same_path() {
        let mk = |adds, dels| FileEdit {
            path: "a.rs".into(),
            adds,
            dels,
            created: false,
            deleted: false,
            diff: vec![DiffLine { kind: '+', text: "x".into() }],
            truncated: false,
        };
        let agg = aggregate_edits(&[mk(2, 1), mk(3, 4), FileEdit { path: "b.rs".into(), ..mk(1, 0) }]);
        assert_eq!(agg.len(), 2);
        assert_eq!((agg[0].adds, agg[0].dels), (5, 5));
        assert_eq!(agg[0].diff.len(), 2);
    }

    fn ev(kind: EventKind, msg: &str, tool: &str, outcome: &str, id: &str, edits: &str) -> Event {
        let mut e = Event::new(1, 1, kind, "test", msg);
        e.data.insert("tool".into(), tool.into());
        e.data.insert("call_id".into(), id.into());
        if !outcome.is_empty() {
            e.data.insert("outcome".into(), outcome.into());
        }
        if !edits.is_empty() {
            e.data.insert("edits_json".into(), edits.into());
        }
        e
    }

    #[test]
    fn activities_and_verify_from_events() {
        let edit = FileEdit {
            path: "a.txt".into(),
            adds: 1,
            dels: 1,
            created: false,
            deleted: false,
            diff: vec![
                DiffLine { kind: '-', text: "old".into() },
                DiffLine { kind: '+', text: "new".into() },
            ],
            truncated: false,
        };
        let js = edits_to_json(&[edit]);
        let events = vec![
            ev(EventKind::ToolRequested, "path=a.txt", "edit_file", "", "c1", ""),
            ev(EventKind::ToolCompleted, "ok edited", "edit_file", "ok", "c1", &js),
            ev(EventKind::ToolRequested, "path=b.txt", "read_file", "", "c2", ""),
            ev(EventKind::ToolCompleted, "ERROR missing", "read_file", "error", "c2", ""),
            ev(EventKind::EvidenceRecorded, "cargo test", "verify", "", "v", ""),
        ];
        let acts = build_activities(&events);
        assert_eq!(acts.len(), 2);
        assert_eq!(acts[0].outcome, "ok");
        assert_eq!(acts[0].edits.len(), 1);
        assert_eq!(acts[1].outcome, "error");
        let edits = edits_from_events(&events);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].path, "a.txt");
        assert_eq!(verify_from_events(&events, "done"), Some(("cargo test".into(), true)));
        assert_eq!(verify_from_events(&[], "done\nVerified: cargo test passed.").map(|x| x.1), Some(true));
        assert_eq!(verify_from_events(&[], "Verified: NOT RUN - no consent.".into()), None);
    }

    #[test]
    fn labels_follow_real_data() {
        assert_eq!(tool_action_label("run_shell", "command=cargo test"), "Ran cargo test");
        assert_eq!(tool_action_label("read_file", "path=src/a.rs"), "Read src/a.rs");
        let e = FileEdit {
            path: "src/a.rs".into(),
            adds: 3,
            dels: 1,
            created: false,
            deleted: false,
            diff: vec![],
            truncated: false,
        };
        assert_eq!(tool_edit_title("edit_file", &[e.clone()]), "Edited src/a.rs (+3 -1)");
        assert_eq!(
            tool_edit_title("apply_patch", &[e, FileEdit { path: "b.rs".into(), adds: 1, dels: 0, created: true, deleted: false, diff: vec![], truncated: false }]),
            "Edited 2 files (+4 -1)"
        );
    }

    #[test]
    fn snapshot_and_finalize_on_tmp_workspace() {
        let dir = std::env::temp_dir().join(format!("ab-timeline-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
        let call = ToolCall {
            id: "c1".into(),
            name: "edit_file".into(),
            arguments: r#"{"path":"a.txt","find":"two","replace":"three"}"#.into(),
        };
        let before = snapshot_before(&dir, &call);
        std::fs::write(dir.join("a.txt"), "one\nthree\n").unwrap();
        let edits = finalize_edits(&dir, &before);
        assert_eq!(edits.len(), 1);
        assert_eq!((edits[0].adds, edits[0].dels), (1, 1));
        assert!(edits[0].diff.iter().any(|l| l.kind == '+' && l.text == "three"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
