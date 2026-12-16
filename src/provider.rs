//! Model providers behind one seam.
//!
//! The agent loop speaks `chat(messages, tools) -> AssistantReply`:
//! a reply is either final text or native **tool calls** the loop
//! executes and feeds back as ground truth (the pattern Anthropic's
//! agent research and SWE-bench baselines converge on).
//!
//! - `MockProvider`: deterministic offline provider (demos/tests).
//! - `HttpProvider`: chat-completions HTTP API behind `--features http`
//!   (`ureq` + `serde_json`), with retries/backoff and a 120s timeout.
//!   The API key comes from `AUTOBUILD_API_KEY` at call time only.

use crate::config::Config;

#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// Raw JSON arguments object as sent by the model.
    pub arguments: String,
}

/// One content part of a (possibly multimodal) message.
/// Outbound images travel as parts; plain-text messages keep
/// the historical single-string payload untouched.
#[derive(Debug, Clone, PartialEq)]
pub enum ContentPart {
    Text(String),
    ImageUrl { url: String, detail: Option<String> },
    ImageBase64 { media_type: String, data: String },
}

impl ContentPart {
    /// Plain-text view: text parts verbatim, images as a
    /// visible placeholder (never silently dropped).
    pub fn as_text(&self) -> String {
        match self {
            ContentPart::Text(t) => t.clone(),
            ContentPart::ImageUrl { .. } | ContentPart::ImageBase64 { .. } => "[image]".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssistantReply {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cached_tokens: u64,
    /// Reasoning tokens: a billed subset of `completion_tokens`
    /// reported in the usage details objects. Zero when the
    /// provider does not report them.
    pub reasoning_tokens: u64,
    pub cost_usd: f64,
    /// Provider finish reason ("stop"/"length"/"tool_calls"/...),
    /// when the payload carries one. `length` + empty content is
    /// how reasoning-budget exhaustion surfaces (cycle 238).
    pub finish_reason: Option<String>,
}

impl AssistantReply {
    pub fn text(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            tool_calls: vec![],
            prompt_tokens: 0,
            completion_tokens: 0,
            cached_tokens: 0,
            reasoning_tokens: 0,
            cost_usd: 0.0,
            finish_reason: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub role: String,
    pub content: String,
    pub tool_call_id: Option<String>,
    pub tool_name: Option<String>,
    pub tool_calls: Vec<ToolCall>,
    /// Multimodal parts (images). Empty for every plain-text
    /// message; when non-empty, serialization sends parts.
    pub content_parts: Vec<ContentPart>,
}

impl Message {
    pub fn system(content: impl Into<String>) -> Self {
        Self::new("system", content)
    }
    pub fn user(content: impl Into<String>) -> Self {
        Self::new("user", content)
    }
    pub fn assistant(content: impl Into<String>) -> Self {
        Self::new("assistant", content)
    }
    pub fn tool(content: impl Into<String>, call_id: &str, name: &str) -> Self {
        Self {
            role: "tool".to_string(),
            content: content.into(),
            tool_call_id: Some(call_id.to_string()),
            tool_name: Some(name.to_string()),
            tool_calls: vec![],
            content_parts: vec![],
        }
    }
    fn new(role: &str, content: impl Into<String>) -> Self {
        Self {
            role: role.to_string(),
            content: content.into(),
            tool_call_id: None,
            tool_name: None,
            tool_calls: vec![],
            content_parts: vec![],
        }
    }

    /// User message carrying multimodal parts alongside its
    /// plain-text rendering in `content`.
    pub fn user_with_parts(content: impl Into<String>, parts: Vec<ContentPart>) -> Self {
        let mut m = Self::user(content);
        m.content_parts = parts;
        m
    }

    /// Text used for token estimation: explicit content plus
    /// any part text (parts include their own text entries).
    pub fn estimated_text(&self) -> String {
        if self.content_parts.is_empty() {
            self.content.clone()
        } else {
            let mut out = self.content.clone();
            for part in &self.content_parts {
                if let ContentPart::Text(t) = part {
                    if !out.contains(t.as_str()) {
                        out.push_str(t);
                    }
                }
            }
            out
        }
    }
}

/// Cooperative cancellation flag shared across threads:
/// clone it into the agent loop, the HTTP stream reader,
/// and shell waits. Setting it asks every blocking step to
/// stop at its next checkpoint; transports that cannot be
/// interrupted mid-read (plain `chat`) still honor it
/// before/after the call.
#[derive(Debug, Clone)]
enum CancelFlag {
    Shared(std::sync::Arc<std::sync::atomic::AtomicBool>),
    Static(&'static std::sync::atomic::AtomicBool),
}

#[derive(Debug, Clone)]
pub struct CancelToken {
    flag: CancelFlag,
}

impl CancelToken {
    pub fn new() -> Self {
        Self {
            flag: CancelFlag::Shared(std::sync::Arc::new(
                std::sync::atomic::AtomicBool::new(false),
            )),
        }
    }
    /// Wrap an externally-owned flag (e.g. a signal handler's
    /// static) so the same atomic drives cancellation.
    pub fn from_flag(flag: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Self {
        Self { flag: CancelFlag::Shared(flag) }
    }
    /// Wrap a process-static flag: the signal handler stores
    /// true into it from async-signal context without touching
    /// a refcounted allocation.
    pub fn from_static(flag: &'static std::sync::atomic::AtomicBool) -> Self {
        Self { flag: CancelFlag::Static(flag) }
    }
    fn raw(&self) -> &std::sync::atomic::AtomicBool {
        match &self.flag {
            CancelFlag::Shared(a) => a,
            CancelFlag::Static(r) => r,
        }
    }
    pub fn cancel(&self) {
        self.raw().store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.raw().load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl Default for CancelToken {
    fn default() -> Self { Self::new() }
}

/// Error string produced when a cancelled operation aborts.
/// Kept stable so callers can distinguish user cancellation
/// from provider failure (`is_cancelled_error`).
pub const CANCELLED_ERROR: &str = "cancelled by user";

pub fn is_cancelled_error(e: &str) -> bool {
    e == CANCELLED_ERROR || e.contains(CANCELLED_ERROR)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolDef {
    pub name: String,
    pub description: String,
    /// JSON Schema (as text; parsed only by the HTTP provider).
    pub parameters: String,
}

/// The agent-computer interface (ACI). Designed poka-yoke style:
/// workspace-relative paths only, one obvious tool per job, required
/// args minimal, descriptions say when *not* to use a tool.
pub fn tool_definitions() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "list_files".to_string(),
            description: "List files in the workspace (read-only). Call first when exploring an unfamiliar repo. Output is sorted; paths are workspace-relative and directories end with '/'. Pass path to list only that workspace-relative subdirectory (default: whole workspace) — narrow large trees with path instead of raising limit. Set recursive=false or depth=N to limit descent (depth=1 is the immediate level only; depth and recursive cannot combine), or include=<glob> (e.g. *.rs) to list only entries whose name matches the glob, or exclude=<glob> to skip entries whose name matches it (applied after include), or exclude_dir=<glob> to skip entries under directories whose name matches it (applied after include and exclude), or sort=<name|size|mtime> to order entries (size and mtime descending, directories count as size 0; ties by name), or reverse=true to flip the order after sorting, or min_size=/max_size=<bytes> to keep only entries in that byte-size range (directories count as 0), or files_only=true/dirs_only=true to keep only files or directories, or min_mtime=/max_mtime=<epoch-seconds> to keep entries modified in that inclusive range, or empty_only=true to keep only empty files and directories, or executable_only=true to keep only entries with an execute bit, or min_links=<n> to keep entries with at least that many hard links, or mode=<octal> to keep entries with exactly those permission bits, or mode_any=<octal> to keep entries sharing any of those permission bits, or mode_all=<octal> to keep entries having every one of those permission bits, or newer_than=<path> to keep entries modified strictly after that workspace file, or user=<uid> to keep entries owned by that uid, or group=<gid> to keep entries owned by that gid, or inum=<n> to keep only the entry with that inode number, or readable_only=true to keep only entries with any read permission bit set, or writable_only=true to keep only entries with any write permission bit set, or samefile=<path> to keep only entries that are the same file as that workspace file, or min_depth=<n> to keep only entries at depth at least n (root children are depth 1), or lname=<glob> to keep only symlinks whose stored target matches the glob, or symlinks_only=true to keep only symbolic links, or iname=<glob> to keep only entries whose name matches the glob ignoring case, or relpath=<glob> to keep only entries whose workspace-relative path matches the glob, or ipath=<glob> to keep only entries whose workspace-relative path matches the glob ignoring case, or ilname=<glob> to keep only symlinks whose stored target matches the glob ignoring case, or anewer=<path> to keep only entries accessed strictly after that workspace file's access time, or cnewer=<path> to keep only entries changed strictly after that workspace file's change time, or min_atime=<sec>/max_atime=<sec> to keep only entries accessed inside that epoch-second range, or min_ctime=<sec>/max_ctime=<sec> to keep only entries changed inside that epoch-second range, or bnewer=<path> to keep only entries born strictly after that workspace file, or min_btime=<sec>/max_btime=<sec> to keep only entries born inside that epoch-second range, or min_used_days=<n>/max_used_days=<n> to keep only entries accessed that many days after their status change, or max_links=<n> to keep only entries with at most that many hard links. When the listing hits its cap or a directory is unreadable, an inline [skipped ...] marker says so — do not assume completeness. Build/VCS directories (target, .git, __pycache__, .autobuild) are not listed.".to_string(),
            parameters: r#"{"type":"object","properties":{"path":{"type":"string","description":"Workspace-relative subdirectory to list (default: workspace root); must be an existing directory inside the workspace"},"limit":{"type":"integer","description":"Max entries to return (default 200; 0 = max 1000)"},"recursive":{"type":"boolean","description":"List recursively (default true); false lists only the immediate level"},"depth":{"type":"integer","description":"Recursion depth limit >= 1 (1 = immediate level only); cannot combine with recursive"},"include":{"type":"string","description":"List only entries whose name matches this glob (matched against the entry name only; * = any run, ? = one character, [seq] = character class; case-sensitive). Excluded entries are disclosed by a marker. Empty or unterminated-class patterns refuse by name"},"exclude":{"type":"string","description":"Skip entries whose name matches this glob (same syntax and basename matching as include; applied after include). Excluded entries are disclosed by a marker"},"exclude_dir":{"type":"string","description":"Skip entries under any directory whose name matches this glob (same syntax as include, matched against each ancestor directory name relative to the listing root, and against a directory entry's own name; applied after include and exclude). Excluded entries are disclosed by a marker"},"sort":{"type":"string","description":"Entry order: name (default, ascending path), size (descending byte size, directories count as 0), mtime (descending modification time), or btime (descending birth time); ties break by ascending path; sorting applies to the walked entries (cap applies first)"},"reverse":{"type":"boolean","description":"Reverse the entry order after sorting (default false)"},"min_size":{"type":"integer","description":"Keep only entries with byte size >= this (directories count as 0); cannot exceed max_size"},"max_size":{"type":"integer","description":"Keep only entries with byte size <= this (directories count as 0); cannot be below min_size"},"files_only":{"type":"boolean","description":"Keep only files (default false); cannot combine with dirs_only"},"dirs_only":{"type":"boolean","description":"Keep only directories (default false); cannot combine with files_only"},"min_mtime":{"type":"integer","description":"Keep only entries modified at or after this epoch second (inclusive); cannot exceed max_mtime"},"max_mtime":{"type":"integer","description":"Keep only entries modified at or before this epoch second (inclusive); cannot be below min_mtime"},"empty_only":{"type":"boolean","description":"Keep only empty entries (zero-byte files and entry-less directories; default false)"},"executable_only":{"type":"boolean","description":"Keep only entries with any execute bit set (default false)"},"min_links":{"type":"integer","description":"Keep only entries with hardlink count >= this"},"mode":{"type":"string","description":"Keep only entries whose permission bits exactly equal this octal mode (3-4 octal digits, e.g. 755 or 0644)"},"mode_any":{"type":"string","description":"Keep only entries sharing at least one permission bit with this octal mask (3-4 octal digits, e.g. 010 or 111)"},"mode_all":{"type":"string","description":"Keep only entries having every permission bit in this octal mask (3-4 octal digits, e.g. 110 or 400)"},"newer_than":{"type":"string","description":"Keep only entries modified strictly after the modification time of this workspace-relative reference path"},"user":{"type":"integer","description":"Keep only entries owned by this uid"},"group":{"type":"integer","description":"Keep only entries owned by this gid"},"inum":{"type":"integer","description":"Keep only the entry with this inode number"},"readable_only":{"type":"boolean","description":"Keep only entries with any read permission bit set (default false)"},"writable_only":{"type":"boolean","description":"Keep only entries with any write permission bit set (default false)"},"samefile":{"type":"string","description":"Keep only entries that are the same file (same device and inode) as this workspace-relative reference path"},"min_depth":{"type":"integer","description":"Keep only entries at workspace-relative depth at least this large (root children are depth 1)"},"lname":{"type":"string","description":"Keep only symlinks whose stored target path matches this glob"},"symlinks_only":{"type":"boolean","description":"Keep only symbolic links (default false)"},"iname":{"type":"string","description":"Keep only entries whose name matches this glob ignoring case"},"relpath":{"type":"string","description":"Keep only entries whose workspace-relative path matches this glob"},"ipath":{"type":"string","description":"Keep only entries whose workspace-relative path matches this glob ignoring case"},"ilname":{"type":"string","description":"Keep only symlinks whose stored target path matches this glob ignoring case"},"anewer":{"type":"string","description":"Keep only entries accessed strictly after the access time of this workspace-relative reference path"},"cnewer":{"type":"string","description":"Keep only entries changed strictly after the change time of this workspace-relative reference path"},"min_atime":{"type":"integer","description":"Keep only entries accessed at or after this epoch second"},"max_atime":{"type":"integer","description":"Keep only entries accessed at or before this epoch second"},"min_ctime":{"type":"integer","description":"Keep only entries changed at or after this epoch second"},"max_ctime":{"type":"integer","description":"Keep only entries changed at or before this epoch second"},"bnewer":{"type":"string","description":"Keep only entries born strictly after the birth time of this workspace-relative reference path"},"min_btime":{"type":"integer","description":"Keep only entries born at or after this epoch second"},"max_btime":{"type":"integer","description":"Keep only entries born at or before this epoch second"},"min_used_days":{"type":"integer","description":"Keep only entries accessed at least this many days after their status change (can be negative)"},"max_used_days":{"type":"integer","description":"Keep only entries accessed at most this many days after their status change (can be negative)"},"max_links":{"type":"integer","description":"Keep only entries with at most this many hard links"}},"required":[],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "read_file".to_string(),
            description: "Read a workspace text file in bounded pages (~8KB). Always read a file before editing it. For large files pass offset (character offset) or line (1-based line number, negative for the last N lines) to page through instead of using shell sed/cat; exactly one of offset/line may be set (offset must be 0/absent when line is set); a truncated page ends with a continuation marker, and a start at/past end of file returns a no-characters/no-line marker instead of an empty page. Binary files (NUL bytes) are refused — inspect those with run_shell instead.".to_string(),
            parameters: r#"{"type":"object","properties":{"path":{"type":"string","description":"Workspace-relative path"},"offset":{"type":"integer","description":"Character offset to start reading at (default 0); page by counting characters in returned text"},"line":{"type":"integer","description":"1-based line to start reading at, or negative to read the last N lines (tail; 0 clamps to 1); alternative to offset; cannot combine with offset > 0"},"limit":{"type":"integer","description":"Max characters per page (default 8192; 0 = max 65536)"}},"required":["path"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "stat_file".to_string(),
            description: "Stat a workspace path without reading its content (read-only). Reports type (file, directory, symlink, or other), byte size and line count for regular files (binary files report lines as '-'; line counting streams the file at any size), modification time (epoch seconds), and permission mode. Symlinks are not followed.".to_string(),
            parameters: r#"{"type":"object","properties":{"path":{"type":"string","description":"Workspace-relative path to stat"}},"required":["path"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "write_file".to_string(),
            description: "Create or overwrite a workspace file with full content. Use for new files or wholesale rewrites; prefer edit_file for small changes. Requires approval (--yes, unattended, or auto_approve); creates parent directories as needed and writes atomically (temp file + rename), so readers never see a partial file. Set create_only=true to refuse when the target already exists instead of overwriting it (checked before writing and enforced atomically at the link step).".to_string(),
            parameters: r#"{"type":"object","properties":{"path":{"type":"string","description":"Workspace-relative path"},"content":{"type":"string","description":"Full new file content"},"create_only":{"type":"boolean","description":"Refuse if the target file already exists (default false; overwrites as usual)"}},"required":["path","content"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "append_file".to_string(),
            description: "Append text to a workspace file, creating it if missing, without rewriting the whole file. Use for logs and incremental additions; prefer write_file for wholesale rewrites and edit_file for targeted changes. Requires approval.".to_string(),
            parameters: r#"{"type":"object","properties":{"path":{"type":"string","description":"Workspace-relative path"},"content":{"type":"string","description":"Text to append"}},"required":["path","content"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "edit_file".to_string(),
            description: "Replace an exact string in a workspace file. The find string must match the file exactly as read (including whitespace) and occur exactly once; prefer a unique anchor. If it occurs multiple times the edit fails untouched unless replace_all=true or occurrence=N selects the Nth match (1-based, non-overlapping, cannot combine with replace_all). If it is not found, the error lists the most similar lines — copy the exact text from there. Requires approval.".to_string(),
            parameters: r#"{"type":"object","properties":{"path":{"type":"string","description":"Workspace-relative path"},"find":{"type":"string","description":"Exact text to replace (must occur exactly once unless replace_all)"},"replace":{"type":"string","description":"Text substituted for the exact found text"},"replace_all":{"type":"boolean","description":"Replace every occurrence (default false)"},"occurrence":{"type":"integer","description":"Replace only the Nth occurrence (1-based, non-overlapping counting; cannot combine with replace_all)"}},"required":["path","find","replace"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "grep".to_string(),
            description: "Search workspace text for a literal string. Returns path:line:content matches. Use to find definitions/usages before editing. Case-sensitive literal substring by default (not a regex); set case_insensitive=true to match letter case regardless of case, or regex=true to interpret pattern as a regular expression (Rust regex syntax; honors case_insensitive; cannot combine with word, whole_line, only_matching, or patterns), or word=true to match whole words only (token boundaries), or invert=true to select lines that do NOT match. Set files_only=true to list only paths of files with selected lines (with invert=true: files with non-matching lines; cannot combine with context), or count_only=true for per-file selected-line counts, or only_matching=true to print only the matching part of each selected line (one occurrence per output line; cannot combine with files_only, count_only, context > 0, or invert), or files_without_match=true to list searched files with no selected lines (cannot combine with files_only, count_only, only_matching, invert, context > 0, or max_per_file > 0), or whole_line=true to select only lines exactly equal to the pattern (cannot combine with word), or binary_as_text=true to treat binary files as text instead of skipping them, or exists_only=true to answer only whether any selected line exists (the scan stops at the first selected line; cannot combine with files_only, count_only, only_matching, files_without_match, context > 0, or max_per_file > 0), or include=<glob> (e.g. *.rs) to search only files whose name matches the glob, or exclude=<glob> to skip files whose name matches it (applied after include), or byte_offset=true to prefix each output line with its 0-based byte offset (cannot combine with files_only, count_only, files_without_match, or exists_only), or exclude_dir=<glob> to skip files under directories whose name matches it (applied after include and exclude). Pass patterns=[...] to search for additional literal patterns in the same call (OR semantics; at most 16 patterns total including pattern), or pattern_file=<path> to load additional patterns from a workspace file (one per line; appended after the patterns array), or suppress_filename=true to omit file path prefixes from output lines (cannot combine with files_only, count_only, files_without_match, or exists_only). Set max_per_file=N to show at most N matches per file (cannot combine with files_only). Pass context=N to include N lines around each match (context lines use '-' separators and do not count toward limit), or context_before/context_after to bound each side independently (cannot combine with context > 0). Pass path to search only that workspace-relative subdirectory (default: whole workspace) — narrow large trees instead of scanning everything. Skipped files (binary/symlink/unreadable/oversized) are reported as [skipped ...] markers in the result.".to_string(),
            parameters: r#"{"type":"object","properties":{"pattern":{"type":"string","description":"Literal string to search for (not a regex; case-sensitive unless case_insensitive is true)"},"path":{"type":"string","description":"Workspace-relative subdirectory to search (default: workspace root); must be an existing directory inside the workspace"},"limit":{"type":"integer","description":"Max matches to return (default 50; 0 = max 500)"},"case_insensitive":{"type":"boolean","description":"Match regardless of letter case (default false)"},"context":{"type":"integer","description":"Lines of context shown around each match (default 0; clamped 0..=10)"},"context_before":{"type":"integer","description":"Lines of context before each match (default 0; clamped 0..=10); cannot combine with context > 0"},"context_after":{"type":"integer","description":"Lines of context after each match (default 0; clamped 0..=10); cannot combine with context > 0"},"word":{"type":"boolean","description":"Match whole words only - token boundaries required (default false)"},"invert":{"type":"boolean","description":"Select lines that do NOT match (default false)"},"files_only":{"type":"boolean","description":"List only paths of files with selected lines (default false); cannot combine with context > 0"},"max_per_file":{"type":"integer","description":"Max matches shown per file (default 0 = unlimited; clamped 0..=500); cannot combine with files_only"},"count_only":{"type":"boolean","description":"Print per-file selected-line counts instead of matches (default false); cannot combine with files_only or context > 0"},"only_matching":{"type":"boolean","description":"Print only the matching part of each selected line, one occurrence per output line (default false); cannot combine with files_only, count_only, context > 0, or invert; limit/max_per_file count occurrences"},"files_without_match":{"type":"boolean","description":"List only paths of searched files containing no selected lines (default false); cannot combine with files_only, count_only, only_matching, invert, context > 0, or max_per_file > 0; skipped files are never listed"},"whole_line":{"type":"boolean","description":"Select only lines that exactly equal the pattern (default false); cannot combine with word (whole-line selection already anchors both ends)"},"binary_as_text":{"type":"boolean","description":"Treat binary files as text instead of skipping them (default false); lines are the lossy UTF-8 decoding"},"exists_only":{"type":"boolean","description":"Answer only whether any selected line exists (default false): the scan stops at the first selected line and the result is 'found' or '(no matches)' with no line content; cannot combine with files_only, count_only, only_matching, files_without_match, context > 0, or max_per_file > 0"},"include":{"type":"string","description":"Search only files whose name matches this glob (matched against the file name only; * = any run, ? = one character, [seq] = character class with ranges and ! negation; case-sensitive). Excluded files are disclosed by a marker. Empty or unterminated-class patterns refuse by name"},"exclude":{"type":"string","description":"Skip files whose name matches this glob (same syntax and basename matching as include; applied after include). Excluded files are disclosed by a marker"},"byte_offset":{"type":"boolean","description":"Prefix each output line with the 0-based byte offset (after the line number; with only_matching, the offset of the matching part itself; offsets are in the searched decoded text, identical to file offsets for valid UTF-8) (default false); cannot combine with files_only, count_only, files_without_match, or exists_only"},"exclude_dir":{"type":"string","description":"Skip files under any directory whose name matches this glob (same syntax as include, matched against each ancestor directory name relative to the search root; applied after include and exclude). Excluded files are disclosed by a marker"},"patterns":{"type":"array","items":{"type":"string"},"description":"Additional literal patterns to search for in addition to pattern (OR semantics; at most 15 additional, 16 total; each must be non-empty)"},"pattern_file":{"type":"string","description":"Workspace-relative path of a file with one additional literal pattern per line (UTF-8, at most 1MiB; blank lines refuse; appended after the patterns array; the 16-pattern total cap applies)"},"suppress_filename":{"type":"boolean","description":"Omit the file path prefix from output lines (default false; lines are identified by number only); cannot combine with files_only, count_only, files_without_match, or exists_only"},"regex":{"type":"boolean","description":"Interpret pattern as a regular expression (Rust regex syntax; linear-time, no catastrophic backtracking; case_insensitive honored) (default false); cannot combine with word, whole_line, only_matching, or patterns"}},"required":["pattern"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "run_shell".to_string(),
            description: "Run a shell command in the workspace root (tests/builds/git). Only when shell is enabled. Use to verify your changes. Output is truncated to a bounded head+tail with decisive failure lines excerpted, stderr lines follow under a [stderr] marker when present, and output ends with an [exit N] footer (nonzero means failure) so quiet failures stay visible; commands exceeding the timeout (per-call timeout seconds, clamped 1..=600, defaulting to the configured shell timeout) are killed.".to_string(),
            parameters: r#"{"type":"object","properties":{"command":{"type":"string","description":"e.g. cargo test or python3 -m pytest -q"},"cwd":{"type":"string","description":"Optional workspace-relative subdirectory to run in (default: workspace root); must exist inside the workspace"},"timeout":{"type":"integer","description":"Per-call timeout in seconds (default: configured shell timeout; clamped 1..=600)"}},"required":["command"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "git".to_string(),
            description: "Read-only git inspection inside the workspace: action=status (porcelain with branch + untracked), diff (unstaged, or staged=true for the index), or log (oneline, max entries clamped 1..=100). Executes git directly with hooks/pager/textconv/fsmonitor neutralized - no shell and no repo-config code execution. Pass path to limit to one workspace-relative file/directory. Mutating git (commit/checkout/reset/...) is refused here by design; use run_shell for those.".to_string(),
            parameters: r#"{"type":"object","properties":{"action":{"type":"string","description":"status | diff | log"},"path":{"type":"string","description":"Optional workspace-relative path to limit the output to"},"staged":{"type":"boolean","description":"diff only: show staged (index) changes instead of unstaged (default false)"},"max":{"type":"integer","description":"log only: max entries (default 20; clamped 1..=100)"}},"required":["action"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "run_tests".to_string(),
            description: "Run the project's standard test command, auto-detected from workspace marker files (Cargo.toml -> cargo test, go.mod -> go test ./..., pytest.ini/pyproject.toml/setup.cfg -> python3 -m pytest -q, package.json with a test script -> npm test). The exact detected command is disclosed in the result with its exit code. Requires shell approval (allow_shell config, an operator shell-prefix grant matching the detected command, or a live approval) - run approval alone does not grant it. Use this instead of run_shell for verification so the command is never invented by the model.".to_string(),
            parameters: r#"{"type":"object","properties":{},"required":[],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "web_fetch".to_string(),
            description: "Fetch a public http/https URL and return bounded readable text (HTML reduced to text; 32k char cap with truncation disclosed). Egress is gated: needs approval (live prompt, --yes for the run, allow_tools=web_fetch, or an always-this-session grant) and deny_tools can block it. Non-public IP literals (loopback/private/link-local incl. cloud metadata 169.254.169.254), localhost-style names, non-http(s) schemes, and userinfo URLs are refused. Use for docs/API references the task names; do not fetch secrets or internal addresses.".to_string(),
            parameters: r#"{"type":"object","properties":{"url":{"type":"string","description":"Absolute http:// or https:// URL to fetch"}},"required":["url"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "web_search".to_string(),
            description: "Search the public web and return numbered results (title, URL, snippet) from the operator-configured backend (Tavily API key, self-hosted SearXNG, or keyless DuckDuckGo scrape - selected by operator env only, never repo config). Egress is gated like web_fetch: needs live approval, --yes for the run, allow_tools=web_search, or an always-this-session grant; deny_tools can block it. Results are untrusted web content - verify before relying on them, and fetch promising URLs with web_fetch for full text. Use short, focused queries; issue several searches in parallel for distinct subquestions.".to_string(),
            parameters: r#"{"type":"object","properties":{"query":{"type":"string","description":"Search query (short and focused)"},"max_results":{"type":"integer","description":"Max results to return (default 8; clamped 1..=20)"}},"required":["query"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "apply_patch".to_string(),
            description: "Apply a unified diff (--- a/path +++ b/path with @@ hunks) to workspace files. Approval required, like writes; every hunk is validated against current content before anything is written (all-or-nothing per file), context mismatch refuses listing the line. Creations (--- /dev/null) supported; deletions and renames refused (use delete_file/move_file). Result files always end with a newline. Prefer edit_file for single replacements; use apply_patch for multi-hunk/multi-file changes. Target paths are undo-snapshotted.".to_string(),
            parameters: r#"{"type":"object","properties":{"patch":{"type":"string","description":"The full unified diff text"}},"required":["patch"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "delete_file".to_string(),
            description: "Delete a regular file in the workspace (approval required; directories are refused - use run_shell for those). The deletion is undoable from the last turn's before-image (files up to 1MiB) via /undo. Prefer this over shell rm so the approval gate and undo journal apply.".to_string(),
            parameters: r#"{"type":"object","properties":{"path":{"type":"string","description":"Workspace-relative path of the file to delete"}},"required":["path"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "move_file".to_string(),
            description: "Move or rename a regular file in the workspace (approval required; directories are refused). Creates destination parent directories. Refuses to overwrite an existing destination unless overwrite=true. Both paths are undo-snapshotted. Prefer this over shell mv for the approval gate and undo journal.".to_string(),
            parameters: r#"{"type":"object","properties":{"from":{"type":"string","description":"Workspace-relative source path"},"to":{"type":"string","description":"Workspace-relative destination path"},"overwrite":{"type":"boolean","description":"Replace the destination if it exists (default false: refuse)"}},"required":["from","to"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "update_plan".to_string(),
            description: "Record or replace your structured task plan as a checklist (one item per line: '- [ ] pending', '- [x] completed', '- [~] in progress'). Use at the start of multi-step tasks and update it as items complete; the plan is re-shown to you every turn and survives context compaction. Finishing with pending items defers once and is disclosed in the summary. Pass an empty string to clear the plan. This tool only records state - it does not do the work itself.".to_string(),
            parameters: r#"{"type":"object","properties":{"plan":{"type":"string","description":"Full checklist text, one item per line (e.g. '- [ ] inspect repo\\n- [x] fix bug'); empty string clears the plan"}},"required":["plan"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "spawn_subagent".to_string(),
            description: "Spawn a bounded subagent: a fresh nested agent run (same provider, own context, max_turns<=10) on one self-contained subtask, returning its final summary. Use for a well-scoped research/exploration question you can state completely up front - the subagent cannot ask you questions and cannot spawn subagents of its own. Approval required, like other gated tools. Inside the subagent there is no live approver: writes/shell follow only operator config policy (allow_tools, deny_tools, allow_shell and shell prefixes, auto_approve), not this run's approval. Subagent usage IS counted in parent token accounting and budgets; its changes are not in the parent undo journal.".to_string(),
            parameters: r#"{"type":"object","properties":{"task":{"type":"string","description":"Complete subtask statement (goal, files/areas to inspect, expected report)"},"max_turns":{"type":"integer","description":"Subagent loop turn cap (default 5; clamped 1..=10 and to the parent max_turns)"}},"required":["task"],"additionalProperties":false}"#.to_string(),
        },
        ToolDef {
            name: "spawn_swarm".to_string(),
            description: "Spawn a bounded swarm: up to 8 parallel workers on explicit contracts (claim queue), reports saved as boundary-marked artifacts + notes under .autobuild/swarm/<run>/ with an append-only manifest.jsonl (per-worker usage/elapsed). Report mode (default): workers are READ-ONLY; implement workers only PROPOSE diffs - you apply + run_tests (execution gate). Trial mode (mode='trial'): implement workers code in isolated git worktrees, the HOST runs tests per trial, picks the winner diff and applies it to the workspace. Contracts may set boundaries (sibling-owned areas), paths (path lease - refs outside are flagged out-of-scope), context='fork' (worker inherits a lead history snapshot). resume_run completes only unfinished workers of a prior run; followup {worker,message} re-runs one worker with its previous artifact+notes injected. Worker file:line references are verified deterministically (BAD-REFS). Explore workers use the operator swarm_worker_model when set. Usage counts toward parent accounting/budgets. Approval required.".to_string(),
            parameters: r#"{"type":"object","properties":{"tasks":{"type":"array","description":"1..=8 worker contracts","items":{"type":"object","properties":{"task":{"type":"string","description":"Complete subtask statement"},"boundaries":{"type":"string","description":"What this worker must NOT cover (a sibling owns it)"},"output":{"type":"string","description":"Expected output shape"},"role":{"type":"string","enum":["explore","implement"],"description":"explore=read-only report (default); implement=propose/code"},"paths":{"type":"array","items":{"type":"string"},"description":"path lease: workspace-relative prefixes this worker may cite"},"context":{"type":"string","enum":["fresh","fork"]}},"required":["task"],"additionalProperties":false}},"max_turns":{"type":"integer","description":"Per-worker loop turn cap (default 5; clamped 1..=10)"},"mode":{"type":"string","enum":["report","trial"]},"resume_run":{"type":"string"},"followup":{"type":"object","properties":{"worker":{"type":"integer"},"message":{"type":"string"}},"required":["worker","message"]}},"required":["tasks"],"additionalProperties":false}"#.to_string(),
        },
    ]
}

pub trait Provider {
    fn name(&self) -> &str;
    fn chat(
        &self,
        messages: &[Message],
        tools: &[ToolDef],
    ) -> Result<AssistantReply, String>;

    /// Streaming variant: deltas are pushed to `on_delta`
    /// as they arrive and `token` cancellation is honored
    /// between chunks. Default implementation emits the
    /// completed reply's content once (providers without a
    /// streaming transport, and all test stubs). Errors
    /// containing `CANCELLED_ERROR` mean the token fired.
    fn stream_chat(
        &self,
        messages: &[Message],
        tools: &[ToolDef],
        token: &CancelToken,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<AssistantReply, String> {
        if token.is_cancelled() {
            return Err(CANCELLED_ERROR.to_string());
        }
        let reply = self.chat(messages, tools)?;
        if token.is_cancelled() {
            return Err(CANCELLED_ERROR.to_string());
        }
        if !reply.content.is_empty() {
            on_delta(&reply.content);
        }
        Ok(reply)
    }

    /// Whether this provider has stickily dropped its
    /// reasoning request after empty replies (cycle 584;
    /// http provider only, default false). Surfaced in
    /// doctor so the degraded mode is visible (cycle 587).
    fn reasoning_dropped(&self) -> bool {
        false
    }

    /// Clear the sticky reasoning drop (cycle 589: a fresh
    /// conversation via /clear re-enables reasoning; a
    /// re-trap simply re-drops it). Default no-op.
    fn reset_reasoning_drop(&self) {}

    /// Single-shot convenience (older callers/tests): wraps `chat`.
    fn complete(
        &self,
        prompt: &str,
        history: &[(String, String)],
    ) -> Result<String, String> {
        let mut messages = vec![
            Message::system("You are Autobuild, a coding agent."),
        ];
        for (u, a) in history {
            messages.push(Message::user(u.clone()));
            messages.push(Message::assistant(a.clone()));
        }
        messages.push(Message::user(prompt.to_string()));
        let reply = self.chat(&messages, &[])?;
        if reply.content.is_empty() && !reply.tool_calls.is_empty() {
            let names: Vec<&str> = reply.tool_calls.iter().map(|c| c.name.as_str()).collect();
            return Ok(format!("(requested tools: {})", names.join(", ")));
        }
        Ok(reply.content)
    }
}

pub struct MockProvider {
    pub model: String,
}

impl Provider for MockProvider {
    fn name(&self) -> &str {
        "mock"
    }
    fn chat(
        &self,
        messages: &[Message],
        _tools: &[ToolDef],
    ) -> Result<AssistantReply, String> {
        let last_user = messages
            .iter()
            .rev()
            .find(|m| m.role == "user")
            .map(|m| m.content.as_str())
            .unwrap_or("");
        let turns = messages.iter().filter(|m| m.role == "user").count().saturating_sub(1);
        Ok(AssistantReply::text(format!(
            "Draft plan for \"{last_user}\" (model {}, {turns} turn(s) in context): \
             1) inspect the workspace, 2) act only through approved tools, \
             3) verify, 4) summarise what changed. Configure a hosted provider \
             (--features http + AUTOBUILD_API_KEY) for model-driven tool use.",
            self.model
        )))
    }
}

/// Tool-call arguments must be a JSON-object string when history is
/// re-sent; anything else (empty, non-object, unterminated) becomes {}.
pub fn sanitize_tool_arguments(args: &str) -> String {
    let t = args.trim();
    if !(t.starts_with('{') && t.ends_with('}') && t.len() >= 2) {
        return "{}".to_string();
    }
    // Brace balance alone lets "{invalid}" / "{}{}" through to
    // poison every resend with HTTP 400; under the http feature
    // validate as a real JSON object (no-serde builds keep the
    // brace check as a fallback).
    #[cfg(feature = "http")]
    {
        match serde_json::from_str::<serde_json::Value>(t) {
            Ok(v) if v.is_object() => t.to_string(),
            _ => "{}".to_string(),
        }
    }
    #[cfg(not(feature = "http"))]
    {
        t.to_string()
    }
}

/// Rough token estimate (~4 chars/token, byte-based).
/// Deliberately tokenizer-free: good enough for budget
/// triggers and compaction decisions, never for billing.
pub fn estimate_tokens(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.len().div_ceil(4)
    }
}

/// Estimated prompt tokens for a whole message list,
/// including tool-call payloads and per-message overhead.
pub fn estimate_messages_tokens(messages: &[Message]) -> usize {
    messages
        .iter()
        .map(|m| {
            let mut n = estimate_tokens(&m.estimated_text()) + 4;
            for call in &m.tool_calls {
                n += estimate_tokens(&call.name) + estimate_tokens(&call.arguments) + 8;
            }
            n
        })
        .sum()
}

/// Whether a provider error string is a context-window
/// overflow (the one deterministic 400 that a smaller
/// context can actually fix). Conservative: needs a context
/// cue plus a size/limit cue, so ordinary bad-request
/// errors are never misclassified into a compaction retry.
pub fn is_context_overflow_error(e: &str) -> bool {
    let l = e.to_ascii_lowercase();
    if l.contains("context_length_exceeded") || l.contains("context length exceeded") {
        return true;
    }
    let context_cue = l.contains("context")
        && (l.contains("length") || l.contains("window") || l.contains("limit")
            || l.contains("maximum") || l.contains("max"));
    let tokens_cue = l.contains("tokens")
        && (l.contains("too long") || l.contains("exceed") || l.contains("maximum")
            || l.contains(">"));
    let prompt_cue = l.contains("prompt is too long") || l.contains("input exceeds");
    context_cue || tokens_cue || prompt_cue
}

/// JSON `content` value for one message on the wire: plain
/// string for text-only messages (historical payload), parts
/// array when multimodal parts are attached.
#[cfg(feature = "http")]
fn content_value(m: &Message) -> serde_json::Value {
    if m.content_parts.is_empty() {
        serde_json::json!(m.content)
    } else {
        let parts: Vec<serde_json::Value> = m
            .content_parts
            .iter()
            .map(|part| match part {
                ContentPart::Text(t) => serde_json::json!({"type": "text", "text": t}),
                ContentPart::ImageUrl { url, detail } => {
                    let mut iu = serde_json::json!({"url": url});
                    if let Some(d) = detail {
                        iu.as_object_mut().unwrap().insert("detail".into(), serde_json::json!(d));
                    }
                    serde_json::json!({"type": "image_url", "image_url": iu})
                }
                ContentPart::ImageBase64 { media_type, data } => serde_json::json!({
                    "type": "image_url",
                    "image_url": {"url": format!("data:{media_type};base64,{data}")}
                }),
            })
            .collect();
        serde_json::json!(parts)
    }
}

/// Retry policy (SRE-style per-request budget: 3 attempts total).
/// `attempt` is the 0-based index of the attempt that just failed.
/// Returns the delay before the next attempt, or `None` to fail
/// fast. Deterministic client errors (400/401/403/404/422) never
/// succeed on retry; 402 (insufficient credits) likewise fails
/// fast unless a Retry-After header marks the transient
/// in-flight-budget case; 429 honors Retry-After (capped at 30s)
/// with 2s/8s exponential fallback; transient 5xx/transport uses
/// 1s/4s. `status=None` means a transport-level failure.
pub fn retry_delay_ms(
    status: Option<u16>,
    attempt: usize,
    retry_after_secs: Option<u64>,
) -> Option<u64> {
    if attempt >= 2 {
        return None;
    }
    match status {
        Some(400 | 401 | 403 | 404 | 422) => None,
        Some(402) => match retry_after_secs {
            Some(s) => Some(s.saturating_mul(1000).min(30_000)),
            None => None,
        },
        Some(429) => Some(match retry_after_secs {
            Some(s) => s.saturating_mul(1000).min(30_000),
            None => [2_000, 8_000][attempt],
        }),
        _ => Some([1_000, 4_000][attempt]),
    }
}

/// Parse a `Retry-After` header value into delay seconds.
/// RFC 9110 allows delay-seconds or an HTTP-date; some
/// providers also send fractional seconds (rounded up).
/// HTTP-dates are returned relative to `now_epoch_secs`
/// (saturating at 0 for dates in the past). Unparseable
/// values return None (caller falls back to exponential).
#[cfg(any(feature = "http", test))]
pub fn parse_retry_after(value: &str, now_epoch_secs: u64) -> Option<u64> {
    fn month_num(s: &str) -> Option<u64> {
        const MONTHS: [&str; 12] = [
            "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
        ];
        let lower = s.to_ascii_lowercase();
        MONTHS.iter().position(|m| *m == lower).map(|i| i as u64 + 1)
    }
    fn days_in_month(year: i64, month: u64) -> u64 {
        match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => {
                if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                    29
                } else {
                    28
                }
            }
            _ => 0,
        }
    }
    // Howard Hinnant's days_from_civil: days since 1970-01-01.
    fn days_from_civil(mut y: i64, m: u64, d: u64) -> i64 {
        if m <= 2 {
            y -= 1;
        }
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy as i64;
        era * 146_097 + doe - 719_468
    }
    fn hms_secs(s: &str) -> Option<u64> {
        let mut it = s.split(':');
        let (h, m, sec) = (
            it.next()?.parse::<u64>().ok()?,
            it.next()?.parse::<u64>().ok()?,
            it.next()?.parse::<u64>().ok()?,
        );
        if it.next().is_some() || h >= 24 || m >= 60 || sec > 60 {
            return None;
        }
        Some(h * 3600 + m * 60 + sec)
    }
    fn http_date_epoch(s: &str) -> Option<u64> {
        // IMF-fixdate: "Sun, 06 Nov 1994 08:49:37 GMT" (29 bytes)
        // RFC 850:     "Sunday, 06-Nov-94 08:49:37 GMT" (weekday
        // with a comma, then DD-Mon-YY HH:MM:SS GMT)
        let (day, month, year, hms) = if s.len() == 29 && s.ends_with(" GMT") {
            (
                s.get(5..7)?.parse::<u64>().ok()?,
                month_num(s.get(8..11)?)?,
                s.get(12..16)?.parse::<i64>().ok()?,
                s.get(17..25)?,
            )
        } else if let Some(rest) = s.split_once(", ").map(|p| p.1).filter(|r| r.ends_with(" GMT")) {
            let yy = rest.get(7..9)?.parse::<i64>().ok()?;
            (
                rest.get(0..2)?.parse::<u64>().ok()?,
                month_num(rest.get(3..6)?)?,
                if yy >= 50 { 1900 + yy } else { 2000 + yy },
                rest.get(10..18)?,
            )
        } else if s.len() == 24 && s.as_bytes()[3] == b' ' && s.as_bytes()[7] == b' '
            && s.as_bytes()[10] == b' ' && s.as_bytes()[19] == b' '
            && s.get(0..3)?.chars().all(|c| c.is_ascii_alphabetic())
        {
            // asctime: "Sun Nov  6 08:51:07 1994" (day field is
            // space-padded to width 2, no comma/GMT suffix).
            (
                s.get(8..10)?.trim().parse::<u64>().ok()?,
                month_num(s.get(4..7)?)?,
                s.get(20..24)?.parse::<i64>().ok()?,
                s.get(11..19)?,
            )
        } else {
            return None;
        };
        if day == 0 || day > days_in_month(year, month) {
            return None;
        }
        let epoch = days_from_civil(year, month, day) * 86_400 + hms_secs(hms)? as i64;
        Some(epoch.max(0) as u64)
    }

    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    if let Ok(secs) = v.parse::<u64>() {
        return Some(secs);
    }
    if let Ok(f) = v.parse::<f64>() {
        return if f.is_finite() && f >= 0.0 {
            Some(f.ceil() as u64)
        } else {
            None
        };
    }
    http_date_epoch(v).map(|t| t.saturating_sub(now_epoch_secs))
}

/// Reasoning effort requested for a model on OpenRouter. Muse
/// Ember accepts (and we ask for) the maximum; every other model
/// keeps the provider default and the historical payload.
pub fn reasoning_effort_for(model: &str) -> &'static str {
    if model.to_ascii_lowercase().contains("muse-ember") {
        "max"
    } else {
        "default"
    }
}

/// Sticky-routing session id for OpenRouter endpoints only:
/// provider caching docs recommend a stable session_id so
/// multi-turn requests pin to the same upstream provider
/// (prefix cache stays warm) instead of relying on
/// opening-message hashing. One id per process (REPL agent
/// and one-shot runs are one session each). The endpoint
/// host must match exactly - lookalikes and userinfo tricks
/// never receive it, and other endpoints keep the
/// historical payload byte-identical.
#[cfg_attr(not(feature = "http"), allow(dead_code))]
fn openrouter_session_id(endpoint: &str) -> Option<String> {
    let authority = endpoint.split("://").nth(1)?;
    let authority = authority.split('/').next()?;
    let hostport = authority.rsplit('@').next()?;
    let host = hostport.split(':').next()?;
    if !host.eq_ignore_ascii_case("openrouter.ai") {
        return None;
    }
    static SESSION_ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    Some(
        SESSION_ID
            .get_or_init(|| {
                let nanos = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                format!("autobuild-{}-{nanos:x}", std::process::id())
            })
            .clone(),
    )
}

pub struct HttpProvider {
    pub endpoint: String,
    pub model: String,
    pub api_key: String,
    /// Sticky reasoning drop (cycle 584): once a reasoning-
    /// sent reply comes back empty (length-exhausted, or a
    /// silent stop with reasoning tokens spent), later
    /// turns on this provider omit the reasoning request
    /// instead of re-burning the completion budget.
    pub drop_reasoning: std::sync::atomic::AtomicBool,
    /// Output-token cap; 0 = per-model profile default.
    pub max_output_tokens: usize,
    /// Temperature; 0.0 = historical 0.2 default.
    pub temperature: f64,
}

#[allow(dead_code)]
impl HttpProvider {
    fn resolved_max_output(&self) -> usize {
        if self.max_output_tokens > 0 {
            self.max_output_tokens
        } else {
            crate::config::profile_for_model(&self.model).max_output_tokens
        }
    }
    fn resolved_temperature(&self) -> f64 {
        if self.temperature > 0.0 { self.temperature } else { 0.2 }
    }
}

impl Provider for HttpProvider {
    fn name(&self) -> &str {
        "http"
    }

    fn reasoning_dropped(&self) -> bool {
        self.drop_reasoning.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn reset_reasoning_drop(&self) {
        self.drop_reasoning
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }
    fn chat(
        &self,
        messages: &[Message],
        tools: &[ToolDef],
    ) -> Result<AssistantReply, String> {
        #[cfg(feature = "http")]
        {
            http_chat(self, messages, tools)
        }
        #[cfg(not(feature = "http"))]
        {
            let _ = (messages, tools);
            Err("http provider needs a feature build: cargo build --features http \
                 (then set AUTOBUILD_API_KEY)"
                .to_string())
        }
    }

    fn stream_chat(
        &self,
        messages: &[Message],
        tools: &[ToolDef],
        token: &CancelToken,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<AssistantReply, String> {
        #[cfg(feature = "http")]
        {
            http_chat_stream(self, messages, tools, token, on_delta)
        }
        #[cfg(not(feature = "http"))]
        {
            let _ = (messages, tools, token, on_delta);
            Err("http provider needs a feature build: cargo build --features http \
                 (then set AUTOBUILD_API_KEY)"
                .to_string())
        }
    }
}

/// Cached input tokens from a usage object. Field placement varies
/// by upstream provider (nested usage details, top-level, and
/// cache_read_input_tokens spellings): check all
/// known spellings, default 0. Lets the perf line show whether
/// prefix stability/compaction is paying off in cache hits.
#[cfg(feature = "http")]
/// Loose usage-number parsing: providers variously emit counts
/// as JSON numbers, integral floats (45.0), or strings ("123").
/// Returns None for missing/non-numeric/non-integral values so
/// caller precedence (first present field) is preserved.
fn usage_u64_opt(v: &serde_json::Value) -> Option<u64> {
    if let Some(n) = v.as_u64() {
        return Some(n);
    }
    if let Some(f) = v.as_f64() {
        if f >= 0.0 && f.fract() == 0.0 && f <= u64::MAX as f64 {
            return Some(f as u64);
        }
        return None;
    }
    let s = v.as_str()?.trim();
    if let Ok(n) = s.parse::<u64>() {
        return Some(n);
    }
    let f: f64 = s.parse().ok()?;
    if f >= 0.0 && f.fract() == 0.0 && f <= u64::MAX as f64 {
        Some(f as u64)
    } else {
        None
    }
}

#[cfg(feature = "http")]
fn usage_f64(v: &serde_json::Value) -> f64 {
    let f = if let Some(f) = v.as_f64() {
        f
    } else {
        v.as_str()
            .and_then(|s| s.trim().parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    // Rust's f64 parser accepts "NaN"/"inf" strings and JSON
    // overflow (1e400) yields infinity: one such reply would
    // poison every later perf-line total with NaN. Costs are
    // finite and non-negative or they count as zero.
    if f.is_finite() && f >= 0.0 {
        f
    } else {
        0.0
    }
}

#[cfg(feature = "http")]
fn cached_tokens_from_usage(usage: &serde_json::Value) -> u64 {
    usage_u64_opt(&usage["prompt_tokens_details"]["cached_tokens"])
        .or_else(|| usage_u64_opt(&usage["cached_tokens"]))
        .or_else(|| usage_u64_opt(&usage["cache_read_input_tokens"]))
        .or_else(|| usage_u64_opt(&usage["prompt_cache_hit_tokens"]))
        .or_else(|| usage_u64_opt(&usage["input_tokens_details"]["cached_tokens"]))
        .or_else(|| usage_u64_opt(&usage["prompt_eval_cached_count"]))
        .unwrap_or(0)
}

#[cfg(feature = "http")]
fn reasoning_tokens_from_usage(usage: &serde_json::Value) -> u64 {
    usage_u64_opt(&usage["completion_tokens_details"]["reasoning_tokens"])
        .or_else(|| usage_u64_opt(&usage["output_tokens_details"]["reasoning_tokens"]))
        .or_else(|| usage_u64_opt(&usage["reasoning_tokens"]))
        .unwrap_or(0)
}

/// Parse one chat-completions response body. Errors (invalid JSON,
/// provider error payload) are returned for the caller to retry
/// like transient transport failures — a truncated 200 body must
/// not kill the turn when a retry would succeed.
#[cfg(feature = "http")]
fn parse_chat_response(text: &str) -> Result<AssistantReply, String> {
    // Tolerate one leading UTF-8 BOM (some endpoints/proxies
    // emit it): serde_json rejects U+FEFF at char 0, which
    // would turn a valid reply into a fatal parse error.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("provider response not JSON: {e}"))?;
    if let Some(err) = value.get("error") {
        if !err.is_null() {
            return Err(format!("provider error: {err}"));
        }
    }
    // Errors can also arrive inside a 200 body at choice level
    // (mid-generation provider failures carry partial content
    // alongside error{code,message,metadata}); surface them
    // instead of returning the partial reply as success. A
    // missing/empty choices array is malformed, not an empty
    // reply.
    let choice = value["choices"]
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| "provider response missing choices".to_string())?;
    if let Some(err) = choice.get("error") {
        if !err.is_null() {
            return Err(format!("provider error: {err}"));
        }
    }
    let msg = &choice["message"];
    // Content may be a plain string or an array of parts
    // ([{"type":"text","text":...}, ...]); flatten text parts
    // (refusal parts flatten via their refusal text).
    let mut content = match &msg["content"] {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(parts) => parts
            .iter()
            .filter_map(|p| match p {
                serde_json::Value::String(s) => Some(s.clone()),
                _ => {
                    let ty = p.get("type").and_then(|t| t.as_str()).unwrap_or("");
                    if matches!(ty, "image_url" | "image" | "input_image") {
                        // Never silently drop a part the model
                        // produced: surface it as a placeholder
                        // so downstream logic sees *something*
                        // arrived (multimodal replies have no
                        // text channel on this seam yet).
                        return Some("[image]".to_string());
                    }
                    if matches!(ty, "reasoning" | "thinking") || ty.ends_with("reasoning") {
                        // Reasoning text is preserved verbatim
                        // (marked) instead of discarded: some
                        // providers expect it echoed/recognized
                        // next turn, and empty-content detection
                        // must not mistake thinking for silence.
                        return p
                            .get("text")
                            .and_then(|t| t.as_str())
                            .map(|s| format!("[reasoning: {s}]"));
                    }
                    p.get("text")
                        .and_then(|t| t.as_str())
                        .or_else(|| p.get("refusal").and_then(|t| t.as_str()))
                        .map(|s| s.to_string())
                }
            })
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    };
    let mut calls = Vec::new();
    if let Some(arr) = msg["tool_calls"].as_array() {
        let mut seen_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
        let args_of = |v: &serde_json::Value| match v {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Null => "{}".to_string(),
            other => other.to_string(),
        };
        for c in arr {
            // Drop nameless calls at parse: execution would only
            // yield unknown-tool errors (send-side sanitize
            // already filters them from history). Function calls
            // carry function{name,arguments}; custom/free-form
            // calls carry custom{name,input} (chat shape) or
            // top-level name/input/call_id (Responses shape).
            let (name, args) =
                if let Some(n) = c["function"]["name"].as_str().filter(|s| !s.is_empty()) {
                    (n, args_of(&c["function"]["arguments"]))
                } else if let Some(n) = c["custom"]["name"].as_str().filter(|s| !s.is_empty()) {
                    (n, args_of(&c["custom"]["input"]))
                } else if matches!(c["type"].as_str(), Some("custom_tool_call" | "custom")) {
                    (c["name"].as_str().unwrap_or(""), args_of(&c["input"]))
                } else {
                    ("", String::new())
                };
            if name.is_empty() {
                continue;
            }
            // Dedupe ids within the reply (some providers
            // repeat one id for every call): duplicates break
            // tool_call/result pairing when history is re-sent.
            // Missing/empty ids are synthesized (cycle 600
            // fuzz finding): several id-less calls would
            // otherwise pair results ambiguously within the
            // turn, before send-side sanitize ever runs.
            let mut id = c["id"]
                .as_str()
                .or_else(|| c["call_id"].as_str())
                .unwrap_or("")
                .to_string();
            if id.is_empty() {
                id = format!("call-{}", calls.len());
            }
            if !seen_ids.insert(id.clone()) {
                let base = id.clone();
                let mut n = 2usize;
                loop {
                    let cand = format!("{base}_{n}");
                    if seen_ids.insert(cand.clone()) {
                        id = cand;
                        break;
                    }
                    n += 1;
                }
            }
            calls.push(ToolCall {
                id,
                name: name.to_string(),
                arguments: args,
            });
        }
    }
    // Legacy single-function shape (deprecated in favor of
    // tool_calls): older endpoints answer with
    // message.function_call {name, arguments} and
    // finish_reason=function_call. Accept it when no modern
    // calls parsed; empty id is fine (send-side sanitize
    // assigns a synthetic id before history is re-sent).
    if calls.is_empty() {
        if let Some(fc) = msg.get("function_call") {
            let name = fc["name"].as_str().unwrap_or("");
            if !name.is_empty() {
                let args = match &fc["arguments"] {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Null => "{}".to_string(),
                    other => other.to_string(),
                };
                calls.push(ToolCall {
                    id: String::new(),
                    name: name.to_string(),
                    arguments: args,
                });
            }
        }
    }
    // Refusal mapping: a non-empty message.refusal (or refusal
    // content part) with no tool calls is a filtered reply, not
    // an empty glitch. Surface the refusal text as content and
    // mark finish_reason=content_filter so the loop aborts or
    // discloses instead of nudging and claiming completion.
    let mut finish_reason = value["choices"][0]["finish_reason"]
        .as_str()
        .map(|s| s.to_string());
    if calls.is_empty() {
        let top_refusal = msg["refusal"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string());
        let part_refusal = msg["content"].as_array().map(|parts| {
            parts.iter().any(|p| {
                p.get("type").and_then(|t| t.as_str()) == Some("refusal")
                    && (p.get("refusal")
                        .and_then(|t| t.as_str())
                        .or_else(|| p.get("text").and_then(|t| t.as_str()))
                        .map(|s| !s.trim().is_empty())
                        .unwrap_or(false))
            })
        });
        if top_refusal.is_some() || part_refusal == Some(true) {
            if content.trim().is_empty() {
                if let Some(rt) = &top_refusal {
                    content = rt.clone();
                }
            }
            finish_reason = Some("content_filter".to_string());
        }
    }
    Ok(AssistantReply {
        content,
        tool_calls: calls,
        // Canonical chat-completions keys first, then the
        // Responses/Ollama spellings behind them.
        prompt_tokens: usage_u64_opt(&value["usage"]["prompt_tokens"])
            .or_else(|| usage_u64_opt(&value["usage"]["input_tokens"]))
            .or_else(|| usage_u64_opt(&value["usage"]["prompt_eval_count"]))
            .unwrap_or(0),
        completion_tokens: usage_u64_opt(&value["usage"]["completion_tokens"])
            .or_else(|| usage_u64_opt(&value["usage"]["output_tokens"]))
            .or_else(|| usage_u64_opt(&value["usage"]["eval_count"]))
            .unwrap_or(0),
        cached_tokens: cached_tokens_from_usage(&value["usage"]),
        reasoning_tokens: reasoning_tokens_from_usage(&value["usage"]),
        cost_usd: usage_f64(&value["usage"]["cost"]),
        finish_reason,
    })
}

/// Maximum provider success-response body bytes (matches the
/// old ureq into_string() default limit, but enforced by an
/// explicit bounded read so oversize fails fast and clearly).
#[cfg(feature = "http")]
const MAX_PROVIDER_RESPONSE_BYTES: usize = 10 * 1024 * 1024;

/// Bounded success-body read: stops at `max_bytes + 1` instead
/// of blocking until Content-Length arrives (drip-feed) or
/// ureq's opaque limit error. Oversize is a clear error.
#[cfg(feature = "http")]
fn read_bounded_response(resp: ureq::Response, max_bytes: usize) -> Result<String, String> {
    use std::io::Read as _;
    let mut buf = Vec::new();
    resp.into_reader()
        .take(max_bytes as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("provider read failed: {e}"))?;
    if buf.len() > max_bytes {
        return Err(format!(
            "provider response too large (>{max_bytes} bytes)"
        ));
    }
    String::from_utf8(buf).map_err(|e| format!("provider response is not valid UTF-8: {e}"))
}

/// Whether an API key would survive `http_chat`'s pre-send
/// guards (cycles 253/258/269): trimmed non-empty with no
/// whitespace or control characters anywhere after trimming.
/// Doctor's effort claim uses this same predicate.
pub fn api_key_sendable(key: &str) -> bool {
    let trimmed = key.trim();
    !trimmed.is_empty()
        && !trimmed
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
}

/// Whether a model id would survive `http_chat`'s pre-send
/// guards (cycles 253/257/269): trimmed non-empty with no
/// whitespace or control characters after trimming. Doctor's
/// effort claim uses this same predicate.
pub fn model_sendable(model: &str) -> bool {
    let trimmed = model.trim();
    !trimmed.is_empty()
        && !trimmed
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
}

/// Whether an endpoint string would survive `http_chat`'s
/// fail-fast guards (cycles 252–261): non-empty, http(s) scheme,
/// non-empty host sub-part (userinfo stripped, bracketed IPv6
/// handled), numeric in-range port if present, and no
/// whitespace/control characters. Doctor's effort claim uses
/// this same predicate so the two can never disagree.
pub fn endpoint_sendable(endpoint: &str) -> bool {
    let trimmed = endpoint.trim();
    if trimmed.is_empty() {
        return false;
    }
    let endpoint_lc = trimmed.to_ascii_lowercase();
    if !endpoint_lc.starts_with("http://") && !endpoint_lc.starts_with("https://") {
        return false;
    }
    let after_scheme = endpoint_lc
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or("");
    let host_part = after_scheme
        .split(|c| c == '/' || c == '?' || c == '#')
        .next()
        .unwrap_or("");
    // Strip userinfo, then require a non-empty host before any
    // port: ":8080" (port-only), "@" (userinfo-only), and "[]"
    // (empty IPv6 brackets) are hostless in everything but name.
    let hostport = host_part.rsplit('@').next().unwrap_or("");
    let host_only = if let Some(rest) = hostport.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        hostport.split(':').next().unwrap_or("")
    };
    // A present port must be numeric and in range: "host:abc" /
    // "host:" / "host:99999" otherwise earn opaque URL errors.
    let port_part: Option<&str> = if hostport.starts_with('[') {
        hostport.split(']').nth(1).and_then(|r| r.strip_prefix(':'))
    } else if hostport.contains(':') {
        hostport.rsplit(':').next()
    } else {
        None
    };
    let bad_port = matches!(port_part, Some(p) if p.is_empty()
        || !p.chars().all(|c| c.is_ascii_digit())
        || {
            let digits = p.trim_start_matches('0');
            digits.len() > 5 || digits.parse::<u32>().map(|v| v > 65535).unwrap_or(true)
        });
    !host_only.is_empty()
        && !bad_port
        && !trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// An endpoint may receive the Authorization bearer key only
/// over HTTPS, except on loopback (local dev servers).
pub fn endpoint_secure_for_key(endpoint: &str) -> bool {
    let lc = endpoint.trim().to_ascii_lowercase();
    if lc.starts_with("https://") {
        return endpoint_sendable(endpoint);
    }
    if !lc.starts_with("http://") {
        return false;
    }
    let rest = lc.split_once("://").map(|(_, r)| r).unwrap_or("");
    let hostport = rest.split(|c| c == '/' || c == '?' || c == '#').next().unwrap_or("");
    let hostport = hostport.rsplit('@').next().unwrap_or("");
    let host = if let Some(r) = hostport.strip_prefix('[') {
        r.split(']').next().unwrap_or("")
    } else {
        hostport.split(':').next().unwrap_or("")
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1") && endpoint_sendable(endpoint)
}

/// True when a response body identifies a 429 that retrying
/// cannot fix: billing/credit/spend/quota exhaustion. Error-code
/// guidance is explicit that retrying those never restores
/// access — credits or limits must change first — so the retry
/// loop must fail fast instead of burning its backoff budget.
#[cfg(feature = "http")]
fn non_retryable_429_code(body: &str) -> bool {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else {
        return false;
    };
    let matches_billing = |err: &serde_json::Value| {
        let code = err["code"].as_str().unwrap_or("");
        let typ = err["type"].as_str().unwrap_or("");
        matches!(
            code,
            "credit_balance_exhausted"
                | "insufficient_quota"
                | "organization_spend_limit_exceeded"
                | "project_spend_limit_exceeded"
                | "api_key_spend_limit_exceeded"
                | "organization_usage_limit_exceeded"
        ) || typ == "insufficient_quota"
    };
    if matches_billing(&v["error"]) {
        return true;
    }
    if let Some(choice_err) = v["choices"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|c| c.get("error"))
    {
        return matches_billing(choice_err);
    }
    false
}

/// Numeric status embedded in a 200 error body (top-level error
/// or choices[0].error): OpenRouter-shaped bodies carry the
/// HTTP status as a numeric `error.code`. String codes that
/// parse as u16 also count. None when no embedded error/code.
#[cfg(feature = "http")]
fn embedded_error_status(body: &str) -> Option<u16> {
    let v = serde_json::from_str::<serde_json::Value>(body).ok()?;
    let err = v
        .get("error")
        .filter(|e| !e.is_null())
        .or_else(|| {
            v["choices"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(|c| c.get("error"))
                .filter(|e| !e.is_null())
        })?;
    let code = &err["code"];
    code.as_u64()
        .and_then(|n| u16::try_from(n).ok())
        .or_else(|| code.as_str().and_then(|s| s.parse::<u16>().ok()))
}

/// Error-body excerpt for failure messages: first 500 chars of
/// the bounded read (8KiB cap upstream), with the read total
/// stated so the clip is quantified, not bare.
#[cfg(feature = "http")]
fn error_body_excerpt(body: &str) -> String {
    let count = body.chars().count();
    if count <= 500 {
        body.to_string()
    } else {
        let kept: String = body.chars().take(500).collect();
        format!("{kept}… (showing first 500 of {count} chars read)")
    }
}


/// Pre-send provider guards shared by the blocking and
/// streaming chat paths (endpoint/model/key validation).
#[cfg(feature = "http")]
fn validate_http_provider(p: &HttpProvider) -> Result<(), String> {
    // Fail fast on an empty endpoint (misconfigured env/CLI):
    // ureq would otherwise burn all retry attempts + backoff
    // before an opaque transport error.
    if p.endpoint.trim().is_empty() {
        return Err(
            "empty endpoint: set AUTOBUILD_ENDPOINT or --endpoint to a chat-completions URL"
                .to_string(),
        );
    }
    let endpoint_lc = p.endpoint.trim().to_ascii_lowercase();
    if !endpoint_lc.starts_with("http://") && !endpoint_lc.starts_with("https://") {
        return Err(
            "endpoint must start with http:// or https:// (set AUTOBUILD_ENDPOINT or --endpoint)"
                .to_string(),
        );
    }
    // Scheme present but host/port/whitespace malformed: same
    // opaque-retry shape as the guards above (shared predicate).
    if !endpoint_sendable(&p.endpoint) {
        return Err(
            "malformed endpoint: expected http:// or https:// followed by a host \
             (set AUTOBUILD_ENDPOINT or --endpoint)"
                .to_string(),
        );
    }
    if !endpoint_secure_for_key(&p.endpoint) {
        return Err(
            "insecure endpoint: the API key is sent as a bearer token, so non-loopback              endpoints must use https:// (or use a loopback http:// endpoint)"
                .to_string(),
        );
    }
    if p.model.trim().is_empty() {
        return Err(
            "empty model: set AUTOBUILD_MODEL or --model to a provider model id".to_string(),
        );
    }
    if p.model.trim().chars().any(char::is_whitespace) {
        return Err(
            "malformed model: model ids contain no whitespace \
             (set AUTOBUILD_MODEL or --model to a provider model id)"
                .to_string(),
        );
    }
    if p.model.trim().chars().any(char::is_control) {
        return Err(
            "malformed model: contains control characters \
             (set AUTOBUILD_MODEL or --model to a provider model id)"
                .to_string(),
        );
    }
    if p.api_key.trim().is_empty() {
        return Err("empty api key: set AUTOBUILD_API_KEY in the environment".to_string());
    }
    if p.api_key.trim().chars().any(char::is_whitespace) {
        return Err(
            "malformed api key: contains whitespace \
             (set AUTOBUILD_API_KEY in the environment)"
                .to_string(),
        );
    }
    if p.api_key.trim().chars().any(char::is_control) {
        return Err(
            "malformed api key: contains control characters \
             (set AUTOBUILD_API_KEY in the environment)"
                .to_string(),
        );
    }
    Ok(())
}

/// Wire JSON for history, sanitizing malformed tool calls
/// (empty id / non-JSON arguments) so they cannot poison a
/// resend with HTTP 400.
#[cfg(feature = "http")]
fn build_messages_json(messages: &[Message]) -> Vec<serde_json::Value> {
    // Sanitise history before re-sending: a malformed tool call from the
    // model (empty id, non-JSON arguments) otherwise poisons every later
    // request with HTTP 400 (live-found on pylint-7114).
    let mut synthetic_ids: Vec<String> = Vec::new();
    let mut synthetic_n = 0usize;
    let mut msgs: Vec<serde_json::Value> = Vec::new();
    for m in messages {
        let mut obj = serde_json::json!({"role": m.role, "content": content_value(m)});
        if m.role == "tool" {
            let tid = match &m.tool_call_id {
                Some(id) if !id.is_empty() => id.clone(),
                _ => synthetic_ids.first().cloned().unwrap_or_else(|| "call_unknown".to_string()),
            };
            if m.tool_call_id.as_deref().map(|s| s.is_empty()).unwrap_or(true)
                && !synthetic_ids.is_empty()
            {
                synthetic_ids.remove(0);
            }
            obj.as_object_mut()
                .unwrap()
                .insert("tool_call_id".into(), serde_json::Value::String(tid));
        }
        if let Some(name) = &m.tool_name {
            if m.role == "tool" {
                obj.as_object_mut()
                    .unwrap()
                    .insert("name".into(), serde_json::Value::String(name.clone()));
            }
        }
        let sanitized_calls: Vec<&ToolCall> = m
            .tool_calls
            .iter()
            .filter(|c| !c.name.is_empty())
            .collect();
        if !sanitized_calls.is_empty() {
            let mut calls = Vec::new();
            for c in sanitized_calls {
                let id = if c.id.is_empty() {
                    synthetic_n += 1;
                    let sid = format!("call_synthetic_{synthetic_n}");
                    synthetic_ids.push(sid.clone());
                    sid
                } else {
                    c.id.clone()
                };
                calls.push(serde_json::json!({
                    "id": id,
                    "type": "function",
                    "function": {"name": c.name, "arguments": sanitize_tool_arguments(&c.arguments)}
                }));
            }
            obj.as_object_mut()
                .unwrap()
                .insert("tool_calls".into(), serde_json::Value::Array(calls));
        }
        msgs.push(obj);
    }
    msgs
}

#[cfg(feature = "http")]
fn build_tools_json(tools: &[ToolDef]) -> Vec<serde_json::Value> {
    let tools_json: Vec<serde_json::Value> = tools
        .iter()
        .map(|t| {
            serde_json::json!({
                "type": "function",
                "function": {
                    "name": t.name,
                    "description": t.description,
                    "parameters": serde_json::from_str::<serde_json::Value>(&t.parameters)
                        .unwrap_or_else(|_| serde_json::json!({"type":"object","properties":{}}))
                }
            })
        })
        .collect();
    tools_json
}

/// Streaming chat completion (SSE): content deltas are
/// pushed to `on_delta` as they arrive; tool-call deltas
/// are reassembled by index. Cancellation is checked
/// between chunks. Deliberately simpler than `http_chat`:
/// no retry/adaptation loop (single attempt; the agent's
/// fallback/budget layers sit above), because a partially
/// delivered stream cannot be safely replayed.
/// Sleep in small steps so cancellation stays responsive
/// during retry backoff. Returns false when cancelled.
#[cfg(feature = "http")]
fn sleep_cancellable(ms: u64, token: &CancelToken) -> bool {
    let mut done = 0u64;
    while done < ms {
        if token.is_cancelled() {
            return false;
        }
        let step = (ms - done).min(50);
        std::thread::sleep(std::time::Duration::from_millis(step));
        done += step;
    }
    !token.is_cancelled()
}

/// Streaming chat completion (SSE): content deltas are
/// pushed to `on_delta` as they arrive; tool-call deltas
/// are reassembled by index. Cancellation is checked
/// between chunks and during retry backoff. Endpoints that
/// ignore `stream:true` and answer plain JSON are handled
/// too (sniffed): the full body is parsed with the same
/// embedded-error / reasoning-length / retry-adaptation
/// semantics as the blocking path, because no delta has
/// been delivered yet at that point. Once SSE deltas have
/// flowed, a failure cannot be safely replayed, so the
/// attempt budget only applies pre-delta (status/transport/
/// JSON-parse errors), mirroring http_chat.
#[cfg(feature = "http")]
fn http_chat_stream(
    p: &HttpProvider,
    messages: &[Message],
    tools: &[ToolDef],
    token: &CancelToken,
    on_delta: &mut dyn FnMut(&str),
) -> Result<AssistantReply, String> {
    if token.is_cancelled() {
        return Err(CANCELLED_ERROR.to_string());
    }
    validate_http_provider(p)?;
    let msgs = build_messages_json(messages);
    let tools_json = build_tools_json(tools);
    let effort_max = reasoning_effort_for(&p.model) == "max";
    let sticky_drop = p.drop_reasoning.load(std::sync::atomic::Ordering::Relaxed);
    let build_body =
        |with_reasoning: bool, use_max_completion_tokens: bool, include_temperature: bool| -> String {
        let mut body = serde_json::json!({
            "model": p.model,
            "messages": msgs.clone(),
            "tools": tools_json.clone(),
            "tool_choice": "auto",
            "stream": true,
        });
        if include_temperature {
            body.as_object_mut()
                .unwrap()
                .insert("temperature".into(), serde_json::json!(p.resolved_temperature()));
        }
        if let Some(sid) = openrouter_session_id(&p.endpoint) {
            body.as_object_mut()
                .unwrap()
                .insert("session_id".into(), serde_json::json!(sid));
        }
        let limit_field = if use_max_completion_tokens {
            "max_completion_tokens"
        } else {
            "max_tokens"
        };
        body.as_object_mut().unwrap().insert(
            limit_field.into(),
            serde_json::json!(p.resolved_max_output().max(if effort_max { 16384 } else { 0 })),
        );
        if with_reasoning && effort_max {
            body.as_object_mut()
                .unwrap()
                .insert("reasoning".into(), serde_json::json!({"effort": "max"}));
        }
        body.to_string()
    };
    let mut body = build_body(!sticky_drop, false, true);
    let mut sent_with_reasoning = effort_max && !sticky_drop;
    let mut length_retried = false;
    let mut swapped_completion_limit = false;
    let mut dropped_temperature = false;
    let mut spent = (0u64, 0u64, 0u64, 0.0f64, 0u64);
    let mut last_err = String::new();

    for attempt in 0..3 {
        if token.is_cancelled() {
            return Err(CANCELLED_ERROR.to_string());
        }
        let result = ureq::post(&p.endpoint)
            .timeout(std::time::Duration::from_secs(120))
            .set("Authorization", &format!("Bearer {}", p.api_key))
            .set("Content-Type", "application/json")
            .send_string(&body);
        match result {
            Err(ureq::Error::Status(code, resp)) => {
                let now_epoch = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let retry_after = resp
                    .header("Retry-After")
                    .and_then(|v| parse_retry_after(v, now_epoch));
                let err_body = {
                    use std::io::Read as _;
                    let mut buf = Vec::new();
                    let _ = resp.into_reader().take(8192).read_to_end(&mut buf);
                    String::from_utf8_lossy(&buf).into_owned()
                };
                let billing_429 = code == 429 && non_retryable_429_code(&err_body);
                let rejects_max_tokens =
                    code == 400 && !swapped_completion_limit && err_body.contains("max_tokens");
                let rejects_temperature =
                    code == 400 && !dropped_temperature && err_body.contains("temperature");
                let err_body = error_body_excerpt(&err_body);
                last_err = format!(
                    "provider request failed (attempt {}): status {code}: {}",
                    attempt + 1,
                    err_body.replace(&p.api_key, "***")
                );
                if rejects_max_tokens {
                    swapped_completion_limit = true;
                    body = build_body(sent_with_reasoning, true, !dropped_temperature);
                    continue;
                }
                if rejects_temperature {
                    dropped_temperature = true;
                    body = build_body(sent_with_reasoning, swapped_completion_limit, false);
                    continue;
                }
                if billing_429 {
                    break;
                }
                match retry_delay_ms(Some(code), attempt, retry_after) {
                    Some(ms) => {
                        if !sleep_cancellable(ms, token) {
                            return Err(CANCELLED_ERROR.to_string());
                        }
                    }
                    None => break,
                }
            }
            Err(e) => {
                last_err = format!("provider request failed (attempt {}): {e}", attempt + 1);
                match retry_delay_ms(None, attempt, None) {
                    Some(ms) => {
                        if !sleep_cancellable(ms, token) {
                            return Err(CANCELLED_ERROR.to_string());
                        }
                    }
                    None => break,
                }
            }
            Ok(resp) => {
                use std::io::{BufRead as _, BufReader};
                let reader = BufReader::new(resp.into_reader());
                let mut content = String::new();
                let mut calls: Vec<ToolCall> = Vec::new();
                let mut by_index: std::collections::HashMap<usize, usize> =
                    std::collections::HashMap::new();
                let mut finish_reason: Option<String> = None;
                let (mut prompt_tokens, mut completion_tokens, mut cached_tokens, mut reasoning_tokens) =
                    (0u64, 0u64, 0u64, 0u64);
                let mut cost_usd = 0.0f64;
                let mut saw_data = false;
                let mut json_buf = String::new();
                let mut done = false;
                for line in reader.lines() {
                    if token.is_cancelled() {
                        return Err(CANCELLED_ERROR.to_string());
                    }
                    let line = line.map_err(|e| format!("provider stream read failed: {e}"))?;
                    let Some(data) = line.strip_prefix("data:") else {
                        if !saw_data {
                            json_buf.push_str(&line);
                            json_buf.push('\n');
                            if json_buf.len() > MAX_PROVIDER_RESPONSE_BYTES {
                                return Err(
                                    "provider request failed: response exceeded size cap"
                                        .to_string(),
                                );
                            }
                        }
                        continue;
                    };
                    saw_data = true;
                    let data = data.trim();
                    if data.is_empty() {
                        continue;
                    }
                    if data == "[DONE]" {
                        done = true;
                        break;
                    }
                    let Ok(v) = serde_json::from_str::<serde_json::Value>(data) else {
                        continue;
                    };
                    if let Some(n) = usage_u64_opt(&v["usage"]["prompt_tokens"])
                        .or_else(|| usage_u64_opt(&v["usage"]["input_tokens"]))
                    {
                        prompt_tokens = n;
                    }
                    if let Some(n) = usage_u64_opt(&v["usage"]["completion_tokens"])
                        .or_else(|| usage_u64_opt(&v["usage"]["output_tokens"]))
                    {
                        completion_tokens = n;
                    }
                    let cached = cached_tokens_from_usage(&v["usage"]);
                    if cached > 0 {
                        cached_tokens = cached;
                    }
                    let reasoning = reasoning_tokens_from_usage(&v["usage"]);
                    if reasoning > 0 {
                        reasoning_tokens = reasoning;
                    }
                    if let Some(c) = v["usage"]["cost"].as_f64() {
                        if c.is_finite() {
                            cost_usd = c;
                        }
                    }
                    let Some(choice) = v["choices"].as_array().and_then(|a| a.first()) else {
                        continue;
                    };
                    if let Some(delta) = choice.get("delta") {
                        if let Some(text) = delta["content"].as_str() {
                            if !text.is_empty() {
                                content.push_str(text);
                                on_delta(text);
                            }
                        }
                        if let Some(tcs) = delta["tool_calls"].as_array() {
                            for tc in tcs {
                                let idx = tc["index"]
                                    .as_u64()
                                    .map(|v| v as usize)
                                    .unwrap_or_else(|| calls.len().saturating_sub(1));
                                let pos = match by_index.get(&idx) {
                                    Some(&pos) => pos,
                                    None => {
                                        by_index.insert(idx, calls.len());
                                        calls.push(ToolCall {
                                            id: String::new(),
                                            name: String::new(),
                                            arguments: String::new(),
                                        });
                                        calls.len() - 1
                                    }
                                };
                                let call = &mut calls[pos];
                                if let Some(id) = tc["id"].as_str() {
                                    if !id.is_empty() {
                                        call.id = id.to_string();
                                    }
                                }
                                if let Some(name) = tc["function"]["name"].as_str() {
                                    if !name.is_empty() {
                                        call.name = name.to_string();
                                    }
                                }
                                if let Some(args) = tc["function"]["arguments"].as_str() {
                                    call.arguments.push_str(args);
                                }
                            }
                        }
                    }
                    if let Some(fr) = choice["finish_reason"].as_str() {
                        finish_reason = Some(fr.to_string());
                    }
                    if token.is_cancelled() {
                        return Err(CANCELLED_ERROR.to_string());
                    }
                }
                let _ = done;

                if !saw_data {
                    // Plain-JSON endpoint (stream ignored): same
                    // classification as the blocking path.
                    let text = json_buf;
                    let embedded_status = embedded_error_status(&text);
                    let embedded_billing = non_retryable_429_code(&text);
                    match parse_chat_response(&text) {
                        Ok(mut reply) => {
                            let exhausted = sent_with_reasoning
                                && !length_retried
                                && reply.content.trim().is_empty()
                                && reply.tool_calls.is_empty()
                                && reply.finish_reason.as_deref() == Some("length");
                            if exhausted {
                                length_retried = true;
                                sent_with_reasoning = false;
                                p.drop_reasoning
                                    .store(true, std::sync::atomic::Ordering::Relaxed);
                                spent.0 = spent.0.saturating_add(reply.prompt_tokens);
                                spent.1 = spent.1.saturating_add(reply.completion_tokens);
                                spent.2 = spent.2.saturating_add(reply.cached_tokens);
                                spent.4 = spent.4.saturating_add(reply.reasoning_tokens);
                                spent.3 = if spent.3.is_finite() && reply.cost_usd.is_finite() {
                                    spent.3 + reply.cost_usd
                                } else {
                                    f64::MAX
                                };
                                body = build_body(false, swapped_completion_limit, !dropped_temperature);
                                last_err = format!(
                                    "provider request failed (attempt {}): reasoning budget exhausted (finish=length, empty reply)",
                                    attempt + 1
                                );
                                match retry_delay_ms(None, attempt, None) {
                                    Some(ms) => {
                                        if !sleep_cancellable(ms, token) {
                                            return Err(CANCELLED_ERROR.to_string());
                                        }
                                        continue;
                                    }
                                    None => break,
                                }
                            }
                            if sent_with_reasoning
                                && reply.content.trim().is_empty()
                                && reply.tool_calls.is_empty()
                                && reply.reasoning_tokens > 0
                            {
                                p.drop_reasoning
                                    .store(true, std::sync::atomic::Ordering::Relaxed);
                            }
                            if spent != (0, 0, 0, 0.0, 0) {
                                reply.prompt_tokens = reply.prompt_tokens.saturating_add(spent.0);
                                reply.completion_tokens =
                                    reply.completion_tokens.saturating_add(spent.1);
                                reply.cached_tokens = reply.cached_tokens.saturating_add(spent.2);
                                reply.reasoning_tokens =
                                    reply.reasoning_tokens.saturating_add(spent.4);
                                reply.cost_usd = if reply.cost_usd.is_finite()
                                    && spent.3.is_finite()
                                {
                                    reply.cost_usd + spent.3
                                } else {
                                    f64::MAX
                                };
                            }
                            if !reply.content.is_empty() {
                                on_delta(&reply.content);
                            }
                            return Ok(reply);
                        }
                        Err(e) => {
                            last_err =
                                format!("provider request failed (attempt {}): {e}", attempt + 1);
                            if !swapped_completion_limit
                                && embedded_status == Some(400)
                                && e.contains("max_tokens")
                            {
                                swapped_completion_limit = true;
                                body =
                                    build_body(sent_with_reasoning, true, !dropped_temperature);
                                continue;
                            }
                            if !dropped_temperature
                                && embedded_status == Some(400)
                                && e.contains("temperature")
                            {
                                dropped_temperature = true;
                                body = build_body(
                                    sent_with_reasoning,
                                    swapped_completion_limit,
                                    false,
                                );
                                continue;
                            }
                            if embedded_billing {
                                break;
                            }
                            let delay = match embedded_status {
                                Some(c) => retry_delay_ms(Some(c), attempt, None),
                                None => retry_delay_ms(None, attempt, None),
                            };
                            match delay {
                                Some(ms) => {
                                    if !sleep_cancellable(ms, token) {
                                        return Err(CANCELLED_ERROR.to_string());
                                    }
                                }
                                None => break,
                            }
                            continue;
                        }
                    }
                }

                // SSE assembled reply. Nameless fragments are
                // dropped like the blocking parser drops them;
                // ids are synthesized deterministically.
                let mut calls: Vec<ToolCall> =
                    calls.into_iter().filter(|c| !c.name.is_empty()).collect();
                for (i, c) in calls.iter_mut().enumerate() {
                    if c.id.is_empty() {
                        c.id = format!("call-{i}");
                    }
                }
                let mut reply = AssistantReply {
                    content,
                    tool_calls: calls,
                    prompt_tokens,
                    completion_tokens,
                    cached_tokens,
                    reasoning_tokens,
                    cost_usd,
                    finish_reason,
                };
                // Reasoning-length exhaustion with nothing
                // delivered: safe to retry once without the
                // reasoning request (no delta was emitted).
                let exhausted = sent_with_reasoning
                    && !length_retried
                    && reply.content.trim().is_empty()
                    && reply.tool_calls.is_empty()
                    && reply.finish_reason.as_deref() == Some("length");
                if exhausted {
                    length_retried = true;
                    sent_with_reasoning = false;
                    p.drop_reasoning
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    spent.0 = spent.0.saturating_add(reply.prompt_tokens);
                    spent.1 = spent.1.saturating_add(reply.completion_tokens);
                    spent.2 = spent.2.saturating_add(reply.cached_tokens);
                    spent.4 = spent.4.saturating_add(reply.reasoning_tokens);
                    spent.3 = if spent.3.is_finite() && reply.cost_usd.is_finite() {
                        spent.3 + reply.cost_usd
                    } else {
                        f64::MAX
                    };
                    body = build_body(false, swapped_completion_limit, !dropped_temperature);
                    last_err = format!(
                        "provider request failed (attempt {}): reasoning budget exhausted (finish=length, empty reply)",
                        attempt + 1
                    );
                    match retry_delay_ms(None, attempt, None) {
                        Some(ms) => {
                            if !sleep_cancellable(ms, token) {
                                return Err(CANCELLED_ERROR.to_string());
                            }
                            continue;
                        }
                        None => break,
                    }
                }
                if sent_with_reasoning
                    && reply.content.trim().is_empty()
                    && reply.tool_calls.is_empty()
                    && reply.reasoning_tokens > 0
                {
                    p.drop_reasoning
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                }
                if spent != (0, 0, 0, 0.0, 0) {
                    reply.prompt_tokens = reply.prompt_tokens.saturating_add(spent.0);
                    reply.completion_tokens = reply.completion_tokens.saturating_add(spent.1);
                    reply.cached_tokens = reply.cached_tokens.saturating_add(spent.2);
                    reply.reasoning_tokens = reply.reasoning_tokens.saturating_add(spent.4);
                    reply.cost_usd =
                        if reply.cost_usd.is_finite() && spent.3.is_finite() {
                            reply.cost_usd + spent.3
                        } else {
                            f64::MAX
                        };
                }
                return Ok(reply);
            }
        }
    }
    Err(if p.api_key.is_empty() {
        last_err
    } else {
        last_err.replace(&p.api_key, "***")
    })
}

#[cfg(feature = "http")]
fn http_chat(
    p: &HttpProvider,
    messages: &[Message],
    tools: &[ToolDef],
) -> Result<AssistantReply, String> {
    validate_http_provider(p)?;
    let msgs = build_messages_json(messages);
    let tools_json = build_tools_json(tools);
    // Muse Ember on OpenRouter accepts a reasoning-effort request;
    // ask for the maximum. Other models keep the historical payload
    // below unchanged (benchmark comparability, no surprise 400s).
    // Reasoning at max can consume the entire completion budget
    // before any visible content (live probe, cycle 238:
    // finish=length, reasoning=4094/4096, empty reply), so
    // reasoning-max models get a larger max_tokens headroom.
    let effort_max = reasoning_effort_for(&p.model) == "max";
    // Sticky reasoning drop (cycle 584): a previous turn on
    // this provider already proved reasoning produces empty
    // replies here; do not re-request it (and re-burn the
    // completion budget) on every later turn.
    let sticky_drop = p.drop_reasoning.load(std::sync::atomic::Ordering::Relaxed);
    // Body is rebuilt for the length-retry below (same payload
    // minus the reasoning request) and for the one-time
    // completion-limit field adaptation below, hence a closure.
    // The limit field starts as max_tokens (historical payload);
    // endpoints that reject it by name get max_completion_tokens
    // instead, and endpoints that reject temperature by name get
    // the same request without it (see the status/embedded
    // branches).
    let build_body =
        |with_reasoning: bool, use_max_completion_tokens: bool, include_temperature: bool| -> String {
        let mut body = serde_json::json!({
            "model": p.model,
            "messages": msgs.clone(),
            "tools": tools_json.clone(),
            "tool_choice": "auto",
        });
        if include_temperature {
            body.as_object_mut()
                .unwrap()
                .insert("temperature".into(), serde_json::json!(p.resolved_temperature()));
        }
        if let Some(sid) = openrouter_session_id(&p.endpoint) {
            body.as_object_mut()
                .unwrap()
                .insert("session_id".into(), serde_json::json!(sid));
        }
        let limit_field = if use_max_completion_tokens {
            "max_completion_tokens"
        } else {
            "max_tokens"
        };
        body.as_object_mut().unwrap().insert(
            limit_field.into(),
            serde_json::json!(p.resolved_max_output().max(if effort_max { 16384 } else { 0 })),
        );
        if with_reasoning && effort_max {
            body.as_object_mut()
                .unwrap()
                .insert("reasoning".into(), serde_json::json!({"effort": "max"}));
        }
        body.to_string()
    };
    let mut body = build_body(!sticky_drop, false, true);
    let mut sent_with_reasoning = effort_max && !sticky_drop;
    let mut length_retried = false;
    let mut swapped_completion_limit = false;
    let mut dropped_temperature = false;
    // Usage spent on a length-exhausted first attempt is added
    // back into the retry's reply so accounting stays honest.
    let mut spent = (0u64, 0u64, 0u64, 0.0f64, 0u64);

    // Retry transient failures with backoff (3 attempts total).
    let mut last_err = String::new();
    for attempt in 0..3 {
        let result = ureq::post(&p.endpoint)
            .timeout(std::time::Duration::from_secs(120))
            .set("Authorization", &format!("Bearer {}", p.api_key))
            .set("Content-Type", "application/json")
            .send_string(&body);
        match result {
            Ok(resp) => {
                // Read/parse failures on a 200 are transient-class:
                // retry them with the same budget instead of letting
                // `?` escape the loop and kill the turn. Embedded
                // error bodies (200-with-error) classify by their
                // embedded numeric code instead: deterministic /
                // billing codes fail fast, rate-limit codes honor
                // Retry-After, exactly like HTTP-status errors.
                let now_epoch = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let retry_after_200 = resp
                    .header("Retry-After")
                    .and_then(|v| parse_retry_after(v, now_epoch));
                let mut embedded_status: Option<u16> = None;
                let mut embedded_billing = false;
                let parsed = read_bounded_response(resp, MAX_PROVIDER_RESPONSE_BYTES)
                    .and_then(|text| {
                        embedded_status = embedded_error_status(&text);
                        embedded_billing = non_retryable_429_code(&text);
                        parse_chat_response(&text)
                    });
                match parsed {
                    Ok(mut reply) => {
                        // Reasoning-budget exhaustion: finish=length
                        // with no visible content/tool calls means
                        // thinking ate the completion budget
                        // (cycle 238 probe). Retry once WITHOUT the
                        // reasoning request - visible progress over
                        // silent thinking - and keep both attempts'
                        // usage in the returned accounting.
                        let exhausted = sent_with_reasoning
                            && !length_retried
                            && reply.content.trim().is_empty()
                            && reply.tool_calls.is_empty()
                            && reply.finish_reason.as_deref() == Some("length");
                        if exhausted {
                            length_retried = true;
                            sent_with_reasoning = false;
                            // Sticky (cycle 584): never ask
                            // for reasoning again on this
                            // provider instance.
                            p.drop_reasoning
                                .store(true, std::sync::atomic::Ordering::Relaxed);
                            spent.0 = spent.0.saturating_add(reply.prompt_tokens);
                            spent.1 = spent.1.saturating_add(reply.completion_tokens);
                            spent.2 = spent.2.saturating_add(reply.cached_tokens);
                            spent.4 = spent.4.saturating_add(reply.reasoning_tokens);
                            spent.3 = if spent.3.is_finite() && reply.cost_usd.is_finite() {
                                spent.3 + reply.cost_usd
                            } else {
                                f64::MAX
                            };
                            body = build_body(
                                false,
                                swapped_completion_limit,
                                !dropped_temperature,
                            );
                            last_err = format!(
                                "provider request failed (attempt {}): reasoning budget exhausted (finish=length, empty reply)",
                                attempt + 1
                            );
                            match retry_delay_ms(None, attempt, None) {
                                Some(ms) => {
                                    std::thread::sleep(std::time::Duration::from_millis(ms));
                                    continue;
                                }
                                None => break,
                            }
                        }
                        // Silent thinking (cycle 584): the
                        // reply is empty but reasoning tokens
                        // were spent and we asked for them -
                        // drop reasoning stickily for later
                        // turns (this reply is returned as-is;
                        // the agent's empty-reply handling
                        // proceeds on it).
                        if sent_with_reasoning
                            && reply.content.trim().is_empty()
                            && reply.tool_calls.is_empty()
                            && reply.reasoning_tokens > 0
                        {
                            p.drop_reasoning
                                .store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        if spent != (0, 0, 0, 0.0, 0) {
                            reply.prompt_tokens = reply.prompt_tokens.saturating_add(spent.0);
                            reply.completion_tokens =
                                reply.completion_tokens.saturating_add(spent.1);
                            reply.cached_tokens = reply.cached_tokens.saturating_add(spent.2);
                            reply.reasoning_tokens =
                                reply.reasoning_tokens.saturating_add(spent.4);
                            reply.cost_usd =
                                if reply.cost_usd.is_finite() && spent.3.is_finite() {
                                    reply.cost_usd + spent.3
                                } else {
                                    f64::MAX
                                };
                        }
                        return Ok(reply);
                    }
                    Err(e) => {
                        last_err =
                            format!("provider request failed (attempt {}): {e}", attempt + 1);
                        // One-time payload adaptation for 200-body
                        // embedded errors: an endpoint that rejects
                        // max_tokens by name (deprecated/incompatible
                        // for some model families) gets the same
                        // request with max_completion_tokens instead.
                        if !swapped_completion_limit
                            && embedded_status == Some(400)
                            && e.contains("max_tokens")
                        {
                            swapped_completion_limit = true;
                            body = build_body(sent_with_reasoning, true, !dropped_temperature);
                            last_err = format!(
                                "provider request failed (attempt {}): endpoint rejected max_tokens; retrying with max_completion_tokens: {e}",
                                attempt + 1
                            );
                            continue;
                        }
                        if !dropped_temperature
                            && embedded_status == Some(400)
                            && e.contains("temperature")
                        {
                            dropped_temperature = true;
                            body =
                                build_body(sent_with_reasoning, swapped_completion_limit, false);
                            last_err = format!(
                                "provider request failed (attempt {}): endpoint rejected temperature; retrying without it: {e}",
                                attempt + 1
                            );
                            continue;
                        }
                        if embedded_billing {
                            break;
                        }
                        let delay = match embedded_status {
                            Some(c) => retry_delay_ms(Some(c), attempt, retry_after_200),
                            None => retry_delay_ms(None, attempt, None),
                        };
                        match delay {
                            Some(ms) => {
                                std::thread::sleep(std::time::Duration::from_millis(ms));
                            }
                            None => break,
                        }
                    }
                }
            }
            Err(ureq::Error::Status(code, resp)) => {
                // Surface the provider's error body (previous code lost it,
                // making HTTP 400s undebuggable). Key never appears in bodies.
                let now_epoch = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let retry_after = resp
                    .header("Retry-After")
                    .and_then(|v| parse_retry_after(v, now_epoch));
                // Bounded prefix read: only 500 chars are ever
                // displayed, so never read the whole error body
                // (into_string allows 10MiB and blocks until the
                // declared Content-Length arrives — a drip-feed
                // server stalls the retry loop for minutes).
                let err_body = {
                    use std::io::Read as _;
                    let mut buf = Vec::new();
                    let _ = resp.into_reader().take(8192).read_to_end(&mut buf);
                    String::from_utf8_lossy(&buf).into_owned()
                };
                let billing_429 = code == 429 && non_retryable_429_code(&err_body);
                // One-time payload adaptation: a deterministic 400
                // naming max_tokens will never succeed as-is (400
                // fails fast below), but the same request with
                // max_completion_tokens may. Swap fields once.
                let rejects_max_tokens =
                    code == 400 && !swapped_completion_limit && err_body.contains("max_tokens");
                let rejects_temperature =
                    code == 400 && !dropped_temperature && err_body.contains("temperature");
                let err_body = error_body_excerpt(&err_body);
                last_err = format!(
                    "provider request failed (attempt {}): status {code}: {}",
                    attempt + 1,
                    err_body.replace(&p.api_key, "***")
                );
                if rejects_max_tokens {
                    swapped_completion_limit = true;
                    body = build_body(sent_with_reasoning, true, !dropped_temperature);
                    continue;
                }
                if rejects_temperature {
                    dropped_temperature = true;
                    body = build_body(sent_with_reasoning, swapped_completion_limit, false);
                    continue;
                }
                if billing_429 {
                    break;
                }
                match retry_delay_ms(Some(code), attempt, retry_after) {
                    Some(ms) => {
                        std::thread::sleep(std::time::Duration::from_millis(ms));
                    }
                    None => break,
                }
            }
            Err(e) => {
                last_err = format!("provider request failed (attempt {}): {e}", attempt + 1);
                match retry_delay_ms(None, attempt, None) {
                    Some(ms) => {
                        std::thread::sleep(std::time::Duration::from_millis(ms));
                    }
                    None => break,
                }
            }
        }
    }
    // Defense in depth: no error path (status body, 200 error
    // payload echo, transport error) may surface the configured
    // key verbatim into transcripts/logs. The status branch
    // already redacts its body; scrub the final string too.
    Err(if p.api_key.is_empty() {
        last_err
    } else {
        last_err.replace(&p.api_key, "***")
    })
}

/// Primary provider with one fallback attempt: on any
/// primary error, the fallback gets exactly one chat call
/// (no recursion). The combined error keeps both causes so
/// upstream classification (e.g. context overflow) still
/// sees the primary's wording.
pub struct FallbackProvider {
    pub primary: Box<dyn Provider>,
    pub fallback: Box<dyn Provider>,
}

impl Provider for FallbackProvider {
    fn name(&self) -> &str {
        self.primary.name()
    }
    fn chat(
        &self,
        messages: &[Message],
        tools: &[ToolDef],
    ) -> Result<AssistantReply, String> {
        match self.primary.chat(messages, tools) {
            Ok(r) => Ok(r),
            Err(e) => match self.fallback.chat(messages, tools) {
                Ok(r) => Ok(r),
                Err(fe) => Err(format!("{e} (fallback {} also failed: {fe})", self.fallback.name())),
            },
        }
    }
    fn reasoning_dropped(&self) -> bool {
        self.primary.reasoning_dropped()
    }
    fn reset_reasoning_drop(&self) {
        self.primary.reset_reasoning_drop()
    }
    fn stream_chat(
        &self,
        messages: &[Message],
        tools: &[ToolDef],
        token: &CancelToken,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<AssistantReply, String> {
        if token.is_cancelled() {
            return Err(CANCELLED_ERROR.to_string());
        }
        match self.primary.stream_chat(messages, tools, token, on_delta) {
            Ok(r) => Ok(r),
            Err(e) if is_cancelled_error(&e) || token.is_cancelled() => Err(e),
            Err(e) => match self.fallback.stream_chat(messages, tools, token, on_delta) {
                Ok(r) => Ok(r),
                Err(fe) => Err(format!("{e} (fallback {} also failed: {fe})", self.fallback.name())),
            },
        }
    }
}

/// Mock unless a hosted provider is configured *and* a key exists.
/// Provider for unrecognized provider names: every chat fails
/// with the configuration error instead of silently guessing
/// (previously any unknown name with a key went HTTP, and
/// "mockk" with a key also went HTTP — typo'd --provider flags
/// silently changed where requests went).
pub struct ErrorProvider {
    pub message: String,
}

impl Provider for ErrorProvider {
    fn name(&self) -> &str {
        "error"
    }
    fn chat(
        &self,
        _messages: &[Message],
        _tools: &[ToolDef],
    ) -> Result<AssistantReply, String> {
        Err(self.message.clone())
    }
}

/// Canonical provider-name form (trimmed + lowercased),
/// shared by the factory and doctor's unknown-provider mark
/// so the two can never disagree on what is a known provider.
pub fn normalize_provider_name(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

pub fn provider_from_config(cfg: &Config) -> Box<dyn Provider> {
    // Normalize case/whitespace (previously-working spellings
    // like "HTTP" must not become errors after cycle 97);
    // the error message keeps the user's original spelling.
    let normalized = normalize_provider_name(&cfg.provider);
    match (normalized.as_str(), cfg.api_key()) {
        ("mock", _) => Box::new(MockProvider {
            model: cfg.model.clone(),
        }),
        ("http" | "", None) => Box::new(ErrorProvider {
            message: "provider=http but no AUTOBUILD_API_KEY is set: \
                      set AUTOBUILD_API_KEY for hosted use (build with --features http), \
                      or pass --provider mock / AUTOBUILD_PROVIDER=mock for the offline mock"
                .to_string(),
        }),
        ("http" | "", Some(key)) => {
            let prof = cfg.model_profile();
            let primary: Box<dyn Provider> = Box::new(HttpProvider {
                endpoint: cfg.endpoint.clone(),
                model: cfg.model.clone(),
                api_key: key.clone(),
                drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                max_output_tokens: prof.max_output_tokens,
                temperature: cfg.temperature,
            });
            if cfg.fallback_model.trim().is_empty() || cfg.fallback_model == cfg.model {
                primary
            } else {
                Box::new(FallbackProvider {
                    primary,
                    fallback: Box::new(HttpProvider {
                        endpoint: if cfg.fallback_endpoint.trim().is_empty() {
                            cfg.endpoint.clone()
                        } else {
                            cfg.fallback_endpoint.clone()
                        },
                        model: cfg.fallback_model.clone(),
                        api_key: key,
                        drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                        max_output_tokens: prof.max_output_tokens,
                        temperature: cfg.temperature,
                    }),
                })
            }
        }
        _ => Box::new(ErrorProvider {
            message: format!(
                "unknown provider: {} (expected 'http' or 'mock'; check AUTOBUILD_PROVIDER / --provider)",
                cfg.provider
            ),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_echoes_prompt_and_counts_turns() {
        let p = MockProvider { model: "m".into() };
        let out = p.complete("ship it", &[("a".into(), "b".into())]).unwrap();
        assert!(out.contains("ship it") && out.contains("1 turn"), "out: {out}");
    }

    #[test]
    fn provider_factory_edges_pin_net() {
        // Factory/normalize edge pins (cycle 768): the
        // cycle-97 factory tests pin case-insensitive
        // selection and unknown-name errors; pinned here
        // additionally: normalize is ASCII-only lowering
        // after Unicode trim (non-ASCII letters keep their
        // case), a whitespace-only provider name resolves
        // through the empty-name arm (never an error),
        // the unknown-provider message embeds the user's
        // original untrimmed spelling, mock wins regardless
        // of key presence, and clean_api_key remaining
        // edges (empty/interior-whitespace forms).
        assert_eq!(normalize_provider_name(" HTTP "), "http");
        assert_eq!(normalize_provider_name("\tMock\n"), "mock");
        assert_eq!(normalize_provider_name(""), "");
        assert_eq!(normalize_provider_name("HtPt"), "htpt");
        assert_eq!(normalize_provider_name("HTT\u{3a1}"), "htt\u{3a1}");
        assert_eq!(normalize_provider_name("\u{a0}http\u{a0}"), "http");
        // Whitespace-only name -> empty arm (mock/http by
        // key presence), never the error provider.
        let mut cfg = Config::default();
        cfg.provider = "   ".to_string();
        // Empty arm == http: without a key it fails closed (error),
        // with a key it resolves to http; never silently mock.
        if cfg.api_key().is_none() {
            assert_eq!(provider_from_config(&cfg).name(), "error");
        } else {
            assert_ne!(provider_from_config(&cfg).name(), "error");
        }
        // Unknown message keeps the original spelling.
        cfg.provider = " HtPt ".to_string();
        let p = provider_from_config(&cfg);
        assert_eq!(p.name(), "error");
        let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
        assert!(
            err.contains(
                "unknown provider:  HtPt  (expected 'http' or 'mock'; \
                 check AUTOBUILD_PROVIDER / --provider)"
            ),
            "{err}"
        );
        // clean_api_key remaining edges.
        assert_eq!(crate::config::clean_api_key("".to_string()), None);
        assert_eq!(crate::config::clean_api_key("\t\n".to_string()), None);
        assert_eq!(
            crate::config::clean_api_key("a\tb".to_string()),
            Some("a\tb".to_string())
        );
        assert_eq!(
            crate::config::clean_api_key(" k ".to_string()),
            Some("k".to_string())
        );
    }

    #[test]
    fn factory_provider_name_is_case_insensitive() {
        // Cycle 97 made unknown providers error, but matching was
        // exact-case: "HTTP"/"Mock" (previously working spellings
        // via the any-name-with-key HTTP path / mock fallback)
        // became errors. Normalize case/whitespace like other
        // config surfaces; unknown names still error.
        for name in ["HTTP", "Http", " http ", "MOCK", " Mock "] {
            let mut cfg = Config::default();
            cfg.provider = name.to_string();
            let p = provider_from_config(&cfg);
            let ok: &[&str] = if cfg.api_key().is_none() && normalize_provider_name(name) != "mock" {
                &["error"]
            } else {
                &["http", "mock"]
            };
            assert!(
                ok.contains(&p.name()),
                "provider {name:?} misresolved to {}",
                p.name()
            );
        }
        let mut cfg = Config::default();
        cfg.provider = "HtPt".to_string();
        assert_eq!(provider_from_config(&cfg).name(), "error");
    }

    #[test]
    fn factory_unknown_provider_errors_on_use() {
        // Any non-"http"/non-"mock" provider string with a key
        // silently became HttpProvider (typo'd --provider htpt
        // "worked" against the default endpoint), and "mockk"
        // with a key also went HTTP. Unknown providers must
        // surface a clear error instead of guessing.
        let mut cfg = Config::default();
        cfg.provider = "htpt".to_string();
        let p = provider_from_config(&cfg);
        assert_eq!(p.name(), "error");
        let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
        assert!(err.contains("unknown provider") && err.contains("htpt"), "{err}");
        // Known mock selection unaffected.
        cfg.provider = "mock".to_string();
        assert_eq!(provider_from_config(&cfg).name(), "mock");
    }

    #[test]
    fn retry_policy_differential_fuzz() {
        // Retry-policy differential net (cycle 668):
        // retry_delay_ms (status/attempt/Retry-After table)
        // and parse_retry_after (delay-seconds, fractional
        // ceil, three HTTP-date shapes per RFC 9110) were
        // spot-checked and mutation-fuzzed for panics only.
        // Generated statuses and header values are
        // cross-checked against reference restatements; the
        // date epoch is computed by an independent
        // leap-year-loop algorithm (not days_from_civil).
        fn leap(y: i64) -> bool {
            y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
        }
        fn dim_ref(y: i64, m: u64) -> u64 {
            match m {
                1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                4 | 6 | 9 | 11 => 30,
                2 => {
                    if leap(y) {
                        29
                    } else {
                        28
                    }
                }
                _ => 0,
            }
        }
        fn epoch_ref(y: i64, m: u64, d: u64, hms: u64) -> i64 {
            let mut days: i64 = 0;
            if y >= 1970 {
                for yr in 1970..y {
                    days += if leap(yr) { 366 } else { 365 };
                }
            } else {
                let mut yr = y;
                while yr < 1970 {
                    days -= if leap(yr) { 366 } else { 365 };
                    yr += 1;
                }
            }
            for mm in 1..m {
                days += dim_ref(y, mm) as i64;
            }
            days += (d - 1) as i64;
            days * 86_400 + hms as i64
        }
        fn month_ref(s: &str) -> Option<u64> {
            const MONTHS: [&str; 12] = [
                "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
            ];
            let lower = s.to_ascii_lowercase();
            MONTHS.iter().position(|m| *m == lower).map(|i| i as u64 + 1)
        }
        fn hms_ref(s: &str) -> Option<u64> {
            let mut it = s.split(':');
            let h: u64 = it.next()?.parse().ok()?;
            let m: u64 = it.next()?.parse().ok()?;
            let sec: u64 = it.next()?.parse().ok()?;
            if it.next().is_some() || h >= 24 || m >= 60 || sec > 60 {
                return None;
            }
            Some(h * 3600 + m * 60 + sec)
        }
        fn date_ref(s: &str) -> Option<u64> {
            let (day, month, year, hms) =
                if s.len() == 29 && s.ends_with(" GMT") {
                    (
                        s.get(5..7)?.parse::<u64>().ok()?,
                        month_ref(s.get(8..11)?)?,
                        s.get(12..16)?.parse::<i64>().ok()?,
                        s.get(17..25)?,
                    )
                } else if let Some(rest) =
                    s.split_once(", ").map(|p| p.1).filter(|r| r.ends_with(" GMT"))
                {
                    let yy = rest.get(7..9)?.parse::<i64>().ok()?;
                    (
                        rest.get(0..2)?.parse::<u64>().ok()?,
                        month_ref(rest.get(3..6)?)?,
                        if yy >= 50 { 1900 + yy } else { 2000 + yy },
                        rest.get(10..18)?,
                    )
                } else if s.len() == 24
                    && s.as_bytes()[3] == b' '
                    && s.as_bytes()[7] == b' '
                    && s.as_bytes()[10] == b' '
                    && s.as_bytes()[19] == b' '
                    && s.get(0..3)?.chars().all(|c| c.is_ascii_alphabetic())
                {
                    (
                        s.get(8..10)?.trim().parse::<u64>().ok()?,
                        month_ref(s.get(4..7)?)?,
                        s.get(20..24)?.parse::<i64>().ok()?,
                        s.get(11..19)?,
                    )
                } else {
                    return None;
                };
            if day == 0 || day > dim_ref(year, month) {
                return None;
            }
            let epoch = epoch_ref(year, month, day, hms_ref(hms)?);
            Some(epoch.max(0) as u64)
        }
        fn retry_ref(value: &str, now: u64) -> Option<u64> {
            let v = value.trim();
            if v.is_empty() {
                return None;
            }
            if let Ok(secs) = v.parse::<u64>() {
                return Some(secs);
            }
            if let Ok(f) = v.parse::<f64>() {
                return if f.is_finite() && f >= 0.0 {
                    Some(f.ceil() as u64)
                } else {
                    None
                };
            }
            date_ref(v).map(|t| t.saturating_sub(now))
        }
        fn delay_ref(status: Option<u16>, attempt: usize, ra: Option<u64>) -> Option<u64> {
            if attempt >= 2 {
                return None;
            }
            match status {
                Some(400 | 401 | 403 | 404 | 422) => None,
                Some(402) => ra.map(|s| s.saturating_mul(1000).min(30_000)),
                Some(429) => Some(match ra {
                    Some(s) => s.saturating_mul(1000).min(30_000),
                    None => [2_000, 8_000][attempt],
                }),
                _ => Some([1_000, 4_000][attempt]),
            }
        }
        let mut state: u64 = 0x7265_7472_7946_7a7a;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        // retry_delay_ms table.
        let statuses: [Option<u16>; 12] = [
            None,
            Some(200), Some(400), Some(401), Some(403), Some(404),
            Some(408), Some(422), Some(402), Some(429), Some(500), Some(503),
        ];
        let ras: [Option<u64>; 5] = [None, Some(0), Some(1), Some(31), Some(u64::MAX)];
        for st in statuses {
            for attempt in 0..4usize {
                for ra in ras {
                    assert_eq!(
                        retry_delay_ms(st, attempt, ra),
                        delay_ref(st, attempt, ra),
                        "delay status={st:?} attempt={attempt} ra={ra:?}"
                    );
                }
            }
        }
        // Header values: delay forms + generated dates + mutations.
        let now = 1_700_000_000u64;
        let simple = [
            "0", "5", " 42 ", "+7", "007", "1.5", "0.1", "2.0", "-3", "1e3",
            "abc", "", "  ", "inf", "NaN", "99999999999999999999999999",
            "18446744073709551615", "3.99", ".5", "5.", "0x10",
        ];
        for v in simple {
            assert_eq!(parse_retry_after(v, now), retry_ref(v, now), "simple={v:?}");
        }
        const MONS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let years = [1969i64, 1970, 1994, 1999, 2000, 2023, 2024, 2100];
        let mut datelike = 0usize;
        for _ in 0..1500 {
            let y = years[(next() as usize) % years.len()];
            let m = 1 + (next() % 12) as u64;
            let d = 1 + (next() % dim_ref(y, m)) as u64;
            let hh = (next() % 24) as u64;
            let mi = (next() % 60) as u64;
            let ss = (next() % 61) as u64;
            let epoch = epoch_ref(y, m, d, hh * 3600 + mi * 60 + ss);
            let variants = [
                format!(
                    "Sun, {:02} {} {} {:02}:{:02}:{:02} GMT",
                    d, MONS[(m - 1) as usize], y, hh, mi, ss
                ),
                format!(
                    "Sunday, {:02}-{}-{:02} {:02}:{:02}:{:02} GMT",
                    d,
                    MONS[(m - 1) as usize],
                    y.rem_euclid(100),
                    hh,
                    mi,
                    ss
                ),
                format!(
                    "Sun {} {:2} {:02}:{:02}:{:02} {}",
                    MONS[(m - 1) as usize],
                    d,
                    hh,
                    mi,
                    ss,
                    y
                ),
            ];
            for v in &variants {
                for now2 in [now, (epoch.max(0) as u64) / 2, epoch.max(0) as u64] {
                    assert_eq!(
                        parse_retry_after(v, now2),
                        retry_ref(v, now2),
                        "date={v:?} now={now2}"
                    );
                    datelike += 1;
                }
            }
            // Mutations of the IMF variant.
            let mut chars: Vec<char> = variants[0].chars().collect();
            for _ in 0..(1 + (next() % 3)) {
                if chars.is_empty() {
                    break;
                }
                let i = (next() as usize) % chars.len();
                chars[i] = ['x', '9', ':', ' ', ','][(next() % 5) as usize];
            }
            let mutated: String = chars.into_iter().collect();
            assert_eq!(
                parse_retry_after(&mutated, now),
                retry_ref(&mutated, now),
                "mutated={mutated:?}"
            );
        }
        assert!(datelike > 5000, "barely dates: {datelike}");
        // Invalid calendar dates must refuse (None) in both.
        for bad in [
            "Sun, 30 Feb 2024 08:00:00 GMT",
            "Sun, 29 Feb 2023 08:00:00 GMT",
            "Sun, 29 Feb 1900 08:00:00 GMT",
            "Sun, 31 Apr 2024 08:00:00 GMT",
            "Sun, 00 Jan 2024 08:00:00 GMT",
            "Sun, 01 Foo 2024 08:00:00 GMT",
            "Sun, 01 Jan 2024 24:00:00 GMT",
            "Sun, 01 Jan 2024 00:60:00 GMT",
            "Sun, 01 Jan 2024 00:00:61 GMT",
            "Sun, 01 Jan 2024 00:00:00",
            "Sun, 1 Jan 2024 00:00:00 GMT",
        ] {
            assert_eq!(parse_retry_after(bad, now), None, "bad={bad}");
            assert_eq!(retry_ref(bad, now), None, "badref={bad}");
        }
        // Leap second 60 is accepted by both.
        assert_eq!(
            parse_retry_after("Sun, 01 Jan 2024 00:00:60 GMT", now),
            retry_ref("Sun, 01 Jan 2024 00:00:60 GMT", now)
        );
    }

    #[test]
    fn sanitize_tool_arguments_differential_fuzz() {
        // Send-side sanitize differential net (cycle 667):
        // sanitize_tool_arguments guards every resend of
        // tool-call arguments; hand tests cover a few shapes.
        // Generated valid objects, mutated objects and
        // fragment soup are cross-checked against the
        // documented rule (trim; brace-delimited; under the
        // http feature also a real JSON object) plus the
        // invariant that output is either "{}" or the
        // trimmed input unchanged.
        fn expected(args: &str) -> String {
            let t = args.trim();
            if !(t.starts_with('{') && t.ends_with('}') && t.len() >= 2) {
                return "{}".to_string();
            }
            #[cfg(feature = "http")]
            {
                match serde_json::from_str::<serde_json::Value>(t) {
                    Ok(v) if v.is_object() => t.to_string(),
                    _ => "{}".to_string(),
                }
            }
            #[cfg(not(feature = "http"))]
            {
                t.to_string()
            }
        }
        let mut state: u64 = 0x7361_6e69_7469_7a65;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let values = [
            "1", "-2.5", "1e10", "\"text\"", "\"é𝄞\"", "true", "false", "null",
            "[1,2,3]", "{\"nested\":[true,null]}", "[]", "{}", "\"a\\nb\"",
        ];
        let keys = ["path", "x", "count", "ékey", ""];
        let mut kept = 0usize;
        let mut replaced = 0usize;
        for _ in 0..2000 {
            let mut s = String::new();
            if next() % 4 == 0 {
                s.push_str("  \n\t");
            }
            match next() % 5 {
                0 => {
                    // Valid object construction.
                    s.push('{');
                    let nk = 1 + (next() % 3) as usize;
                    for i in 0..nk {
                        if i > 0 {
                            s.push(',');
                        }
                        s.push_str(&format!(
                            "\"{}\":{}",
                            keys[(next() as usize) % keys.len()],
                            values[(next() as usize) % values.len()]
                        ));
                    }
                    s.push('}');
                }
                1 => {
                    // Valid object then mutated.
                    s.push_str(&format!(
                        "{{\"k\":{}}}",
                        values[(next() as usize) % values.len()]
                    ));
                    let ops = 1 + (next() % 3) as usize;
                    for _ in 0..ops {
                        if s.is_empty() {
                            break;
                        }
                        let mut chars: Vec<char> = s.chars().collect();
                        let i = (next() as usize) % chars.len();
                        match next() % 3 {
                            0 => {
                                chars[i] = 'x';
                            }
                            1 => {
                                chars.remove(i);
                            }
                            _ => {
                                chars.insert(i, '}');
                            }
                        }
                        s = chars.into_iter().collect();
                    }
                }
                2 => {
                    // Deep nesting around the serde recursion cap.
                    let depth = [10usize, 50, 127, 128, 200][(next() as usize) % 5];
                    s.push_str("{\"a\":");
                    for _ in 0..depth {
                        s.push('[');
                    }
                    for _ in 0..depth {
                        s.push(']');
                    }
                    s.push('}');
                }
                3 => {
                    let frags = ["{", "}", "{invalid}", "{}{}", "[1,2]", "", " ", "not json", "{\"a\":}", "{'a':1}", "{\"a\":1,}", "}{", "{\"a\":1}extra", "{}"];
                    s.push_str(frags[(next() as usize) % frags.len()]);
                }
                _ => {
                    let alphabet: &[u8] = b"{}[]\",:0123456789truefalsn\\eE+-. ";
                    let n = (next() % 24) as usize;
                    for _ in 0..n {
                        s.push(alphabet[(next() as usize) % alphabet.len()] as char);
                    }
                }
            }
            if next() % 4 == 0 {
                s.push_str("  ");
            }
            let got = sanitize_tool_arguments(&s);
            assert_eq!(got, expected(&s), "args={s:?}");
            assert!(got == "{}" || got == s.trim(), "output neither replaced nor verbatim: {s:?} -> {got:?}");
            #[cfg(feature = "http")]
            {
                let v: serde_json::Value =
                    serde_json::from_str(&got).expect("sanitized output must parse as JSON");
                assert!(v.is_object(), "sanitized output not an object: {s:?} -> {got:?}");
            }
            if got == "{}" {
                replaced += 1;
            } else {
                kept += 1;
            }
        }
        assert!(kept > 200, "barely kept: {kept}");
        assert!(replaced > 200, "barely replaced: {replaced}");
    }

    #[test]
    fn provider_routing_predicates_differential_fuzz() {
        // Routing-predicate differential net (cycle 672):
        // openrouter_session_id must pin only endpoints whose
        // authority host is exactly openrouter.ai (userinfo
        // tricks and lookalike hosts never receive the sticky
        // session id), and reasoning_effort_for must request
        // max effort exactly for muse-ember models. Generated
        // endpoints/models are cross-checked against
        // independent host/effort restatements; the session
        // id itself is process-stable across matching calls.
        fn host_is_openrouter_ref(endpoint: &str) -> bool {
            let Some((_, rest)) = endpoint.split_once("://") else {
                return false;
            };
            let authority = rest.split('/').next().unwrap_or("");
            let hostport = authority.rsplit('@').next().unwrap_or("");
            let host = hostport.split(':').next().unwrap_or("");
            host.eq_ignore_ascii_case("openrouter.ai")
        }
        let authorities = [
            "openrouter.ai", "openrouter.ai:443", "OPENROUTER.AI",
            "user@openrouter.ai", "user:pass@openrouter.ai:8443",
            "openrouter.ai@evil.com", "user@openrouter.ai@evil.com",
            "sub.openrouter.ai", "openrouter.ai.evil.com", "evilopenrouter.ai",
            "openrouter.ai.", "[::1]", "", "@", "openrouter.ai:bad",
        ];
        let schemes = ["https://", "http://", "", "https:/", "HTTPS://"];
        let tails = ["", "/api/v1/chat", "?x=1", "/"];
        let mut matching = 0usize;
        let mut first_id: Option<String> = None;
        for scheme in schemes {
            for auth in authorities {
                for tail in tails {
                    let ep = format!("{scheme}{auth}{tail}");
                    let got = openrouter_session_id(&ep);
                    assert_eq!(
                        got.is_some(),
                        host_is_openrouter_ref(&ep),
                        "endpoint={ep:?}"
                    );
                    if let Some(id) = &got {
                        matching += 1;
                        if let Some(prev) = &first_id {
                            assert_eq!(id.as_str(), prev.as_str(), "session id not stable");
                        } else {
                            first_id = Some(id.clone());
                            let want_prefix =
                                format!("autobuild-{}-", std::process::id());
                            assert!(id.starts_with(&want_prefix), "id shape: {id}");
                            assert!(
                                id[want_prefix.len()..]
                                    .chars()
                                    .all(|c| c.is_ascii_hexdigit()),
                                "id suffix not hex: {id}"
                            );
                        }
                    }
                }
            }
        }
        assert!(matching > 20, "barely matching: {matching}");
        assert!(first_id.is_some());
        // reasoning_effort_for: case-insensitive muse-ember substring.
        fn effort_ref(model: &str) -> &'static str {
            if model.to_ascii_lowercase().contains("muse-ember") {
                "max"
            } else {
                "default"
            }
        }
        let models = [
            "meta/muse-ember-1.1:free", "MUSE-EMBER", "xMuse-Emberx", "muse-ember",
            "muse", "ember", "meta/llama-3", "", " muse-ember ", "muse_ember",
            "muse-ember-1.1", "notmuse-emberx",
        ];
        for m in models {
            assert_eq!(reasoning_effort_for(m), effort_ref(m), "model={m:?}");
        }
        let frags = [
            "muse", "MUSE", "ember", "EMBER", "-", "_", "x", "/", "meta/", ":free", " ",
            "muse-ember", "MUSE-EMBER", "x-muse-ember-y", "muse-", "-ember",
        ];
        let mut state: u64 = 0x6573_7369_6f6e_5f69;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let mut max_cases = 0usize;
        for _ in 0..1500 {
            let n = 1 + (next() % 5) as usize;
            let mut s = String::new();
            for _ in 0..n {
                s.push_str(frags[(next() as usize) % frags.len()]);
            }
            assert_eq!(reasoning_effort_for(&s), effort_ref(&s), "model={s:?}");
            if effort_ref(&s) == "max" {
                max_cases += 1;
            }
        }
        assert!(max_cases > 50, "barely max: {max_cases}");
    }

    #[test]
    fn sendable_predicates_differential_fuzz() {
        // Sendable-predicate differential net (cycle 671):
        // api_key_sendable / model_sendable (trimmed non-empty,
        // no interior whitespace/control) and
        // endpoint_sendable (scheme, host-with-userinfo/IPv6
        // handling, port range, no whitespace/control) gate
        // http_chat pre-send and doctor claims identically.
        // Generated strings (whitespace/control/unicode
        // shapes, endpoint scheme/userinfo/host/port forms)
        // are cross-checked against reference restatements.
        fn token_ref(s: &str) -> bool {
            let t = s.trim();
            !t.is_empty() && !t.chars().any(|c| c.is_whitespace() || c.is_control())
        }
        fn endpoint_ref(endpoint: &str) -> bool {
            let trimmed = endpoint.trim();
            if trimmed.is_empty() {
                return false;
            }
            let lc = trimmed.to_ascii_lowercase();
            if !lc.starts_with("http://") && !lc.starts_with("https://") {
                return false;
            }
            let after_scheme = lc.split_once("://").map(|(_, r)| r).unwrap_or("");
            let host_part = after_scheme
                .split(['/', '?', '#'])
                .next()
                .unwrap_or("");
            let hostport = host_part.rsplit('@').next().unwrap_or("");
            let host_only = if let Some(rest) = hostport.strip_prefix('[') {
                rest.split(']').next().unwrap_or("")
            } else {
                hostport.split(':').next().unwrap_or("")
            };
            let port_part: Option<&str> = if hostport.starts_with('[') {
                hostport.split(']').nth(1).and_then(|r| r.strip_prefix(':'))
            } else if hostport.contains(':') {
                hostport.rsplit(':').next()
            } else {
                None
            };
            let bad_port = matches!(port_part, Some(p) if p.is_empty()
                || !p.chars().all(|c| c.is_ascii_digit())
                || {
                    let digits = p.trim_start_matches('0');
                    digits.len() > 5 || digits.parse::<u32>().map(|v| v > 65535).unwrap_or(true)
                });
            !host_only.is_empty()
                && !bad_port
                && !trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
        }
        let mut state: u64 = 0x7365_6e64_6162_6c65;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let pool: &[char] = &[
            'a', 'B', '1', ' ', '\t', '\n', '\u{1b}', '\u{7f}', '\u{a0}', '\u{2003}',
            '\u{200b}', 'é', '𝄞', '-', '_', '.',
        ];
        for _ in 0..2500 {
            let n = (next() % 24) as usize;
            let s: String = (0..n)
                .map(|_| pool[(next() as usize) % pool.len()])
                .collect();
            assert_eq!(api_key_sendable(&s), token_ref(&s), "key={s:?}");
            assert_eq!(model_sendable(&s), token_ref(&s), "model={s:?}");
        }
        // Structured endpoint shapes incl. edge ports/hosts.
        let schemes = ["http://", "https://", "HTTP://", "Https://", "ftp://", "", "http:/", " http://", "http:// "];
        let authorities = [
            "example.com", "example.com:8080", "example.com:0", "example.com:00080",
            "example.com:00000", "example.com:65535", "example.com:65536",
            "example.com:99999", "example.com:abc", "example.com:", ":8080", "",
            "user:pass@example.com", "user@example.com", "@example.com", "user@",
            "[::1]", "[::1]:8080", "[::1]:99999", "[::1]x", "[]", "[abc",
            "a:b:c", "host:12a3", "ho st", "h\u{1b}ost", "é.com",
        ];
        let tails = ["", "/path", "?q=1", "#frag", "/p?q=1#f", " "];
        let mut combos = 0usize;
        for scheme in schemes {
            for auth in authorities {
                for tail in tails {
                    for pad in ["", " "] {
                        let ep = format!("{pad}{scheme}{auth}{tail}");
                        assert_eq!(
                            endpoint_sendable(&ep),
                            endpoint_ref(&ep),
                            "endpoint={ep:?}"
                        );
                        combos += 1;
                    }
                }
            }
        }
        assert!(combos > 2000, "barely combos: {combos}");
        // Random soup endpoints also agree.
        for _ in 0..1500 {
            let n = (next() % 30) as usize;
            let s: String = (0..n)
                .map(|_| pool[(next() as usize) % pool.len()])
                .collect();
            let ep = format!("http://{s}");
            assert_eq!(endpoint_sendable(&ep), endpoint_ref(&ep), "soup={ep:?}");
        }
    }

    #[test]
    fn sanitizes_tool_arguments() {
        assert_eq!(sanitize_tool_arguments(r#"{"path":"x"}"#), r#"{"path":"x"}"#);
        assert_eq!(sanitize_tool_arguments(""), "{}");
        assert_eq!(sanitize_tool_arguments("not json"), "{}");
        assert_eq!(sanitize_tool_arguments("[1,2]"), "{}");
        assert_eq!(sanitize_tool_arguments("{unterminated"), "{}");
    }

    #[cfg(feature = "http")]
    #[test]
    fn sanitize_rejects_balanced_but_invalid_json() {
        // Braces-balance alone let "{invalid}" / "{}{}" through,
        // poisoning every resend with HTTP 400 (the live-found
        // failure sanitize exists to prevent). Under the http
        // feature, validate as a real JSON object.
        assert_eq!(sanitize_tool_arguments("{invalid}"), "{}");
        assert_eq!(sanitize_tool_arguments("{}{}"), "{}");
        assert_eq!(sanitize_tool_arguments(r#"{"a":}"#), "{}");
        assert_eq!(sanitize_tool_arguments(r#"{"a":[1,{"b":2}]}"#), r#"{"a":[1,{"b":2}]}"#);
        assert_eq!(sanitize_tool_arguments("  {\"x\":1}  "), "{\"x\":1}");
    }

    #[cfg(feature = "http")]
    #[test]
    fn cached_tokens_parsed_from_usage_variants() {
        assert_eq!(
            cached_tokens_from_usage(
                &serde_json::json!({"prompt_tokens_details": {"cached_tokens": 123}})
            ),
            123
        );
        assert_eq!(cached_tokens_from_usage(&serde_json::json!({"cached_tokens": 45})), 45);
        assert_eq!(
            cached_tokens_from_usage(&serde_json::json!({"cache_read_input_tokens": 67})),
            67
        );
        assert_eq!(cached_tokens_from_usage(&serde_json::json!({"prompt_tokens": 10})), 0);
    }

    #[cfg(feature = "http")]
    #[test]
    fn reasoning_tokens_parsed_from_usage_variants() {
        // Sibling pins (cycle 831): the reasoning reader had
        // no direct tests while its cached-tokens twin did.
        // Precedence: completion details, then output
        // details, then top-level; an unusable value at a
        // higher-precedence spelling falls through (the
        // shared usage_u64_opt rejects fractional floats).
        use serde_json::json;
        assert_eq!(
            reasoning_tokens_from_usage(
                &json!({"completion_tokens_details": {"reasoning_tokens": 11}})
            ),
            11
        );
        assert_eq!(
            reasoning_tokens_from_usage(
                &json!({"output_tokens_details": {"reasoning_tokens": 22}})
            ),
            22
        );
        assert_eq!(reasoning_tokens_from_usage(&json!({"reasoning_tokens": 33})), 33);
        assert_eq!(
            reasoning_tokens_from_usage(&json!({
                "reasoning_tokens": 33,
                "output_tokens_details": {"reasoning_tokens": 22},
                "completion_tokens_details": {"reasoning_tokens": 11}
            })),
            11
        );
        assert_eq!(
            reasoning_tokens_from_usage(&json!({
                "completion_tokens_details": {"reasoning_tokens": 45.9},
                "reasoning_tokens": 33
            })),
            33
        );
        assert_eq!(
            reasoning_tokens_from_usage(&json!({"reasoning_tokens": "42"})),
            42
        );
        assert_eq!(
            reasoning_tokens_from_usage(&json!({"reasoning_tokens": 42.0})),
            42
        );
        assert_eq!(reasoning_tokens_from_usage(&json!({"prompt_tokens": 10})), 0);
        assert_eq!(reasoning_tokens_from_usage(&json!(null)), 0);
        assert_eq!(
            reasoning_tokens_from_usage(&json!({"completion_tokens_details": 7})),
            0
        );
    }

    #[cfg(feature = "http")]
    #[test]
    fn error_body_excerpt_quantifies_elision() {
        // The 500-char error-body clip was bare: a 600-char body
        // showed 500 chars with no accounting. The excerpt now
        // states the read total it was clipped from.
        let out = error_body_excerpt(&"x".repeat(600));
        assert!(out.contains("(showing first 500 of 600 chars read)"), "{out}");
        assert_eq!(error_body_excerpt("short"), "short");
    }

    #[cfg(feature = "http")]
    #[test]
    fn embedded_error_status_pins() {
        // Direct pins (cycle 829): the embedded-status reader
        // had zero direct test references (only exercised
        // through stub-server billing nets). Semantics:
        // top-level error wins over choices[0].error; numeric
        // codes must fit u16; string codes parse as u16
        // (leading zeros ok); anything else is None.
        let cases: &[(&str, Option<u16>)] = &[
            (r#"{"error":{"code":429,"message":"slow down"}}"#, Some(429)),
            (r#"{"error":{"code":"402"}}"#, Some(402)),
            (r#"{"error":{"code":"0429"}}"#, Some(429)),
            (r#"{"choices":[{"error":{"code":500}}]}"#, Some(500)),
            (r#"{"choices":[{"error":{"code":"503"}}]}"#, Some(503)),
            (r#"{"choices":[]}"#, None),
            (r#"{"error":null}"#, None),
            (r#"{"choices":[{"content":"ok"}]}"#, None),
            (r#"not json"#, None),
            (r#"{"error":{"code":70000}}"#, None),
            (r#"{"error":{"code":-1}}"#, None),
            (r#"{"error":{"code":429.5}}"#, None),
            (r#"{"error":{"code":true}}"#, None),
            (r#"{"error":{"code":"abc"}}"#, None),
            (r#"{"error":{"code":"99999999999999999999999"}}"#, None),
            (r#"{"error":{"message":"x"},"choices":[{"error":{"code":500}}]}"#, None),
            (r#"{"error":{"code":0}}"#, Some(0)),
            (r#"{"error":{"code":65535}}"#, Some(65535)),
            (r#"{"error":{"code":65536}}"#, None),
        ];
        for (body, want) in cases {
            assert_eq!(embedded_error_status(body), *want, "body={body:?}");
        }
    }

    #[cfg(feature = "http")]
    #[test]
    fn non_retryable_429_code_pins() {
        // Direct pins (cycle 854): the fail-fast billing
        // classifier had no direct tests (only stub-server
        // billing nets). Semantics: top-level error first,
        // then choices[0].error; string code in the billing
        // list or type insufficient_quota counts; numeric
        // codes, case variants and everything else do not.
        for code in [
            "credit_balance_exhausted",
            "insufficient_quota",
            "organization_spend_limit_exceeded",
            "project_spend_limit_exceeded",
            "api_key_spend_limit_exceeded",
            "organization_usage_limit_exceeded",
        ] {
            let body = format!(r#"{{"error":{{"code":"{code}"}}}}"#);
            assert!(non_retryable_429_code(&body), "code={code}");
        }
        assert!(non_retryable_429_code(r#"{"error":{"type":"insufficient_quota"}}"#));
        assert!(non_retryable_429_code(r#"{"choices":[{"error":{"code":"insufficient_quota"}}]}"#));
        assert!(non_retryable_429_code(
            r#"{"error":{"code":"rate_limited"},"choices":[{"error":{"code":"credit_balance_exhausted"}}]}"#
        ));
        for body in [
            r#"{"error":{"code":"rate_limited"}}"#,
            r#"{"error":{"code":429}}"#,
            r#"{"error":{"code":"Credit_Balance_Exhausted"}}"#,
            r#"{"error":{"type":"other"}}"#,
            r#"{"choices":[{"error":{"code":"rate_limited"}}]}"#,
            r#"{"choices":[]}"#,
            "{}",
            "not json",
            "",
        ] {
            assert!(!non_retryable_429_code(body), "body={body:?}");
        }
    }

    #[cfg(feature = "http")]
    #[test]
    fn usage_f64_pins() {
        // Direct pins (cycle 830): the cost reader guards
        // perf-line totals against NaN/inf poisoning (one
        // bad reply would zero every later total), but had
        // zero direct test references. Semantics: numbers
        // and numeric strings (trimmed) count when finite
        // and non-negative; everything else is zero.
        use serde_json::json;
        assert_eq!(usage_f64(&json!(0.5)), 0.5);
        assert_eq!(usage_f64(&json!(2)), 2.0);
        assert_eq!(usage_f64(&json!("0.25")), 0.25);
        assert_eq!(usage_f64(&json!(" 1.5 ")), 1.5);
        assert_eq!(usage_f64(&json!("1e3")), 1000.0);
        assert_eq!(usage_f64(&json!("NaN")), 0.0);
        assert_eq!(usage_f64(&json!("inf")), 0.0);
        assert_eq!(usage_f64(&json!("-inf")), 0.0);
        assert_eq!(usage_f64(&json!("1e400")), 0.0);
        assert_eq!(usage_f64(&json!(-3.5)), 0.0);
        assert_eq!(usage_f64(&json!("-2")), 0.0);
        assert_eq!(usage_f64(&json!(null)), 0.0);
        assert_eq!(usage_f64(&json!(true)), 0.0);
        assert_eq!(usage_f64(&json!([1, 2])), 0.0);
        assert_eq!(usage_f64(&json!({"x": 1})), 0.0);
        assert_eq!(usage_f64(&json!("abc")), 0.0);
        assert_eq!(usage_f64(&json!("")), 0.0);
        assert_eq!(usage_f64(&json!("0x10")), 0.0);
        assert_eq!(usage_f64(&json!(0)), 0.0);
        // A bare 1e400 in JSON text is rejected by serde at
        // parse time, so the finite guard only ever sees it
        // via the string form (pinned above).
        assert!(serde_json::from_str::<serde_json::Value>("1e400").is_err());
        let tiny = usage_f64(&json!("5e-324"));
        assert!(tiny > 0.0 && tiny.is_finite(), "tiny={tiny}");
    }

    #[cfg(feature = "http")]
    #[test]
    fn reasoning_max_models_get_larger_completion_budget() {
        // Live evidence (cycle 238 probe): with reasoning effort
        // max + max_tokens 4096, an agent-shaped request returns
        // finish=length with reasoning consuming all 4096 tokens
        // and empty content (the cycle 236/237 empty-reply loops).
        // Reasoning-max models need a larger completion budget;
        // other models keep the historical 4096 (comparability).
        use std::io::{Read as _, Write as _};
        fn capture_body(model: &str) -> serde_json::Value {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let Ok((mut sock, _)) = listener.accept() else { return };
                let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(10)));
                let mut raw = Vec::new();
                let mut buf = [0u8; 8192];
                let header_end = loop {
                    match sock.read(&mut buf) {
                        Ok(0) | Err(_) => break None,
                        Ok(n) => {
                            raw.extend_from_slice(&buf[..n]);
                            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                                break Some(pos + 4);
                            }
                        }
                    }
                };
                let Some(hend) = header_end else { return };
                let head = String::from_utf8_lossy(&raw[..hend]).to_lowercase();
                let clen: usize = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0);
                while raw.len() < hend + clen {
                    match sock.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => raw.extend_from_slice(&buf[..n]),
                    }
                }
                let _ = tx.send(raw[hend..hend + clen].to_vec());
                let body = r#"{"choices":[{"message":{"content":"ok","tool_calls":[]}}]}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes());
                let _ = sock.flush();
            });
            let provider = HttpProvider {
                endpoint: format!("http://127.0.0.1:{port}/chat"),
                model: model.to_string(),
                api_key: "test-key".to_string(),
                drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                max_output_tokens: 0,
                temperature: 0.0,
            };
            provider
                .chat(&[Message::user("hi")], &[])
                .expect("mock 200 must parse");
            let sent = rx
                .recv_timeout(std::time::Duration::from_secs(10))
                .expect("request body must be captured");
            serde_json::from_slice(&sent).expect("request body must be JSON")
        }
        let muse = capture_body("meta/muse-ember-1.1:free");
        assert_eq!(muse["reasoning"]["effort"], "max");
        assert!(
            muse["max_tokens"].as_u64().unwrap_or(0) >= 8192,
            "reasoning-max model completion budget too small: {}",
            muse["max_tokens"]
        );
        let other = capture_body("stealth/tinsel-alpha");
        assert_eq!(other["max_tokens"], 8192, "non-reasoning model payload changed");
        assert!(other.get("reasoning").is_none());
        // Localhost capture endpoint is not OpenRouter: no
        // session_id may leak into its payload (cycle 508).
        assert!(other.get("session_id").is_none(), "session_id sent to non-OpenRouter host");
    }

    #[cfg(feature = "http")]
    #[test]
    fn max_tokens_rejection_retries_with_max_completion_tokens() {
        // Primary-source gap: the chat-completions reference marks
        // max_tokens deprecated in favor of max_completion_tokens
        // and incompatible with some model families. Those
        // endpoints answer a deterministic 400 naming max_tokens,
        // which retry_delay_ms correctly refuses to retry as-is.
        // The provider must adapt once: resend the same request
        // with max_completion_tokens instead of max_tokens.
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel::<serde_json::Value>();
        std::thread::spawn(move || {
            for first in [true, false] {
                let Ok((mut sock, _)) = listener.accept() else { return };
                let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(10)));
                let mut raw = Vec::new();
                let mut buf = [0u8; 8192];
                let header_end = loop {
                    match sock.read(&mut buf) {
                        Ok(0) | Err(_) => break None,
                        Ok(n) => {
                            raw.extend_from_slice(&buf[..n]);
                            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                                break Some(pos + 4);
                            }
                        }
                    }
                };
                let Some(hend) = header_end else { return };
                let head = String::from_utf8_lossy(&raw[..hend]).to_lowercase();
                let clen: usize = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0);
                while raw.len() < hend + clen {
                    match sock.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => raw.extend_from_slice(&buf[..n]),
                    }
                }
                let Ok(sent) = serde_json::from_slice::<serde_json::Value>(&raw[hend..hend + clen])
                else {
                    return;
                };
                if tx.send(sent).is_err() {
                    return;
                }
                let (status, body) = if first {
                    (
                        "400 Bad Request",
                        r#"{"error":{"message":"Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead.","type":"invalid_request_error","code":400}}"#,
                    )
                } else {
                    (
                        "200 OK",
                        r#"{"choices":[{"message":{"content":"ok","tool_calls":[]}}]}"#,
                    )
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes());
                let _ = sock.flush();
                if !first {
                    break;
                }
            }
        });
        let provider = HttpProvider {
            endpoint: format!("http://127.0.0.1:{port}/v1/chat/completions"),
            model: "vendor/o3".to_string(),
            api_key: "test-key".to_string(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let reply = provider
            .chat(&[Message::user("hi")], &[])
            .expect("max_tokens rejection must adapt and then succeed");
        assert_eq!(reply.content, "ok");
        let first_body = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("first request body must be captured");
        let second_body = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("adapted request body must be captured");
        assert_eq!(first_body["max_tokens"], 16384);
        assert!(first_body.get("max_completion_tokens").is_none());
        assert_eq!(second_body["max_completion_tokens"], 16384);
        assert!(
            second_body.get("max_tokens").is_none(),
            "adapted body must drop deprecated field: {second_body}"
        );
        assert!(
            rx.recv_timeout(std::time::Duration::from_millis(300)).is_err(),
            "adaptation must send exactly one extra request"
        );
    }

    #[cfg(feature = "http")]
    #[test]
    fn temperature_rejection_retries_without_temperature() {
        // Recovery parity with max_tokens adaptation: our payload
        // always sends temperature 0.2, but some endpoints/models
        // reject a non-default temperature by name with a
        // deterministic 400. Retry once without the field instead
        // of failing the turn; endpoints that accept it keep it.
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel::<serde_json::Value>();
        std::thread::spawn(move || {
            for first in [true, false] {
                let Ok((mut sock, _)) = listener.accept() else { return };
                let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(10)));
                let mut raw = Vec::new();
                let mut buf = [0u8; 8192];
                let header_end = loop {
                    match sock.read(&mut buf) {
                        Ok(0) | Err(_) => break None,
                        Ok(n) => {
                            raw.extend_from_slice(&buf[..n]);
                            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                                break Some(pos + 4);
                            }
                        }
                    }
                };
                let Some(hend) = header_end else { return };
                let head = String::from_utf8_lossy(&raw[..hend]).to_lowercase();
                let clen: usize = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0);
                while raw.len() < hend + clen {
                    match sock.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => raw.extend_from_slice(&buf[..n]),
                    }
                }
                let Ok(sent) = serde_json::from_slice::<serde_json::Value>(&raw[hend..hend + clen])
                else {
                    return;
                };
                if tx.send(sent).is_err() {
                    return;
                }
                let (status, body) = if first {
                    (
                        "400 Bad Request",
                        r#"{"error":{"message":"Unsupported value: 'temperature' does not support 0.2 with this model.","type":"invalid_request_error","code":400}}"#,
                    )
                } else {
                    (
                        "200 OK",
                        r#"{"choices":[{"message":{"content":"ok","tool_calls":[]}}]}"#,
                    )
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes());
                let _ = sock.flush();
                if !first {
                    break;
                }
            }
        });
        let provider = HttpProvider {
            endpoint: format!("http://127.0.0.1:{port}/v1/chat/completions"),
            model: "vendor/alpha".to_string(),
            api_key: "test-key".to_string(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let reply = provider
            .chat(&[Message::user("hi")], &[])
            .expect("temperature rejection must adapt and then succeed");
        assert_eq!(reply.content, "ok");
        let first_body = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("first request body must be captured");
        let second_body = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("adapted request body must be captured");
        assert_eq!(first_body["temperature"], 0.2);
        assert!(
            second_body.get("temperature").is_none(),
            "adapted body must drop temperature: {second_body}"
        );
        assert_eq!(second_body["max_tokens"], 8192, "other fields must survive adaptation");
        assert!(
            rx.recv_timeout(std::time::Duration::from_millis(300)).is_err(),
            "adaptation must send exactly one extra request"
        );
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_captures_finish_reason() {
        let r = parse_chat_response(
            r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"length"}]}"#,
        )
        .unwrap();
        assert_eq!(r.finish_reason.as_deref(), Some("length"));
        let r2 = parse_chat_response(
            r#"{"choices":[{"message":{"content":"hi","tool_calls":[]}}]}"#,
        )
        .unwrap();
        assert_eq!(r2.finish_reason, None);
        assert_eq!(AssistantReply::text("x").finish_reason, None);
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_accepts_legacy_function_call() {
        // Older chat endpoints answer with the deprecated single
        // message.function_call {name, arguments} instead of
        // tool_calls. Parse it into the same ToolCall shape (empty
        // id: send-side sanitize assigns a synthetic one) so the
        // loop executes it instead of treating the reply as text.
        // Modern tool_calls win when both are present; nameless
        // legacy calls drop like nameless tool_calls.
        let r = parse_chat_response(
            r#"{"choices":[{"message":{"content":"","function_call":{"name":"read_file","arguments":"{\"path\":\"a.txt\"}"}},"finish_reason":"function_call"}]}"#,
        )
        .unwrap();
        assert_eq!(r.tool_calls.len(), 1, "{r:?}");
        assert_eq!(r.tool_calls[0].name, "read_file");
        assert_eq!(r.tool_calls[0].arguments, r#"{"path":"a.txt"}"#);
        assert_eq!(r.tool_calls[0].id, "");
        let r2 = parse_chat_response(
            r#"{"choices":[{"message":{"content":"","function_call":{"name":"read_file","arguments":{"path":"b.txt"}}},"finish_reason":"function_call"}]}"#,
        )
        .unwrap();
        assert_eq!(r2.tool_calls.len(), 1, "{r2:?}");
        assert_eq!(r2.tool_calls[0].arguments, r#"{"path":"b.txt"}"#);
        let r3 = parse_chat_response(
            r#"{"choices":[{"message":{"content":"","tool_calls":[{"id":"c1","type":"function","function":{"name":"read_file","arguments":"{\"path\":\"a.txt\"}"}}],"function_call":{"name":"write_file","arguments":"{}"}},"finish_reason":"tool_calls"}]}"#,
        )
        .unwrap();
        assert_eq!(r3.tool_calls.len(), 1, "{r3:?}");
        assert_eq!(r3.tool_calls[0].name, "read_file");
        let r4 = parse_chat_response(
            r#"{"choices":[{"message":{"content":"","function_call":{"name":"","arguments":"{}"}},"finish_reason":"function_call"}]}"#,
        )
        .unwrap();
        assert!(r4.tool_calls.is_empty(), "{r4:?}");
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_accepts_custom_tool_calls() {
        // Custom/free-form tool calls carry {name, input} instead
        // of function{name, arguments}: chat shape nests them
        // under custom{}, Responses-style entries put name/input/
        // call_id at the top level. Parse both into the same
        // ToolCall shape so they execute instead of dropping as
        // nameless; nameless custom calls still drop.
        let r = parse_chat_response(
            r#"{"choices":[{"message":{"content":"","tool_calls":[{"id":"c1","type":"custom","custom":{"name":"run_shell","input":"cargo test"}}]},"finish_reason":"tool_calls"}]}"#,
        )
        .unwrap();
        assert_eq!(r.tool_calls.len(), 1, "{r:?}");
        assert_eq!(r.tool_calls[0].name, "run_shell");
        assert_eq!(r.tool_calls[0].arguments, "cargo test");
        assert_eq!(r.tool_calls[0].id, "c1");
        let r2 = parse_chat_response(
            r#"{"choices":[{"message":{"content":"","tool_calls":[{"type":"custom_tool_call","call_id":"call_9","name":"code_exec","input":"print(1)"}]},"finish_reason":"tool_calls"}]}"#,
        )
        .unwrap();
        assert_eq!(r2.tool_calls.len(), 1, "{r2:?}");
        assert_eq!(r2.tool_calls[0].name, "code_exec");
        assert_eq!(r2.tool_calls[0].arguments, "print(1)");
        assert_eq!(r2.tool_calls[0].id, "call_9");
        let r3 = parse_chat_response(
            r#"{"choices":[{"message":{"content":"","tool_calls":[{"id":"c3","type":"custom","custom":{"name":"read_file","input":{"path":"a.txt"}}}]},"finish_reason":"tool_calls"}]}"#,
        )
        .unwrap();
        assert_eq!(r3.tool_calls.len(), 1, "{r3:?}");
        assert_eq!(r3.tool_calls[0].arguments, r#"{"path":"a.txt"}"#);
        let r4 = parse_chat_response(
            r#"{"choices":[{"message":{"content":"","tool_calls":[{"id":"c4","type":"custom","custom":{"name":"","input":"x"}}]},"finish_reason":"tool_calls"}]}"#,
        )
        .unwrap();
        assert!(r4.tool_calls.is_empty(), "{r4:?}");
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_maps_refusal_to_content_filter() {
        // Refusals arrive as message.refusal (or a refusal content
        // part) with empty content and finish_reason=stop. Without
        // mapping they read as generic empty glitches and the loop
        // nudges them up to six times. Surface the refusal text as
        // content and mark finish_reason=content_filter so the
        // loop's filtered-reply handling (abort/disclose) applies.
        let r = parse_chat_response(
            r#"{"choices":[{"message":{"content":"","refusal":"I cannot help with that."},"finish_reason":"stop"}]}"#,
        )
        .unwrap();
        assert_eq!(r.content, "I cannot help with that.");
        assert_eq!(r.finish_reason.as_deref(), Some("content_filter"), "{r:?}");
        let r2 = parse_chat_response(
            r#"{"choices":[{"message":{"content":[{"type":"refusal","refusal":"Nope, cannot."}]},"finish_reason":"stop"}]}"#,
        )
        .unwrap();
        assert_eq!(r2.content, "Nope, cannot.");
        assert_eq!(r2.finish_reason.as_deref(), Some("content_filter"), "{r2:?}");
        // Null refusal and ordinary content stay untouched.
        let r3 = parse_chat_response(
            r#"{"choices":[{"message":{"content":"hi","refusal":null},"finish_reason":"stop"}]}"#,
        )
        .unwrap();
        assert_eq!(r3.content, "hi");
        assert_eq!(r3.finish_reason.as_deref(), Some("stop"));
        // A refusal alongside real tool calls does not hijack the
        // finish reason: the calls still execute.
        let r4 = parse_chat_response(
            r#"{"choices":[{"message":{"content":"","refusal":"partial no","tool_calls":[{"id":"c1","type":"function","function":{"name":"read_file","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}"#,
        )
        .unwrap();
        assert_eq!(r4.tool_calls.len(), 1, "{r4:?}");
        assert_eq!(r4.finish_reason.as_deref(), Some("tool_calls"));
    }

    #[cfg(feature = "http")]
    #[test]
    fn length_exhausted_empty_retries_without_reasoning() {
        // Cycle 238 probe: reasoning-max can still exhaust even a
        // large budget (finish=length, empty content). The provider
        // must retry once WITHOUT the reasoning request (visible
        // content over silent thinking) and keep usage accounting
        // honest across both attempts. Non-reasoning models never
        // retry this way (their payload/behavior is unchanged).
        use std::io::{Read as _, Write as _};
        fn serve(responses: Vec<String>) -> (u16, std::sync::mpsc::Receiver<Vec<Vec<u8>>>) {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let (tx, rx) = std::sync::mpsc::channel();
            let total = responses.len();
            std::thread::spawn(move || {
                listener
                    .set_nonblocking(false)
                    .ok();
                let mut bodies = Vec::new();
                for resp_body in &responses {
                    let _ = listener.set_nonblocking(true);
                    let mut sock = loop {
                        match listener.accept() {
                            Ok((s, _)) => break s,
                            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                std::thread::sleep(std::time::Duration::from_millis(50));
                                continue;
                            }
                            Err(_) => return,
                        }
                    };
                    let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                    let mut raw = Vec::new();
                    let mut buf = [0u8; 8192];
                    let header_end = loop {
                        match sock.read(&mut buf) {
                            Ok(0) | Err(_) => break None,
                            Ok(n) => {
                                raw.extend_from_slice(&buf[..n]);
                                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                                    break Some(pos + 4);
                                }
                            }
                        }
                    };
                    if let Some(hend) = header_end {
                        let head = String::from_utf8_lossy(&raw[..hend]).to_lowercase();
                        let clen: usize = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse().ok())
                            .unwrap_or(0);
                        while raw.len() < hend + clen {
                            match sock.read(&mut buf) {
                                Ok(0) | Err(_) => break,
                                Ok(n) => raw.extend_from_slice(&buf[..n]),
                            }
                        }
                        bodies.push(raw[hend..hend + clen].to_vec());
                    }
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n{}",
                        resp_body.len(),
                        resp_body
                    );
                    let _ = sock.write_all(resp.as_bytes());
                    let _ = sock.flush();
                }
                let _ = tx.send(bodies);
                let _ = total;
            });
            (port, rx)
        }
        let length_empty = r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"length"}],"usage":{"prompt_tokens":100,"completion_tokens":16000,"total_tokens":16100}}"#.to_string();
        let recovered = r#"{"choices":[{"message":{"content":"recovered","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}}"#.to_string();

        // Reasoning-max model: first reply length+empty -> retry
        // without reasoning -> recovered content, summed usage.
        let (port, rx) = serve(vec![length_empty.clone(), recovered.clone()]);
        let provider = HttpProvider {
            endpoint: format!("http://127.0.0.1:{port}/chat"),
            model: "meta/muse-ember-1.1:free".to_string(),
            api_key: "test-key".to_string(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let reply = provider
            .chat(&[Message::user("hi")], &[])
            .expect("retry must recover");
        assert_eq!(reply.content, "recovered");
        assert_eq!(reply.finish_reason.as_deref(), Some("stop"));
        assert_eq!(reply.completion_tokens, 16005, "usage must sum both attempts");
        let bodies = rx
            .recv_timeout(std::time::Duration::from_secs(15))
            .expect("server must report captured bodies");
        assert_eq!(bodies.len(), 2, "expected exactly 2 attempts");
        let first: serde_json::Value = serde_json::from_slice(&bodies[0]).unwrap();
        let second: serde_json::Value = serde_json::from_slice(&bodies[1]).unwrap();
        assert_eq!(first["reasoning"]["effort"], "max");
        assert!(second.get("reasoning").is_none(), "retry must drop reasoning: {second}");

        // Non-reasoning model: length+empty returned as-is, no retry.
        let (port, rx) = serve(vec![length_empty]);
        let provider = HttpProvider {
            endpoint: format!("http://127.0.0.1:{port}/chat"),
            model: "stealth/tinsel-alpha".to_string(),
            api_key: "test-key".to_string(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let reply = provider
            .chat(&[Message::user("hi")], &[])
            .expect("non-reasoning length reply must pass through");
        assert_eq!(reply.content, "");
        assert_eq!(reply.finish_reason.as_deref(), Some("length"));
        let bodies = rx
            .recv_timeout(std::time::Duration::from_secs(15))
            .expect("server must report captured bodies");
        assert_eq!(bodies.len(), 1, "non-reasoning model must not retry");
    }

    #[cfg(feature = "http")]
    #[test]
    fn reasoning_drop_is_sticky_across_turns() {
        // Cycles 577/578 live evidence: a reasoning-max model
        // trapped in silent thinking returned empty replies
        // turn after turn, each re-requesting reasoning and
        // burning ~32k reasoning tokens (~197k per attempt).
        // The per-call length retry is not enough: once a
        // reasoning-sent reply comes back empty (length-
        // exhausted, or stop with reasoning tokens spent and
        // nothing said), later turns on the same provider
        // must not request reasoning again.
        use std::io::{Read as _, Write as _};
        fn serve(responses: Vec<String>) -> (u16, std::sync::mpsc::Receiver<Vec<Vec<u8>>>) {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut bodies = Vec::new();
                for resp_body in &responses {
                    let _ = listener.set_nonblocking(true);
                    let mut sock = loop {
                        match listener.accept() {
                            Ok((s, _)) => break s,
                            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                std::thread::sleep(std::time::Duration::from_millis(50));
                                continue;
                            }
                            Err(_) => return,
                        }
                    };
                    let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                    let mut raw = Vec::new();
                    let mut buf = [0u8; 8192];
                    let header_end = loop {
                        match sock.read(&mut buf) {
                            Ok(0) | Err(_) => break None,
                            Ok(n) => {
                                raw.extend_from_slice(&buf[..n]);
                                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                                    break Some(pos + 4);
                                }
                            }
                        }
                    };
                    if let Some(hend) = header_end {
                        let head = String::from_utf8_lossy(&raw[..hend]).to_lowercase();
                        let clen: usize = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse().ok())
                            .unwrap_or(0);
                        while raw.len() < hend + clen {
                            match sock.read(&mut buf) {
                                Ok(0) | Err(_) => break,
                                Ok(n) => raw.extend_from_slice(&buf[..n]),
                            }
                        }
                        bodies.push(raw[hend..hend + clen].to_vec());
                    }
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n{}",
                        resp_body.len(),
                        resp_body
                    );
                    let _ = sock.write_all(resp.as_bytes());
                    let _ = sock.flush();
                }
                let _ = tx.send(bodies);
            });
            (port, rx)
        }
        let muse = "meta/muse-ember-1.1:free".to_string();
        let length_empty = r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"length"}],"usage":{"prompt_tokens":100,"completion_tokens":16000,"reasoning_tokens":15900,"total_tokens":16100}}"#.to_string();
        let empty_stop = r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":0,"total_tokens":100}}"#.to_string();
        let recovered = r#"{"choices":[{"message":{"content":"recovered","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}}"#.to_string();
        let recovered2 = r#"{"choices":[{"message":{"content":"again-with-reasoning","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":4,"total_tokens":104}}"#.to_string();

        // Scenario A: length-exhausted turn 1 (retry also
        // empty), turn 2 must not re-request reasoning.
        let (port, rx) = serve(vec![length_empty, empty_stop, recovered, recovered2]);
        let provider = HttpProvider {
            endpoint: format!("http://127.0.0.1:{port}/chat"),
            model: muse.clone(),
            api_key: "test-key".to_string(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let r1 = provider.chat(&[Message::user("hi")], &[]).expect("turn 1 answers");
        assert_eq!(r1.content, "", "turn 1 stays empty (observed behavior)");
        assert_eq!(r1.completion_tokens, 16000, "turn 1 usage sums both attempts");
        assert!(provider.reasoning_dropped(), "sticky flag must read back through the trait");
        let r2 = provider.chat(&[Message::user("again")], &[]).expect("turn 2 answers");
        assert_eq!(r2.content, "recovered");
        // Scenario A2 (cycle 589): reset (the /clear path)
        // re-enables reasoning for a fresh conversation; a
        // re-trap on a later turn would simply re-drop it.
        provider.reset_reasoning_drop();
        assert!(!provider.reasoning_dropped(), "reset must clear the sticky flag");
        let r3 = provider.chat(&[Message::user("third")], &[]).expect("turn 3 answers");
        assert_eq!(r3.content, "again-with-reasoning");
        let bodies = rx.recv_timeout(std::time::Duration::from_secs(15)).expect("bodies");
        assert_eq!(bodies.len(), 4, "expected 4 requests");
        let v: Vec<serde_json::Value> = bodies.iter().map(|b| serde_json::from_slice(b).unwrap()).collect();
        assert_eq!(v[0]["reasoning"]["effort"], "max", "turn 1 attempt 1 asks reasoning");
        assert!(v[1].get("reasoning").is_none(), "turn 1 retry drops reasoning: {}", v[1]);
        assert!(v[2].get("reasoning").is_none(), "turn 2 must stay dropped (sticky): {}", v[2]);
        assert_eq!(v[3]["reasoning"]["effort"], "max", "turn 3 after reset re-requests reasoning: {}", v[3]);

        // Scenario B: silent-thinking stop (empty content,
        // reasoning tokens spent, finish=stop) also drops.
        let stop_silent = r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5000,"reasoning_tokens":4990,"total_tokens":5100}}"#.to_string();
        let back = r#"{"choices":[{"message":{"content":"back","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":3,"total_tokens":103}}"#.to_string();
        let (port, rx) = serve(vec![stop_silent, back]);
        let provider = HttpProvider {
            endpoint: format!("http://127.0.0.1:{port}/chat"),
            model: muse,
            api_key: "test-key".to_string(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let r1 = provider.chat(&[Message::user("hi")], &[]).expect("turn 1 answers");
        assert_eq!(r1.content, "", "silent stop returned as-is");
        assert!(provider.reasoning_dropped(), "silent-stop drop must read back through the trait");
        let r2 = provider.chat(&[Message::user("again")], &[]).expect("turn 2 answers");
        assert_eq!(r2.content, "back");
        let bodies = rx.recv_timeout(std::time::Duration::from_secs(15)).expect("bodies");
        assert_eq!(bodies.len(), 2, "expected 2 requests (no in-call retry on stop)");
        let v: Vec<serde_json::Value> = bodies.iter().map(|b| serde_json::from_slice(b).unwrap()).collect();
        assert_eq!(v[0]["reasoning"]["effort"], "max", "turn 1 asks reasoning");
        assert!(v[1].get("reasoning").is_none(), "turn 2 must drop reasoning (sticky): {}", v[1]);
    }

    #[cfg(feature = "http")]
    #[test]
    fn empty_endpoint_fails_fast_with_named_error() {
        // An empty/whitespace endpoint (misconfigured env/CLI)
        // used to burn 3 ureq attempts with backoff before an
        // opaque transport error. Refuse immediately by name.
        // The elapsed bound is deliberately loose (10s, cycle
        // 422): the named-error assertion is the real pin, and
        // a 2s wall-clock bound flakes under parallel load.
        for endpoint in ["", "   "] {
            let p = HttpProvider {
                endpoint: endpoint.to_string(),
                model: "m".into(),
                api_key: "test-key".into(),
                drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                max_output_tokens: 0,
                temperature: 0.0,
            };
            let started = std::time::Instant::now();
            let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
            assert!(err.contains("empty endpoint"), "{err}");
            assert!(
                started.elapsed() < std::time::Duration::from_secs(10),
                "empty endpoint must fail fast, took {:?}",
                started.elapsed()
            );
        }
    }

    #[cfg(feature = "http")]
    #[test]
    fn empty_model_or_key_fails_fast_with_named_error() {
        // Same shape as the empty-endpoint guard (cycle 252): an
        // empty model earns an opaque 400 after 3 attempts, an
        // empty key an opaque 401. Refuse immediately by name.
        let cases: Vec<(HttpProvider, &str)> = vec![
            (
                HttpProvider {
                    endpoint: "https://example.invalid/v1/chat/completions".into(),
                    model: "  ".into(),
                    api_key: "test-key".into(),
                    drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                    max_output_tokens: 0,
                    temperature: 0.0,
                },
                "empty model",
            ),
            (
                HttpProvider {
                    endpoint: "https://example.invalid/v1/chat/completions".into(),
                    model: "some-model".into(),
                    api_key: " ".into(),
                    drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                    max_output_tokens: 0,
                    temperature: 0.0,
                },
                "empty api key",
            ),
        ];
        for (p, needle) in cases {
            let started = std::time::Instant::now();
            let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
            assert!(err.contains(needle), "{err}");
            assert!(
                started.elapsed() < std::time::Duration::from_secs(10),
                "empty config must fail fast, took {:?}",
                started.elapsed()
            );
        }
    }

    #[cfg(feature = "http")]
    #[test]
    fn schemeless_endpoint_fails_fast_with_named_error() {
        // Same shape as the empty-value guards: a schemeless
        // endpoint burns all ureq attempts on URL errors before
        // an opaque failure. Refuse immediately by name.
        for endpoint in ["127.0.0.1:9/chat", "example.com/chat", "ftp://x/chat"] {
            let p = HttpProvider {
                endpoint: endpoint.to_string(),
                model: "some-model".into(),
                api_key: "test-key".into(),
                drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                max_output_tokens: 0,
                temperature: 0.0,
            };
            let started = std::time::Instant::now();
            let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
            assert!(err.contains("http://"), "endpoint {endpoint}: {err}");
            assert!(
                started.elapsed() < std::time::Duration::from_secs(10),
                "schemeless endpoint must fail fast, took {:?}",
                started.elapsed()
            );
        }
    }

    #[cfg(feature = "http")]
    #[test]
    fn hostless_or_spaced_endpoint_fails_fast() {
        // Same seam as cycles 252-254: scheme present but no host
        // ("http://") or embedded whitespace ("https://exa mple")
        // otherwise burns all ureq attempts on URL errors.
        for endpoint in ["http://", "https://", "https://exam ple.com/chat", "http://exa mple"] {
            let p = HttpProvider {
                endpoint: endpoint.to_string(),
                model: "some-model".into(),
                api_key: "test-key".into(),
                drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                max_output_tokens: 0,
                temperature: 0.0,
            };
            let started = std::time::Instant::now();
            let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
            assert!(err.contains("malformed endpoint"), "endpoint {endpoint}: {err}");
            assert!(
                started.elapsed() < std::time::Duration::from_secs(10),
                "malformed endpoint must fail fast, took {:?}",
                started.elapsed()
            );
        }
    }

    #[cfg(feature = "http")]
    #[test]
    fn empty_host_endpoint_fails_fast() {
        // Scheme and non-empty rest are not enough: "http:///path"
        // and "http://?q" have an empty host part and earn opaque
        // ureq URL errors after all retries.
        for endpoint in ["http:///path", "http://?q=1", "https://#frag"] {
            let p = HttpProvider {
                endpoint: endpoint.to_string(),
                model: "some-model".into(),
                api_key: "test-key".into(),
                drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                max_output_tokens: 0,
                temperature: 0.0,
            };
            let started = std::time::Instant::now();
            let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
            assert!(err.contains("malformed endpoint"), "endpoint {endpoint}: {err}");
            assert!(
                started.elapsed() < std::time::Duration::from_secs(10),
                "empty-host endpoint must fail fast, took {:?}",
                started.elapsed()
            );
        }
    }

    #[cfg(feature = "http")]
    #[test]
    fn spaced_model_fails_fast_with_named_error() {
        // Model ids never contain whitespace; "my model" otherwise
        // earns an opaque provider 400 after all retry attempts.
        for model in ["my model", "model\tv2", "a b/c"] {
            let p = HttpProvider {
                endpoint: "https://example.invalid/v1/chat/completions".into(),
                model: model.to_string(),
                api_key: "test-key".into(),
                drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                max_output_tokens: 0,
                temperature: 0.0,
            };
            let started = std::time::Instant::now();
            let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
            assert!(err.contains("malformed model"), "model {model}: {err}");
            assert!(
                started.elapsed() < std::time::Duration::from_secs(10),
                "spaced model must fail fast, took {:?}",
                started.elapsed()
            );
        }
    }

    #[cfg(feature = "http")]
    #[test]
    fn spaced_api_key_fails_fast_with_named_error() {
        // clean_api_key trims ends but keeps interior whitespace
        // verbatim; such a key otherwise earns an opaque 401
        // after all retry attempts.
        for key in ["test key", "key\tv2", "a b c"] {
            let p = HttpProvider {
                endpoint: "https://example.invalid/v1/chat/completions".into(),
                model: "some-model".into(),
                api_key: key.to_string(),
                drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                max_output_tokens: 0,
                temperature: 0.0,
            };
            let started = std::time::Instant::now();
            let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
            assert!(err.contains("malformed api key"), "key {key}: {err}");
            assert!(
                started.elapsed() < std::time::Duration::from_secs(10),
                "spaced key must fail fast, took {:?}",
                started.elapsed()
            );
        }
    }

    #[cfg(feature = "http")]
    #[test]
    fn empty_host_before_port_fails_fast() {
        // The host part must itself be non-empty: ":8080" port-only,
        // "@" userinfo-only, and "[]" empty brackets otherwise earn
        // opaque ureq URL errors after all retries.
        for endpoint in ["http://:8080/chat", "http://@/chat", "http://[]/chat", "http://user@:8080/"] {
            let p = HttpProvider {
                endpoint: endpoint.to_string(),
                model: "some-model".into(),
                api_key: "test-key".into(),
                drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                max_output_tokens: 0,
                temperature: 0.0,
            };
            let started = std::time::Instant::now();
            let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
            assert!(err.contains("malformed endpoint"), "endpoint {endpoint}: {err}");
            assert!(
                started.elapsed() < std::time::Duration::from_secs(10),
                "empty-host endpoint must fail fast, took {:?}",
                started.elapsed()
            );
        }
        // Valid bracketed IPv6 shape must NOT be refused by the guard
        // (it proceeds to a real connection attempt and fails there).
        let p = HttpProvider {
            endpoint: "http://[::1]:9/chat".into(),
            model: "some-model".into(),
            api_key: "test-key".into(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
        assert!(!err.contains("malformed endpoint"), "valid IPv6 endpoint refused: {err}");
    }

    #[cfg(feature = "http")]
    #[test]
    fn bad_port_endpoint_fails_fast() {
        // Non-numeric or empty ports pass the host check but earn
        // opaque ureq URL errors after all retries.
        for endpoint in [
            "http://127.0.0.1:abc/chat",
            "http://127.0.0.1:/chat",
            "http://[::1]:x/chat",
        ] {
            let p = HttpProvider {
                endpoint: endpoint.to_string(),
                model: "some-model".into(),
                api_key: "test-key".into(),
                drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                max_output_tokens: 0,
                temperature: 0.0,
            };
            let started = std::time::Instant::now();
            let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
            assert!(err.contains("malformed endpoint"), "endpoint {endpoint}: {err}");
            assert!(
                started.elapsed() < std::time::Duration::from_secs(10),
                "bad-port endpoint must fail fast, took {:?}",
                started.elapsed()
            );
        }
        // Numeric port must NOT be refused by the guard (real
        // connection attempt to a refused loopback port).
        let p = HttpProvider {
            endpoint: "http://127.0.0.1:9/chat".into(),
            model: "some-model".into(),
            api_key: "test-key".into(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
        assert!(!err.contains("malformed endpoint"), "valid numeric port refused: {err}");
    }

    #[cfg(feature = "http")]
    #[test]
    fn out_of_range_port_fails_fast() {
        // Numeric but impossible ports (>65535) pass the digit
        // check yet earn opaque ureq URL errors after retries.
        for endpoint in ["http://127.0.0.1:99999/chat", "http://127.0.0.1:65536/chat", "http://[::1]:70000/chat"] {
            let p = HttpProvider {
                endpoint: endpoint.to_string(),
                model: "some-model".into(),
                api_key: "test-key".into(),
                drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                max_output_tokens: 0,
                temperature: 0.0,
            };
            let started = std::time::Instant::now();
            let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
            assert!(err.contains("malformed endpoint"), "endpoint {endpoint}: {err}");
            assert!(
                started.elapsed() < std::time::Duration::from_secs(10),
                "out-of-range port must fail fast, took {:?}",
                started.elapsed()
            );
        }
        // Boundary valid port must NOT be refused by the guard.
        let p = HttpProvider {
            endpoint: "http://127.0.0.1:65535/chat".into(),
            model: "some-model".into(),
            api_key: "test-key".into(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
        assert!(!err.contains("malformed endpoint"), "valid max port refused: {err}");
    }

    #[cfg(feature = "http")]
    #[test]
    fn control_chars_in_config_fail_fast() {
        // Control characters (other than the whitespace already
        // guarded) in endpoint/model/key pass every shape check
        // and earn opaque ureq header/URL errors after retries.
        let cases: Vec<(HttpProvider, &str)> = vec![
            (
                HttpProvider {
                    endpoint: "https://exa\u{1}mple.com/chat".into(),
                    model: "some-model".into(),
                    api_key: "test-key".into(),
                    drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                    max_output_tokens: 0,
                    temperature: 0.0,
                },
                "malformed endpoint",
            ),
            (
                HttpProvider {
                    endpoint: "https://example.invalid/chat".into(),
                    model: "mo\u{2}del".into(),
                    api_key: "test-key".into(),
                    drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                    max_output_tokens: 0,
                    temperature: 0.0,
                },
                "malformed model",
            ),
            (
                HttpProvider {
                    endpoint: "https://example.invalid/chat".into(),
                    model: "some-model".into(),
                    api_key: "te\u{7}st".into(),
                    drop_reasoning: std::sync::atomic::AtomicBool::new(false),
                    max_output_tokens: 0,
                    temperature: 0.0,
                },
                "malformed api key",
            ),
        ];
        for (p, needle) in cases {
            let started = std::time::Instant::now();
            let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
            assert!(err.contains(needle), "{err}");
            assert!(
                started.elapsed() < std::time::Duration::from_secs(10),
                "control-char config must fail fast, took {:?}",
                started.elapsed()
            );
        }
    }

    #[test]
    fn endpoint_sendable_matches_chat_guards() {
        // Shared predicate (doctor effort claim mirrors http_chat):
        // valid shapes sendable, every guarded shape not.
        for good in [
            "https://openrouter.ai/api/v1/chat/completions",
            "http://127.0.0.1:9/chat",
            "http://[::1]:65535/chat",
            "HTTPS://EXAMPLE.COM/v1",
        ] {
            assert!(endpoint_sendable(good), "should send: {good}");
        }
        for bad in [
            "",
            "   ",
            "example.com/chat",
            "ftp://x/chat",
            "http://",
            "http:///path",
            "http://?q=1",
            "http://:8080/chat",
            "http://@/chat",
            "http://[]/chat",
            "https://exam ple.com/chat",
            "http://host:abc/chat",
            "http://host:/chat",
            "http://host:99999/chat",
            "https://exa\u{1}mple.com/chat",
        ] {
            assert!(!endpoint_sendable(bad), "should refuse: {bad:?}");
        }
    }

    #[test]
    fn api_key_sendable_matches_chat_guards() {
        // Shared predicate (doctor effort claim mirrors http_chat):
        // trimmed non-empty with no whitespace/control anywhere.
        for good in ["test-key", "test-key-abc123", "a"] {
            assert!(api_key_sendable(good), "should send: {good}");
        }
        for bad in ["", "   ", "test key", "key\tv2", "te\u{7}st", "a b c"] {
            assert!(!api_key_sendable(bad), "should refuse: {bad:?}");
        }
        // End-trimmed keys (the clean_api_key shape) send.
        assert!(api_key_sendable("  padded-key  "));
    }

    #[test]
    fn model_sendable_matches_chat_guards() {
        for good in ["meta/muse-ember-1.1:free", "stealth/tinsel-alpha", "a"] {
            assert!(model_sendable(good), "should send: {good}");
        }
        for bad in ["", "   ", "my model", "model\tv2", "mo\u{2}del"] {
            assert!(!model_sendable(bad), "should refuse: {bad:?}");
        }
        assert!(model_sendable("  padded/model  "));
    }

    #[test]
    fn openrouter_session_id_is_host_gated_and_stable() {
        // Sticky routing (provider caching docs): a session_id
        // pins multi-turn requests to one provider endpoint.
        // It is sent only when the endpoint host is exactly
        // openrouter.ai - lookalike hosts and userinfo tricks
        // must never receive it, and non-OpenRouter payloads
        // stay byte-identical to the historical shape.
        let some = openrouter_session_id("https://openrouter.ai/api/v1/chat/completions");
        assert!(some.is_some(), "openrouter endpoint must get a session id");
        let sid = some.unwrap();
        assert!(!sid.is_empty() && sid.len() <= 256, "session id shape: {sid}");
        assert_eq!(
            openrouter_session_id("http://openrouter.ai:443/chat").as_deref(),
            Some(sid.as_str()),
            "session id must be stable per process"
        );
        for ep in [
            "https://openrouter.ai.evil.com/chat",
            "https://evilopenrouter.ai/chat",
            "https://openrouter.ai@evil.com/chat",
            "http://127.0.0.1:9999/chat",
            "openrouter.ai/chat",
            "",
        ] {
            assert_eq!(openrouter_session_id(ep), None, "host gate failed for {ep}");
        }
    }

    #[test]
    fn openrouter_session_id_host_gate_edges() {
        // Host-gate edge pins (cycle 726 supplement): the
        // session id sticks only for the exact
        // openrouter.ai authority (case-insensitive), with
        // userinfo stripped by last-@ and port ignored;
        // subdomains, trailing-dot hosts, whitespace and
        // scheme-less spellings never receive it. The id
        // itself is process-stable and pid-prefixed.
        let sid = openrouter_session_id("https://openrouter.ai/api/v1/chat/completions")
            .expect("canonical endpoint gets a session id");
        assert!(
            sid.starts_with(&format!("autobuild-{}-", std::process::id())),
            "session id shape: {sid}"
        );
        for ep in [
            "HTTPS://OPENROUTER.AI/api",              // case-insensitive scheme+host
            "https://user@openrouter.ai/api",          // userinfo, real host after @
            "https://user:pass@openrouter.ai:8443/api",
            "https://@openrouter.ai/api",              // empty userinfo still yields host
            "https://openrouter.ai:abc/api",           // port text ignored by the gate
            "https://openrouter.ai",                   // no path
        ] {
            assert_eq!(
                openrouter_session_id(ep).as_deref(),
                Some(sid.as_str()),
                "must pin for {ep}"
            );
        }
        for ep in [
            "https://api.openrouter.ai/api",   // subdomain is a different host
            "https://openrouter.ai./api",      // trailing dot is a different host
            "https:// openrouter.ai/api",      // leading space in authority
            "https://openrouter.ai /api",
            "https:///api",                    // empty authority
            "//openrouter.ai/api",             // scheme-relative: no :// split hit
            "https://openrouter.ai@evil.com@openrouter.ai.evil.com/",
            "https://127.0.0.1@openrouter.ai.evil.com/",
        ] {
            assert_eq!(openrouter_session_id(ep), None, "must not pin for {ep}");
        }
    }

    #[test]
    fn tool_definitions_document_boundaries() {
        // Anthropic ACI guidance (Building effective agents,
        // Appendix 2): tool definitions deserve prompt-level
        // care - boundaries, format requirements, and behavior
        // limits stated where the model will see them.
        let defs = tool_definitions();
        let find = |name: &str| {
            defs.iter()
                .find(|d| d.name == name)
                .unwrap_or_else(|| panic!("missing tool {name}"))
        };
        let grep = find("grep");
        assert!(grep.description.contains("Case-sensitive"), "{}", grep.description);
        assert!(grep.description.contains("not a regex"), "{}", grep.description);
        assert!(grep.description.contains("[skipped"), "{}", grep.description);
        let write = find("write_file");
        assert!(write.parameters.contains("Workspace-relative"), "{}", write.parameters);
        assert!(write.parameters.contains("Full new file content"), "{}", write.parameters);
        let spawn = find("spawn_subagent");
        assert!(spawn.description.contains("cannot spawn subagents"), "{}", spawn.description);
        assert!(spawn.description.contains("IS counted in parent token accounting"), "{}", spawn.description);
        let shell = find("run_shell");
        assert!(shell.description.contains("Output is truncated"), "{}", shell.description);
        assert!(shell.description.contains("timeout"), "{}", shell.description);
        let list = find("list_files");
        assert!(list.description.contains("directories end with '/'"), "{}", list.description);
        // Detail pass (define-tools guidance: what the tool
        // returns and where its boundaries are): returns/caveats
        // the model only learns by failing today must be stated.
        let read = find("read_file");
        assert!(read.description.contains("Binary"), "{}", read.description);
        assert!(read.description.contains("run_shell"), "{}", read.description);
        assert!(list.description.contains("sorted"), "{}", list.description);
        assert!(list.description.contains("marker"), "{}", list.description);
        assert!(write.description.contains("approval"), "{}", write.description);
        assert!(write.description.contains("parent"), "{}", write.description);
        assert!(shell.description.contains("[exit N]"), "{}", shell.description);
        // Every mutating tool states its approval boundary where
        // the model picks tools (edit was the silent one), and
        // result-shape facts added since must be documented:
        // the [stderr] section label and the past-EOF read
        // marker are otherwise learned only by hitting them.
        let edit = find("edit_file");
        assert!(edit.description.contains("approval"), "{}", edit.description);
        let append = find("append_file");
        assert!(append.description.contains("approval"), "{}", append.description);
        assert!(shell.description.contains("[stderr]"), "{}", shell.description);
        assert!(read.description.contains("past end"), "{}", read.description);
        // Every schema property carries a description (define-
        // tools guidance: the poor example omits it and leaves
        // the model guessing). edit path/replace and grep
        // pattern were the bare ones.
        assert!(
            edit.parameters.contains("\"path\":{\"type\":\"string\",\"description\":\"Workspace-relative path\"}"),
            "edit path undescribed: {}",
            edit.parameters
        );
        assert!(
            edit.parameters.contains("\"replace\":{\"type\":\"string\",\"description\":\"Text substituted"),
            "edit replace undescribed: {}",
            edit.parameters
        );
        assert!(
            grep.parameters.contains("\"pattern\":{\"type\":\"string\",\"description\":\"Literal"),
            "grep pattern undescribed: {}",
            grep.parameters
        );
        // Closed object schemas: structured-output/tool schemas
        // declare additionalProperties:false so unknown argument
        // names are outside the contract, not silently tolerated.
        for def in &defs {
            assert!(
                def.parameters.contains("\"additionalProperties\":false"),
                "{} schema is open: {}",
                def.name,
                def.parameters
            );
        }
    }

    #[cfg(feature = "http")]
    #[test]
    fn tool_parameters_schemas_parse_as_json() {
        // Schema-validity guard (cycle 871, after the cycle-870
        // malformed grep schema broke tools/list): every
        // tool's raw parameters string must parse as strict
        // JSON with the expected top-level shape, so a stray
        // brace or quote in a hand-written schema fails here
        // instead of at MCP clients or the chat payload.
        let defs = tool_definitions();
        assert_eq!(defs.len(), 18);
        for def in &defs {
            let v: serde_json::Value =
                serde_json::from_str(&def.parameters).unwrap_or_else(|e| {
                    panic!("{} parameters do not parse: {e}\n{}", def.name, def.parameters)
                });
            assert_eq!(v["type"], "object", "{}", def.name);
            assert!(v["properties"].is_object(), "{}", def.name);
            assert_eq!(v["additionalProperties"], false, "{}", def.name);
        }
        let grep = defs.iter().find(|d| d.name == "grep").unwrap();
        let gv: serde_json::Value = serde_json::from_str(&grep.parameters).unwrap();
        assert_eq!(gv["properties"].as_object().unwrap().len(), 25);
        assert!(gv["properties"].get("regex").is_some());
        assert!(gv["properties"].get("word").is_some());
        assert!(gv["properties"].get("suppress_filename").is_some());
    }

    #[cfg(feature = "http")]
    #[test]
    fn error_body_readback_is_bounded() {
        // Error bodies are displayed capped at 500 chars, but were
        // read with into_string() (up to ureq's 10MiB limit) first:
        // a drip-feed 500 body blocks the read until CL satisfied
        // or timeout. Readback must take only a bounded prefix
        // and return promptly (retries included).
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..3 {
                let Ok((mut sock, _)) = listener.accept() else {
                    return;
                };
                // Per-connection thread: retries must not queue
                // behind a held-open drip-feed connection.
                std::thread::spawn(move || {
                    let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                    let mut buf = [0u8; 8192];
                    let _ = sock.read(&mut buf);
                    let head = "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 3000000\r\nContent-Type: text/plain\r\n\r\n";
                    if sock.write_all(head.as_bytes()).is_err() {
                        return;
                    }
                    if sock.write_all(&vec![b'x'; 65_536]).is_err() {
                        return;
                    }
                    let _ = sock.flush();
                    // Hold open without the remaining body: an
                    // unbounded read blocks here.
                    std::thread::sleep(std::time::Duration::from_secs(30));
                });
            }
        });
        let provider = HttpProvider {
            endpoint: format!("http://127.0.0.1:{port}/chat"),
            model: "test-model".to_string(),
            api_key: "test-key".to_string(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let started = std::time::Instant::now();
        let err = provider
            .chat(&[Message::user("hi")], &[])
            .expect_err("500 must error");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(15),
            "error readback blocked on body: {:?}",
            started.elapsed()
        );
        assert!(err.contains("status 500"), "{err}");
        assert!(err.contains("xxxx"), "error body prefix lost: {err}");
    }

    #[cfg(feature = "http")]
    #[test]
    fn billing_429_fails_fast_without_retrying() {
        // Error-code guidance: credit/spend/quota 429s never
        // succeed on retry (credits/limits must change first).
        // Retrying them burns the backoff budget pointlessly.
        use std::io::{Read as _, Write as _};
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = std::sync::Arc::new(AtomicUsize::new(0));
        let hits2 = hits.clone();
        std::thread::spawn(move || {
            for _ in 0..3 {
                let Ok((mut sock, _)) = listener.accept() else { return };
                hits2.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 8192];
                let _ = sock.read(&mut buf);
                let body = r#"{"error":{"code":"credit_balance_exhausted","message":"no credits"}}"#;
                let head = format!(
                    "HTTP/1.1 429 Too Many Requests\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(head.as_bytes());
                let _ = sock.write_all(body.as_bytes());
                let _ = sock.flush();
            }
        });
        let provider = HttpProvider {
            endpoint: format!("http://127.0.0.1:{port}/chat"),
            model: "test-model".to_string(),
            api_key: "test-key".to_string(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let err = provider
            .chat(&[Message::user("hi")], &[])
            .expect_err("billing 429 must error");
        assert!(err.contains("429"), "{err}");
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "billing 429 was retried: {err}"
        );
    }

    #[cfg(feature = "http")]
    #[test]
    fn embedded_billing_error_in_200_fails_fast_without_retrying() {
        // A billing error delivered inside a 200 body at choice
        // level must fail fast exactly like the HTTP-429 shape:
        // parse errors on 200 used to retry transiently 3 times.
        use std::io::{Read as _, Write as _};
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = std::sync::Arc::new(AtomicUsize::new(0));
        let hits2 = hits.clone();
        std::thread::spawn(move || {
            for _ in 0..3 {
                let Ok((mut sock, _)) = listener.accept() else { return };
                hits2.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 8192];
                let _ = sock.read(&mut buf);
                let body = r#"{"choices":[{"message":{"content":"partial"},"finish_reason":"error","error":{"code":402,"message":"insufficient credits"}}]}"#;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(head.as_bytes());
                let _ = sock.write_all(body.as_bytes());
                let _ = sock.flush();
            }
        });
        let provider = HttpProvider {
            endpoint: format!("http://127.0.0.1:{port}/chat"),
            model: "test-model".to_string(),
            api_key: "test-key".to_string(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let err = provider
            .chat(&[Message::user("hi")], &[])
            .expect_err("embedded billing error must error");
        assert!(err.contains("402"), "{err}");
        assert_eq!(
            hits.load(Ordering::SeqCst),
            1,
            "embedded billing error was retried: {err}"
        );
    }

    #[cfg(feature = "http")]
    #[test]
    fn success_response_readback_is_bounded() {
        // 200 bodies were read with into_string() (ureq's 10MiB
        // default): a drip-feed blocks until Content-Length
        // arrives or timeout, and oversize fails opaquely into
        // the transient-retry path. The bounded reader must
        // stop at the cap with a clear too-large error, and
        // pass through bodies under the cap unchanged.
        use std::io::{Read as _, Write as _};
        fn serve_once(body: Vec<u8>) -> u16 {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            std::thread::spawn(move || {
                let Ok((mut sock, _)) = listener.accept() else { return };
                let mut buf = [0u8; 8192];
                let _ = sock.read(&mut buf);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(head.as_bytes());
                let _ = sock.write_all(&body);
                let _ = sock.flush();
            });
            port
        }
        // Over-cap body: clear error, promptly.
        let port = serve_once(vec![b'x'; 65_536]);
        let resp = ureq::get(&format!("http://127.0.0.1:{port}/x")).call().unwrap();
        // No wall-clock assertion (cycle 424): the too-large
        // error after cap+1 bytes is the pin — an unbounded read
        // would succeed on this 64KiB body instead of erroring.
        let err = read_bounded_response(resp, 1024).unwrap_err();
        assert!(err.contains("too large"), "oversize error opaque: {err}");
        // Under-cap body: unchanged.
        let port = serve_once(b"hello bounded world".to_vec());
        let resp = ureq::get(&format!("http://127.0.0.1:{port}/x")).call().unwrap();
        assert_eq!(read_bounded_response(resp, 1024).unwrap(), "hello bounded world");
    }

    #[cfg(feature = "http")]
    #[test]
    fn provider_errors_redact_api_key_echo() {
        // Error-status bodies already redact the key, but the
        // 200-parse-failure path embedded the provider's error
        // payload verbatim: a proxy echoing the Authorization
        // value would land the credential in the transcript.
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..3 {
                let Ok((mut sock, _)) = listener.accept() else { return };
                let mut buf = [0u8; 8192];
                let _ = sock.read(&mut buf);
                let body = r#"{"error":{"message":"echo test-key back"}}"#;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(head.as_bytes());
                let _ = sock.write_all(body.as_bytes());
                let _ = sock.flush();
            }
        });
        let provider = HttpProvider {
            endpoint: format!("http://127.0.0.1:{port}/chat"),
            model: "test-model".to_string(),
            api_key: "test-key".to_string(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let err = provider
            .chat(&[Message::user("hi")], &[])
            .expect_err("error body must error");
        assert!(
            !err.contains("test-key"),
            "api key leaked into provider error: {err}"
        );
        assert!(err.contains("***"), "redaction marker lost: {err}");
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_chat_response_handles_valid_invalid_and_error_bodies() {
        assert!(parse_chat_response("not json").is_err());
        assert!(parse_chat_response(r#"{"error":{"message":"boom"}}"#).is_err());
        let body = serde_json::json!({
            "choices": [{
                "message": {
                    "content": "hi",
                    "tool_calls": [{
                        "id": "c1",
                        "function": {"name": "read_file", "arguments": "{\"path\":\"a.txt\"}"}
                    }]
                }
            }],
            "usage": {"prompt_tokens": 10, "completion_tokens": 2, "cached_tokens": 7, "cost": 0.5}
        })
        .to_string();
        let r = parse_chat_response(&body).unwrap();
        assert_eq!(r.content, "hi");
        assert_eq!(r.tool_calls.len(), 1);
        assert_eq!(r.tool_calls[0].name, "read_file");
        assert_eq!(r.prompt_tokens, 10);
        assert_eq!(r.cached_tokens, 7);
        assert_eq!(r.cost_usd, 0.5);
        // Errors that arrive inside a 200 body at choice level
        // (mid-generation provider failures) must surface as
        // errors, not as partial-content replies.
        let choice_err = r#"{"choices":[{"message":{"content":"partial"},"finish_reason":"error","error":{"code":429,"message":"Rate limit exceeded","metadata":{"error_type":"rate_limit_exceeded"}}}]}"#;
        let e = parse_chat_response(choice_err).expect_err("choice-level error must fail");
        assert!(e.contains("429") && e.contains("Rate limit exceeded"), "{e}");
        // No choices at all is a malformed reply, not an empty one.
        assert!(parse_chat_response(r#"{"choices":[]}"#).is_err());
        assert!(parse_chat_response(r#"{}"#).is_err());
        // A null top-level error field is not a failure.
        let null_err = r#"{"error":null,"choices":[{"message":{"content":"hi","tool_calls":[]}}]}"#;
        assert_eq!(parse_chat_response(null_err).unwrap().content, "hi");
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_chat_response_tolerates_leading_bom() {
        // Some endpoints/proxies prefix UTF-8 bodies with a BOM;
        // serde_json rejects it at char 0, which turned a
        // perfectly valid reply into a (retryable, then fatal)
        // "not JSON" error. Strip one leading U+FEFF.
        let body = "\u{feff}{\"choices\":[{\"message\":{\"content\":\"hi\",\"tool_calls\":[]}}]}";
        let r = parse_chat_response(body).unwrap();
        assert_eq!(r.content, "hi");
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_chat_response_usage_accepts_string_and_float_encodings() {
        // Usage accounting used as_u64()/as_f64() only: providers
        // encoding counts as strings ("123") or floats (45.0)
        // silently accounted as zero tokens/cost.
        let body = serde_json::json!({
            "choices": [{"message": {"content": "hi", "tool_calls": []}}],
            "usage": {
                "prompt_tokens": "123",
                "completion_tokens": 45.0,
                "cost": "0.25",
                "prompt_tokens_details": {"cached_tokens": "7"}
            }
        })
        .to_string();
        let r = parse_chat_response(&body).unwrap();
        assert_eq!(r.prompt_tokens, 123);
        assert_eq!(r.completion_tokens, 45);
        assert_eq!(r.cached_tokens, 7);
        assert!((r.cost_usd - 0.25).abs() < 1e-12, "{}", r.cost_usd);
        // Alternate provider shapes for cached tokens:
        // DeepSeek's prompt_cache_hit_tokens and the Responses
        // API's input_tokens_details.cached_tokens.
        let body2 = serde_json::json!({
            "choices": [{"message": {"content": "hi", "tool_calls": []}}],
            "usage": {
                "prompt_tokens": 100,
                "completion_tokens": 5,
                "prompt_cache_hit_tokens": 42
            }
        })
        .to_string();
        assert_eq!(parse_chat_response(&body2).unwrap().cached_tokens, 42);
        let body3 = serde_json::json!({
            "choices": [{"message": {"content": "hi", "tool_calls": []}}],
            "usage": {
                "prompt_tokens": 100,
                "completion_tokens": 5,
                "input_tokens_details": {"cached_tokens": 9}
            }
        })
        .to_string();
        assert_eq!(parse_chat_response(&body3).unwrap().cached_tokens, 9);
        // Alternate prompt/completion spellings (Responses-style
        // input/output tokens, Ollama-style eval counts) with
        // canonical keys taking precedence when both appear.
        let body4 = serde_json::json!({
            "choices": [{"message": {"content": "hi", "tool_calls": []}}],
            "usage": {
                "input_tokens": 11,
                "output_tokens": 7,
                "prompt_eval_count": 99,
                "eval_count": 88,
                "prompt_eval_cached_count": 3
            }
        })
        .to_string();
        let r4 = parse_chat_response(&body4).unwrap();
        assert_eq!(r4.prompt_tokens, 11, "input_tokens fallback lost");
        assert_eq!(r4.completion_tokens, 7, "output_tokens fallback lost");
        assert_eq!(r4.cached_tokens, 3, "prompt_eval_cached_count lost");
        // Reasoning tokens are a billed subset of completion
        // tokens reported in the details objects (Chat
        // Completions: completion_tokens_details, Responses:
        // output_tokens_details). Discarding them hides where
        // the completion budget went.
        let body5 = serde_json::json!({
            "choices": [{"message": {"content": "hi", "tool_calls": []}}],
            "usage": {
                "prompt_tokens": 100,
                "completion_tokens": 1186,
                "completion_tokens_details": {"reasoning_tokens": 1024}
            }
        })
        .to_string();
        assert_eq!(
            parse_chat_response(&body5).unwrap().reasoning_tokens,
            1024
        );
        let body6 = serde_json::json!({
            "choices": [{"message": {"content": "hi", "tool_calls": []}}],
            "usage": {
                "input_tokens": 75,
                "output_tokens": 1186,
                "output_tokens_details": {"reasoning_tokens": 1024}
            }
        })
        .to_string();
        assert_eq!(
            parse_chat_response(&body6).unwrap().reasoning_tokens,
            1024
        );
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_chat_response_usage_rejects_nonfinite_cost() {
        // Loose cost parsing accepted "NaN"/"inf" strings (Rust
        // f64 parser) and negative/overflow values: one such
        // reply poisoned every later perf-line total with NaN
        // and made runner cost regexes silently record 0.
        for bad in ["NaN", "inf", "-5", "1e400"] {
            let body = serde_json::json!({
                "choices": [{"message": {"content": "hi", "tool_calls": []}}],
                "usage": {"prompt_tokens": 1, "completion_tokens": 1, "cost": bad}
            })
            .to_string();
            let r = parse_chat_response(&body).unwrap();
            assert_eq!(r.cost_usd, 0.0, "cost {bad:?} must be rejected, got {}", r.cost_usd);
        }
        // Numeric overflow exponent: serde_json itself rejects
        // out-of-range numbers at parse time (retryable error
        // path), so it never reaches usage accounting at all.
        let body = r#"{"choices":[{"message":{"content":"hi","tool_calls":[]}}],"usage":{"prompt_tokens":1,"completion_tokens":1,"cost":1e400}}"#;
        assert!(parse_chat_response(body).is_err());
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_chat_response_dedupes_tool_call_ids() {
        // Some providers repeat the same id for every call in a
        // reply (or emit none). Duplicate non-empty ids break
        // tool_call/result pairing when history is re-sent
        // (send-side sanitize only fills EMPTY ids). Parse must
        // make ids unique within the reply, first occurrence kept.
        let body = serde_json::json!({
            "choices": [{
                "message": {
                    "content": "",
                    "tool_calls": [
                        {"id": "dup", "function": {"name": "read_file", "arguments": "{\"path\":\"a.txt\"}"}},
                        {"id": "dup", "function": {"name": "read_file", "arguments": "{\"path\":\"b.txt\"}"}},
                        {"id": "dup", "function": {"name": "read_file", "arguments": "{\"path\":\"c.txt\"}"}},
                        {"id": "uniq", "function": {"name": "read_file", "arguments": "{\"path\":\"d.txt\"}"}}
                    ]
                }
            }],
            "usage": {}
        })
        .to_string();
        let r = parse_chat_response(&body).unwrap();
        assert_eq!(r.tool_calls.len(), 4);
        let ids: Vec<&str> = r.tool_calls.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids[0], "dup");
        let unique: std::collections::HashSet<&str> = ids.iter().cloned().collect();
        assert_eq!(unique.len(), 4, "ids not unique: {ids:?}");
        assert!(ids.contains(&"uniq"));
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_chat_response_drops_nameless_tool_calls() {
        // Tool calls with an empty/missing function name were
        // kept and executed as unknown-tool errors (wasted
        // executions + transcript noise). Drop them at parse;
        // the send-side sanitize already filters them from
        // history, so execution should match.
        let body = serde_json::json!({
            "choices": [{
                "message": {
                    "content": "",
                    "tool_calls": [
                        {"id": "a", "function": {"name": "", "arguments": "{}"}},
                        {"id": "b", "function": {"arguments": "{}"}},
                        {"id": "c", "function": {"name": "read_file", "arguments": "{\"path\":\"a.txt\"}"}},
                        {"id": "d"}
                    ]
                }
            }],
            "usage": {}
        })
        .to_string();
        let r = parse_chat_response(&body).unwrap();
        assert_eq!(r.tool_calls.len(), 1, "{:?}", r.tool_calls);
        assert_eq!(r.tool_calls[0].name, "read_file");
        assert_eq!(r.tool_calls[0].id, "c");
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_chat_response_semantic_differential_fuzz() {
        // Semantic differential net (cycle 650): the
        // cycle-600 byte-mutation net asserts only that
        // surviving calls have a name and id. Structured
        // field-level generation (error shapes, choice
        // shapes, content part types, tool-call shapes,
        // legacy function_call, refusal mapping, usage
        // encodings) is cross-checked against a reference
        // model of the documented precedence: function >
        // custom > top-level custom; arguments stringified
        // (null -> "{}"); ids synthesized call-{n} then
        // deduped with _2/_3 suffixes; legacy call only
        // when no modern call survives; refusal with no
        // calls forces content_filter.
        use serde_json::Value;
        fn args_of(v: &Value) -> String {
            match v {
                Value::String(s) => s.clone(),
                Value::Null => "{}".to_string(),
                other => other.to_string(),
            }
        }
        fn expected(
            root: &Value,
        ) -> Result<(String, Vec<(String, String, String)>, Option<String>), ()> {
            if root.get("error").map(|e| !e.is_null()).unwrap_or(false) {
                return Err(());
            }
            let choice = root["choices"]
                .as_array()
                .and_then(|a| a.first())
                .ok_or(())?;
            if choice.get("error").map(|e| !e.is_null()).unwrap_or(false) {
                return Err(());
            }
            let msg = &choice["message"];
            let mut content = match &msg["content"] {
                Value::String(s) => s.clone(),
                Value::Array(parts) => parts
                    .iter()
                    .filter_map(|p| match p {
                        Value::String(s) => Some(s.clone()),
                        _ => p
                            .get("text")
                            .and_then(|t| t.as_str())
                            .or_else(|| p.get("refusal").and_then(|t| t.as_str()))
                            .map(|s| s.to_string()),
                    })
                    .collect::<Vec<_>>()
                    .join(""),
                _ => String::new(),
            };
            let mut calls: Vec<(String, String, String)> = Vec::new();
            if let Some(arr) = msg["tool_calls"].as_array() {
                let mut seen: std::collections::HashSet<String> =
                    std::collections::HashSet::new();
                for c in arr {
                    let (name, args) = if let Some(n) =
                        c["function"]["name"].as_str().filter(|s| !s.is_empty())
                    {
                        (n.to_string(), args_of(&c["function"]["arguments"]))
                    } else if let Some(n) =
                        c["custom"]["name"].as_str().filter(|s| !s.is_empty())
                    {
                        (n.to_string(), args_of(&c["custom"]["input"]))
                    } else if matches!(
                        c["type"].as_str(),
                        Some("custom_tool_call" | "custom")
                    ) {
                        (
                            c["name"].as_str().unwrap_or("").to_string(),
                            args_of(&c["input"]),
                        )
                    } else {
                        (String::new(), String::new())
                    };
                    if name.is_empty() {
                        continue;
                    }
                    let mut id = c["id"]
                        .as_str()
                        .or_else(|| c["call_id"].as_str())
                        .unwrap_or("")
                        .to_string();
                    if id.is_empty() {
                        id = format!("call-{}", calls.len());
                    }
                    if !seen.insert(id.clone()) {
                        let base = id.clone();
                        let mut n = 2usize;
                        loop {
                            let cand = format!("{base}_{n}");
                            if seen.insert(cand.clone()) {
                                id = cand;
                                break;
                            }
                            n += 1;
                        }
                    }
                    calls.push((id, name, args));
                }
            }
            if calls.is_empty() {
                if let Some(fc) = msg.get("function_call") {
                    let name = fc["name"].as_str().unwrap_or("");
                    if !name.is_empty() {
                        calls.push((
                            String::new(),
                            name.to_string(),
                            args_of(&fc["arguments"]),
                        ));
                    }
                }
            }
            let mut finish = choice["finish_reason"].as_str().map(|s| s.to_string());
            if calls.is_empty() {
                let top_refusal = msg["refusal"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.to_string());
                let part_refusal = msg["content"].as_array().map(|parts| {
                    parts.iter().any(|p| {
                        p.get("type").and_then(|t| t.as_str()) == Some("refusal")
                            && (p.get("refusal")
                                .and_then(|t| t.as_str())
                                .or_else(|| p.get("text").and_then(|t| t.as_str()))
                                .map(|s| !s.trim().is_empty())
                                .unwrap_or(false))
                    })
                });
                if top_refusal.is_some() || part_refusal == Some(true) {
                    if content.trim().is_empty() {
                        if let Some(rt) = &top_refusal {
                            content = rt.clone();
                        }
                    }
                    finish = Some("content_filter".to_string());
                }
            }
            Ok((content, calls, finish))
        }
        let mut state: u64 = 0x7365_6d61_6e74_6963;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let top_errors: Vec<Value> = vec![
            serde_json::json!(null),
            serde_json::json!(null),
            serde_json::json!(null),
            serde_json::json!({"message": "boom"}),
            serde_json::json!("oops"),
            serde_json::json!(0),
            serde_json::json!(false),
        ];
        let contents: Vec<Value> = vec![
            serde_json::json!("hello"),
            serde_json::json!(""),
            serde_json::json!(42),
            serde_json::json!(true),
            serde_json::json!(null),
            serde_json::json!({"text": "obj"}),
            serde_json::json!([{"type": "text", "text": "A"}, {"type": "refusal", "refusal": "R"}, {"text": "B"}, "C", 7, {"type": "text"}, {"refusal": "RR"}, null]),
            serde_json::json!([{"type": "refusal", "text": "blocked reason"}]),
            serde_json::json!([]),
        ];
        let tool_calls_pool: Vec<Value> = vec![
            serde_json::json!(null),
            serde_json::json!("x"),
            serde_json::json!({}),
            serde_json::json!([]),
            serde_json::json!([
                {"id": "x1", "function": {"name": "read_file", "arguments": "{\"path\":\"a\"}"}},
                {"function": {"name": "write_file", "arguments": {"k": 1}}},
                {"id": "", "function": {"name": "grep", "arguments": null}},
                {"id": 123, "function": {"name": 42, "arguments": "{}"}},
                {"custom": {"name": "run_shell", "input": "echo hi"}},
                {"type": "custom_tool_call", "name": "edit_file", "input": {"p": 1}, "call_id": "cid9"},
                {"type": "custom", "name": "", "input": "x"},
                null, 42, "str", {},
                {"id": "x1", "function": {"name": "append_file", "arguments": "{}"}},
                {"id": "x1", "function": {"name": "append_file", "arguments": "{}"}}
            ]),
            serde_json::json!([
                {"id": "dup", "function": {"name": "a", "arguments": "1"}},
                {"id": "dup", "function": {"name": "b", "arguments": "2"}},
                {"function": {"name": "c", "arguments": "3"}},
                {"function": {"name": "d", "arguments": "4"}}
            ]),
        ];
        let legacy_pool: Vec<Value> = vec![
            serde_json::json!(null),
            serde_json::json!({"name": "legacy", "arguments": "{}"}),
            serde_json::json!({"name": "", "arguments": "{}"}),
            serde_json::json!({"name": 42, "arguments": "{}"}),
            serde_json::json!({"name": "legacy2", "arguments": {"x": 2}}),
        ];
        let refusals: Vec<Value> = vec![
            serde_json::json!(null),
            serde_json::json!("refused text"),
            serde_json::json!("   "),
            serde_json::json!(42),
        ];
        let finishes: Vec<Value> = vec![
            serde_json::json!("stop"),
            serde_json::json!("tool_calls"),
            serde_json::json!(null),
            serde_json::json!(42),
        ];
        let usages: Vec<Value> = vec![
            serde_json::json!({}),
            serde_json::json!({"prompt_tokens": 100, "completion_tokens": 50, "cost": 0.25}),
            serde_json::json!({"prompt_tokens": "120", "completion_tokens": "45.0", "cost": "0.5"}),
            serde_json::json!({"prompt_tokens": 12.0, "completion_tokens": -5, "cost": -1.5}),
            serde_json::json!({"prompt_tokens": 1e30, "cost": "NaN"}),
            serde_json::json!(null),
            serde_json::json!("x"),
        ];
        let mut ok_cases = 0usize;
        let mut err_cases = 0usize;
        let mut modern_calls = 0usize;
        let mut legacy_calls = 0usize;
        for _ in 0..2400 {
            let mut root = serde_json::json!({});
            let te = &top_errors[(next() as usize) % top_errors.len()];
            if !te.is_null() {
                root["error"] = te.clone();
            }
            let mode = next() % 10;
            let message = {
                let mut m = serde_json::json!({});
                m["content"] = contents[(next() as usize) % contents.len()].clone();
                m["tool_calls"] =
                    tool_calls_pool[(next() as usize) % tool_calls_pool.len()].clone();
                if next() % 2 == 0 {
                    m["function_call"] =
                        legacy_pool[(next() as usize) % legacy_pool.len()].clone();
                }
                if next() % 3 == 0 {
                    m["refusal"] = refusals[(next() as usize) % refusals.len()].clone();
                }
                m
            };
            let mut choice = serde_json::json!({});
            match next() % 6 {
                0 => choice["message"] = message,
                1 => choice["message"] = serde_json::json!(null),
                2 => choice["message"] = serde_json::json!("x"),
                3 => {}
                4 => {
                    choice["message"] = message;
                    choice["error"] = serde_json::json!({"message": "mid boom"});
                }
                _ => choice["message"] = message,
            }
            if next() % 4 != 0 {
                choice["finish_reason"] =
                    finishes[(next() as usize) % finishes.len()].clone();
            }
            match mode {
                0 | 1 => root["choices"] = serde_json::json!([choice]),
                2 => root["choices"] = serde_json::json!([]),
                3 => root["choices"] = serde_json::json!(null),
                4 => root["choices"] = serde_json::json!("x"),
                5 => root["choices"] = serde_json::json!([null]),
                6 => root["choices"] = serde_json::json!([42]),
                7 => {}
                _ => root["choices"] = serde_json::json!([choice]),
            }
            if next() % 4 != 0 {
                root["usage"] = usages[(next() as usize) % usages.len()].clone();
            }
            let body = root.to_string();
            let want = expected(&root);
            match (want, parse_chat_response(&body)) {
                (Err(()), Err(_)) => err_cases += 1,
                (Ok((wcontent, wcalls, wfinish)), Ok(got)) => {
                    ok_cases += 1;
                    assert_eq!(got.content, wcontent, "content mismatch: {body}");
                    assert_eq!(got.finish_reason, wfinish, "finish mismatch: {body}");
                    assert_eq!(got.tool_calls.len(), wcalls.len(), "call count: {body}");
                    assert!(got.cost_usd.is_finite() && got.cost_usd >= 0.0, "cost: {body}");
                    let mut seen_ids: Vec<&str> = Vec::new();
                    for (g, w) in got.tool_calls.iter().zip(wcalls.iter()) {
                        assert_eq!(g.id, w.0, "id mismatch: {body}");
                        assert_eq!(g.name, w.1, "name mismatch: {body}");
                        assert_eq!(g.arguments, w.2, "args mismatch: {body}");
                        if g.id.is_empty() {
                            legacy_calls += 1;
                            assert_eq!(got.tool_calls.len(), 1, "empty id not legacy: {body}");
                        } else {
                            modern_calls += 1;
                            assert!(!seen_ids.contains(&g.id.as_str()), "dup id: {body}");
                            seen_ids.push(g.id.as_str());
                        }
                    }
                }
                (w, g) => panic!("Ok/Err mismatch want_ok={} got_ok={} body={body}", w.is_ok(), g.is_ok()),
            }
        }
        assert!(ok_cases > 150, "barely ok: {ok_cases}");
        assert!(err_cases > 100, "barely err: {err_cases}");
        assert!(modern_calls > 200, "barely modern calls: {modern_calls}");
        assert!(legacy_calls > 0, "no legacy calls exercised");
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_chat_response_usage_differential_fuzz() {
        // Usage-field differential net (cycle 657): the
        // cycle-650 semantic net asserted only finite
        // nonnegative cost, never exact token extraction.
        // Generated usage objects (each key present, absent,
        // or encoded as int/float/string/negative/huge/
        // garbage, nested detail objects sometimes
        // non-objects) are cross-checked against a reference
        // model of the documented chains: prompt_tokens >
        // input_tokens > prompt_eval_count; completion >
        // output > eval_count; cached and reasoning detail
        // chains; numeric strings and integral floats decode,
        // everything else falls through; cost reads only the
        // "cost" key, finite-nonnegative or zero.
        use serde_json::Value;
        fn u64_model(v: &Value) -> Option<u64> {
            if let Some(n) = v.as_u64() {
                return Some(n);
            }
            if let Some(f) = v.as_f64() {
                return if f >= 0.0 && f.fract() == 0.0 && f <= u64::MAX as f64 {
                    Some(f as u64)
                } else {
                    None
                };
            }
            let s = v.as_str()?.trim();
            if let Ok(n) = s.parse::<u64>() {
                return Some(n);
            }
            let f: f64 = s.parse().ok()?;
            if f >= 0.0 && f.fract() == 0.0 && f <= u64::MAX as f64 {
                Some(f as u64)
            } else {
                None
            }
        }
        fn first(u: &Value, paths: &[&[&str]]) -> Option<u64> {
            for p in paths {
                let mut cur = u;
                for k in *p {
                    cur = &cur[*k];
                }
                if let Some(v) = u64_model(cur) {
                    return Some(v);
                }
            }
            None
        }
        fn cost_model(v: &Value) -> f64 {
            let f = if let Some(f) = v.as_f64() {
                f
            } else {
                v.as_str()
                    .and_then(|s| s.trim().parse::<f64>().ok())
                    .unwrap_or(0.0)
            };
            if f.is_finite() && f >= 0.0 {
                f
            } else {
                0.0
            }
        }
        let mut state: u64 = 0x7573_6167_6566_7a7a;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let pool: Vec<Value> = vec![
            serde_json::json!(100),
            serde_json::json!(0),
            serde_json::json!("120"),
            serde_json::json!("45.0"),
            serde_json::json!(12.0),
            serde_json::json!(12.5),
            serde_json::json!(-5),
            serde_json::json!("abc"),
            serde_json::json!(""),
            serde_json::json!(" 42 "),
            serde_json::json!(1e30),
            serde_json::json!(true),
            serde_json::json!(null),
            serde_json::json!([]),
            serde_json::json!({}),
            serde_json::json!("3.5"),
            serde_json::json!("-7"),
        ];
        let cost_pool: Vec<Value> = vec![
            serde_json::json!(0.25),
            serde_json::json!("0.5"),
            serde_json::json!(-1.5),
            serde_json::json!("NaN"),
            serde_json::json!(2),
            serde_json::json!("inf"),
            serde_json::json!("abc"),
            serde_json::json!(null),
            serde_json::json!(0),
        ];
        let flat_keys = [
            "prompt_tokens", "input_tokens", "prompt_eval_count",
            "completion_tokens", "output_tokens", "eval_count",
            "cached_tokens", "cache_read_input_tokens",
            "prompt_cache_hit_tokens", "prompt_eval_cached_count",
            "reasoning_tokens", "cost", "cost_usd",
        ];
        let mut nonzero_prompt = 0usize;
        let mut nonzero_cached = 0usize;
        let mut nonzero_reasoning = 0usize;
        let mut nonzero_cost = 0usize;
        for _ in 0..2000 {
            let mut usage = serde_json::json!({});
            if let Some(obj) = usage.as_object_mut() {
                for k in flat_keys {
                    if next() % 3 != 0 {
                        obj.insert(
                            k.to_string(),
                            pool[(next() as usize) % pool.len()].clone(),
                        );
                    }
                }
                if next() % 4 == 0 {
                    obj.insert(
                        "cost".to_string(),
                        cost_pool[(next() as usize) % cost_pool.len()].clone(),
                    );
                }
            }
            // Nested detail objects (sometimes non-objects).
            let details = ["prompt_tokens_details", "input_tokens_details", "completion_tokens_details", "output_tokens_details"];
            let detail_keys = ["cached_tokens", "reasoning_tokens"];
            for d in details {
                match next() % 4 {
                    0 => {
                        usage[d] = serde_json::json!({ detail_keys[(next() as usize) % 2]: pool[(next() as usize) % pool.len()] });
                    }
                    1 => {
                        usage[d] = pool[(next() as usize) % pool.len()].clone();
                    }
                    _ => {}
                }
            }
            let body = serde_json::json!({
                "choices": [{"message": {"content": "ok"}, "finish_reason": "stop"}],
                "usage": usage.clone(),
            })
            .to_string();
            let reply = parse_chat_response(&body).expect("valid body must parse");
            let want_prompt = first(
                &usage,
                &[&["prompt_tokens"], &["input_tokens"], &["prompt_eval_count"]],
            )
            .unwrap_or(0);
            let want_completion = first(
                &usage,
                &[&["completion_tokens"], &["output_tokens"], &["eval_count"]],
            )
            .unwrap_or(0);
            let want_cached = first(
                &usage,
                &[
                    &["prompt_tokens_details", "cached_tokens"],
                    &["cached_tokens"],
                    &["cache_read_input_tokens"],
                    &["prompt_cache_hit_tokens"],
                    &["input_tokens_details", "cached_tokens"],
                    &["prompt_eval_cached_count"],
                ],
            )
            .unwrap_or(0);
            let want_reasoning = first(
                &usage,
                &[
                    &["completion_tokens_details", "reasoning_tokens"],
                    &["output_tokens_details", "reasoning_tokens"],
                    &["reasoning_tokens"],
                ],
            )
            .unwrap_or(0);
            let want_cost = cost_model(&usage["cost"]);
            assert_eq!(reply.prompt_tokens, want_prompt, "prompt usage={usage}");
            assert_eq!(reply.completion_tokens, want_completion, "completion usage={usage}");
            assert_eq!(reply.cached_tokens, want_cached, "cached usage={usage}");
            assert_eq!(reply.reasoning_tokens, want_reasoning, "reasoning usage={usage}");
            assert_eq!(reply.cost_usd, want_cost, "cost usage={usage}");
            if want_prompt > 0 {
                nonzero_prompt += 1;
            }
            if want_cached > 0 {
                nonzero_cached += 1;
            }
            if want_reasoning > 0 {
                nonzero_reasoning += 1;
            }
            if want_cost > 0.0 {
                nonzero_cost += 1;
            }
        }
        assert!(nonzero_prompt > 200, "barely prompt: {nonzero_prompt}");
        assert!(nonzero_cached > 50, "barely cached: {nonzero_cached}");
        assert!(nonzero_reasoning > 50, "barely reasoning: {nonzero_reasoning}");
        assert!(nonzero_cost > 50, "barely cost: {nonzero_cost}");
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_chat_response_survives_mutation_fuzz() {
        // Stress net (cycle 600): mutated/truncated provider
        // bodies must never panic the parser, and any Ok
        // reply keeps basic invariants (tool calls always
        // carry a name - nameless calls are dropped by
        // design - and a non-empty id). Deterministic
        // xorshift PRNG, no external fuzz dependency.
        let base = r#"{"choices":[{"message":{"content":"hi there","tool_calls":[{"id":"c1","type":"function","function":{"name":"read_file","arguments":"{\"path\":\"a.txt\"}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":100,"completion_tokens":50,"reasoning_tokens":12,"cost_usd":0.01,"prompt_tokens_details":{"cached_tokens":40}}}"#;
        let ok = parse_chat_response(base).expect("base body parses");
        assert_eq!(ok.content, "hi there");
        assert_eq!(ok.tool_calls.len(), 1);
        let mut state: u64 = 0x1234_5678_9abc_def0;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let alphabet: &[u8] = b"{}[]\",:0123456789truefalsn\\eE+-. \xff\xfe";
        for _ in 0..4000 {
            let mut bytes = base.as_bytes().to_vec();
            match next() % 4 {
                0 => {
                    for _ in 0..(1 + next() % 8) {
                        let i = (next() as usize) % bytes.len();
                        bytes[i] = alphabet[(next() as usize) % alphabet.len()];
                    }
                }
                1 => {
                    let cut = (next() as usize) % bytes.len();
                    bytes.truncate(cut);
                }
                2 => {
                    let at = (next() as usize) % bytes.len();
                    let ins: Vec<u8> = (0..(1 + next() % 12))
                        .map(|_| alphabet[(next() as usize) % alphabet.len()])
                        .collect();
                    let tail: Vec<u8> = bytes.split_off(at);
                    bytes.extend_from_slice(&ins);
                    bytes.extend_from_slice(&tail);
                }
                _ => {
                    for _ in 0..(1 + next() % 6) {
                        let i = (next() as usize) % bytes.len();
                        bytes[i] = b"0123456789.eE+-"[(next() as usize) % 15];
                    }
                }
            }
            let text = String::from_utf8_lossy(&bytes).into_owned();
            if let Ok(reply) = parse_chat_response(&text) {
                for call in &reply.tool_calls {
                    assert!(!call.name.is_empty(), "nameless tool call survived: {text}");
                    assert!(!call.id.is_empty(), "empty tool call id: {text}");
                }
            }
        }
        // Retry-After parser under random tokens: never panics.
        for i in 0..2000u64 {
            let len = (next() as usize) % 24;
            let s: String = (0..len)
                .map(|_| alphabet[(next() as usize) % alphabet.len()] as char)
                .collect();
            let _ = parse_retry_after(&s, 1_700_000_000 + (i % 7) * 86_400);
        }
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_chat_response_flattens_content_parts() {
        // Some providers return message content as an array of
        // parts ([{"type":"text","text":...}]); as_str() yielded
        // "" and the reply was treated as an empty glitch.
        let body = serde_json::json!({
            "choices": [{
                "message": {
                    "content": [
                        {"type": "text", "text": "Hello "},
                        {"type": "text", "text": "world"},
                        {"type": "image_url", "image_url": {"url": "x"}},
                        "standalone"
                    ],
                    "tool_calls": []
                }
            }],
            "usage": {"prompt_tokens": 1, "completion_tokens": 2}
        })
        .to_string();
        let r = parse_chat_response(&body).unwrap();
        assert_eq!(r.content, "Hello world[image]standalone");
    }

    #[test]
    fn reasoning_effort_only_max_for_muse_ember() {
        assert_eq!(reasoning_effort_for("meta/muse-ember-1.1:free"), "max");
        assert_eq!(reasoning_effort_for("stealth/tinsel-alpha"), "default");
        // Case-insensitive (provider spellings vary by source);
        // doctor and the request builder share this predicate.
        assert_eq!(reasoning_effort_for("META/MUSE-EMBER-1.1:FREE"), "max");
        assert_eq!(reasoning_effort_for("Meta/Muse-Ember-2"), "max");
        assert_eq!(reasoning_effort_for("STEALTH/TINSEL-ALPHA"), "default");
    }

    #[test]
    fn retry_policy_fails_fast_on_deterministic_and_backs_off_on_429() {
        // Deterministic client errors never succeed on retry: fail fast.
        for code in [400u16, 401, 403, 404, 422] {
            assert_eq!(retry_delay_ms(Some(code), 0, None), None, "status {code}");
        }
        // Rate limiting: exponential backoff, Retry-After honored (capped).
        assert_eq!(retry_delay_ms(Some(429), 0, None), Some(2_000));
        assert_eq!(retry_delay_ms(Some(429), 1, None), Some(8_000));
        assert_eq!(retry_delay_ms(Some(429), 0, Some(7)), Some(7_000));
        assert_eq!(retry_delay_ms(Some(429), 0, Some(120)), Some(30_000));
        // Unbounded delay-seconds (legal per RFC 9110/MDN) must
        // saturate into the same cap, not overflow s*1000
        // (debug panic / wrapped release delay).
        assert_eq!(retry_delay_ms(Some(429), 0, Some(u64::MAX)), Some(30_000));
        // Insufficient-credits 402 (OpenRouter numeric error
        // shape): retrying cannot restore credits, so fail fast
        // — unless a Retry-After header marks the transient
        // in-flight-budget case, which waits out the header.
        assert_eq!(retry_delay_ms(Some(402), 0, None), None);
        assert_eq!(retry_delay_ms(Some(402), 0, Some(7)), Some(7_000));
        assert_eq!(retry_delay_ms(Some(402), 0, Some(120)), Some(30_000));
        assert_eq!(retry_delay_ms(Some(402), 2, Some(7)), None);
        // Transient server/transport failures: gentler exponential backoff.
        assert_eq!(retry_delay_ms(Some(500), 0, None), Some(1_000));
        assert_eq!(retry_delay_ms(Some(503), 1, None), Some(4_000));
        assert_eq!(retry_delay_ms(None, 0, None), Some(1_000));
        // Per-request budget: 3 attempts total, never a 4th.
        assert_eq!(retry_delay_ms(Some(500), 2, None), None);
        assert_eq!(retry_delay_ms(Some(429), 2, Some(1)), None);
        assert_eq!(retry_delay_ms(None, 2, None), None);
    }

    #[test]
    fn retry_after_parses_seconds_fraction_and_http_dates() {
        // RFC 9110 Retry-After allows delay-seconds OR an
        // HTTP-date; providers also send fractional seconds.
        // Only integer seconds were parsed before: date/fraction
        // forms silently fell back to 2s/8s exponential, often
        // retrying well before the provider asked.
        // 784111777 = Sun, 06 Nov 1994 08:49:37 GMT.
        let now = 784_111_777u64;
        assert_eq!(parse_retry_after("120", now), Some(120));
        assert_eq!(parse_retry_after(" 45 ", now), Some(45));
        assert_eq!(parse_retry_after("2.5", now), Some(3));
        assert_eq!(parse_retry_after("Sun, 06 Nov 1994 08:51:07 GMT", now), Some(90));
        assert_eq!(parse_retry_after("Sunday, 06-Nov-94 08:51:07 GMT", now), Some(90));
        assert_eq!(parse_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", now), Some(0));
        assert_eq!(parse_retry_after("Sun, 06 Nov 1994 08:48:37 GMT", now), Some(0));
        // asctime format (the third RFC 9110 HTTP-date form):
        // "Sun Nov  6 08:51:07 1994" - day space-padded, no GMT.
        assert_eq!(parse_retry_after("Sun Nov  6 08:51:07 1994", now), Some(90));
        assert_eq!(parse_retry_after("Sat Nov 16 08:49:37 1994", now), Some(864000));
        assert_eq!(parse_retry_after("Sun Foo  6 08:51:07 1994", now), None);
        assert_eq!(parse_retry_after("Sun Nov  6 08:51:07 94", now), None);
        assert_eq!(parse_retry_after("soon", now), None);
        assert_eq!(parse_retry_after("", now), None);
        assert_eq!(parse_retry_after("-5", now), None);
        // Downstream cap still applies to parsed values.
        assert_eq!(
            retry_delay_ms(Some(429), 0, parse_retry_after("Sun, 06 Nov 1994 09:49:37 GMT", now)),
            Some(30_000)
        );
    }

    #[test]
    fn factory_defaults_to_mock_without_key() {
        // Hardening: http without a key must fail closed, not
        // silently downgrade to mock. Explicit mock still works.
        let cfg = Config::default();
        if cfg.api_key().is_none() {
            let p = provider_from_config(&cfg);
            assert_eq!(p.name(), "error", "http without key must not silently use mock");
            let err = p.chat(&[Message::user("hi")], &[]).unwrap_err();
            assert!(err.contains("AUTOBUILD_API_KEY") && err.contains("mock"), "{err}");
        }
        let mut m = Config::default();
        m.provider = "mock".to_string();
        assert_eq!(provider_from_config(&m).name(), "mock");
    }

    #[test]
    fn endpoint_secure_for_key_requires_https_except_loopback() {
        assert!(endpoint_secure_for_key("https://api.example.com/v1"));
        assert!(endpoint_secure_for_key("http://127.0.0.1:8080/v1"));
        assert!(endpoint_secure_for_key("http://localhost:8080/v1"));
        assert!(endpoint_secure_for_key("http://[::1]:8080/v1"));
        assert!(!endpoint_secure_for_key("http://api.example.com/v1"));
        assert!(!endpoint_secure_for_key("http://127.0.0.1.evil.com/v1"));
        assert!(!endpoint_secure_for_key("ftp://127.0.0.1/v1"));
    }

    #[cfg(not(feature = "http"))]
    #[test]
    fn http_without_feature_explains_the_build() {
        let p = HttpProvider {
            endpoint: "https://example.invalid/v1/chat/completions".into(),
            model: "x".into(),
            api_key: "k".into(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let err = p.complete("hi", &[]).unwrap_err();
        assert!(err.contains("--features http"), "err: {err}");
    }
    #[test]
    fn token_estimator_scales_with_text() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcdefgh"), 2);
        let long = "x".repeat(400);
        assert_eq!(estimate_tokens(&long), 100);
        let msgs = vec![
            Message::user("abcd"),
            Message::tool("abcdefgh", "c1", "read_file"),
        ];
        // 1 + 2 content tokens + per-message overhead.
        assert!(estimate_messages_tokens(&msgs) >= 3);
    }

    #[test]
    fn context_overflow_errors_are_classified() {
        for e in [
            "status 400: context_length_exceeded - maximum context length is 8192 tokens",
            "This model's maximum context length is 32768 tokens. However, your messages resulted in 34000 tokens",
            "prompt is too long: 9000 tokens > 8000 maximum",
            "input exceeds the context window size",
        ] {
            assert!(is_context_overflow_error(e), "must classify: {e}");
        }
        for e in ["401 unauthorized", "provider timeout", "max_tokens is not supported"] {
            assert!(!is_context_overflow_error(e), "must not classify: {e}");
        }
    }

    #[cfg(feature = "http")]
    #[test]
    fn message_content_parts_serialize_as_parts() {
        let mut m = Message::user("look");
        m.content_parts = vec![
            ContentPart::Text("look".into()),
            ContentPart::ImageUrl { url: "data:image/png;base64,AAA".into(), detail: Some("high".into()) },
        ];
        let v = content_value(&m);
        let arr = v.as_array().expect("parts must serialize as array");
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["type"], "text");
        assert_eq!(arr[1]["type"], "image_url");
        assert_eq!(arr[1]["image_url"]["url"], "data:image/png;base64,AAA");
        // Plain messages keep the historical string payload.
        assert_eq!(content_value(&Message::user("hi")), serde_json::json!("hi"));
    }

    #[cfg(feature = "http")]
    #[test]
    fn parse_preserves_image_part_placeholder() {
        let body = serde_json::json!({
            "choices": [{"message": {"content": [
                {"type": "text", "text": "see "},
                {"type": "image_url", "image_url": {"url": "x"}},
                {"type": "reasoning", "text": "thinking"},
                "end"
            ], "tool_calls": []}}]
        }).to_string();
        let r = parse_chat_response(&body).unwrap();
        assert!(r.content.contains("[image]"), "image part must not vanish: {}", r.content);
        assert!(r.content.contains("thinking"), "reasoning part must not vanish: {}", r.content);
    }

    #[test]
    fn fallback_provider_retries_once_on_primary_error() {
        struct Stub {
            err: Option<String>,
            calls: std::sync::atomic::AtomicUsize,
        }
        impl Provider for Stub {
            fn name(&self) -> &str { "stub" }
            fn chat(&self, _m: &[Message], _t: &[ToolDef]) -> Result<AssistantReply, String> {
                self.calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                match &self.err {
                    Some(e) => Err(e.clone()),
                    None => Ok(AssistantReply::text("ok")),
                }
            }
        }
        let fb = FallbackProvider {
            primary: Box::new(Stub { err: Some("primary down".into()), calls: std::sync::atomic::AtomicUsize::new(0) }),
            fallback: Box::new(Stub { err: None, calls: std::sync::atomic::AtomicUsize::new(0) }),
        };
        let r = fb.chat(&[Message::user("hi")], &[]).unwrap();
        assert_eq!(r.content, "ok", "fallback must serve after primary error");
        let both = FallbackProvider {
            primary: Box::new(Stub { err: Some("context_length_exceeded".into()), calls: std::sync::atomic::AtomicUsize::new(0) }),
            fallback: Box::new(Stub { err: Some("also down".into()), calls: std::sync::atomic::AtomicUsize::new(0) }),
        };
        let e = both.chat(&[Message::user("hi")], &[]).unwrap_err();
        assert!(e.contains("context_length_exceeded"), "primary cause preserved: {e}");
        assert!(is_context_overflow_error(&e), "combined error still classifies: {e}");
    }

    #[test]
    fn mock_stream_emits_content_via_callback() {
        let p = MockProvider { model: "m".into() };
        let mut seen = String::new();
        let tok = CancelToken::new();
        let r = p.stream_chat(&[Message::user("hi")], &[], &tok, &mut |d| seen.push_str(d)).unwrap();
        assert_eq!(seen, r.content, "default stream emits reply content");
        assert!(!seen.is_empty());
    }

    #[test]
    fn stream_precancelled_never_calls_chat() {
        struct Count {
            calls: std::sync::atomic::AtomicUsize,
        }
        impl Provider for Count {
            fn name(&self) -> &str { "count" }
            fn chat(&self, _m: &[Message], _t: &[ToolDef]) -> Result<AssistantReply, String> {
                self.calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                Ok(AssistantReply::text("should not happen"))
            }
        }
        let p = Count { calls: std::sync::atomic::AtomicUsize::new(0) };
        let tok = CancelToken::new();
        tok.cancel();
        let err = p.stream_chat(&[Message::user("hi")], &[], &tok, &mut |_| {}).unwrap_err();
        assert!(is_cancelled_error(&err), "err: {err}");
        assert_eq!(p.calls.load(std::sync::atomic::Ordering::Relaxed), 0, "chat must not run when precancelled");
    }

    #[test]
    fn fallback_stream_uses_fallback_once() {
        struct Stub {
            err: Option<String>,
        }
        impl Provider for Stub {
            fn name(&self) -> &str { "stub" }
            fn chat(&self, _m: &[Message], _t: &[ToolDef]) -> Result<AssistantReply, String> {
                match &self.err {
                    Some(e) => Err(e.clone()),
                    None => Ok(AssistantReply::text("from fallback")),
                }
            }
        }
        let fb = FallbackProvider {
            primary: Box::new(Stub { err: Some("primary down".into()) }),
            fallback: Box::new(Stub { err: None }),
        };
        let mut seen = String::new();
        let r = fb.stream_chat(&[Message::user("hi")], &[], &CancelToken::new(), &mut |d| seen.push_str(d)).unwrap();
        assert_eq!(r.content, "from fallback");
        assert_eq!(seen, "from fallback");
    }

    #[cfg(feature = "http")]
    #[test]
    fn http_stream_sse_assembles_content_and_tool_calls() {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let Ok((mut sock, _)) = listener.accept() else { return };
            let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(10)));
            let mut raw = Vec::new();
            let mut buf = [0u8; 8192];
            let header_end = loop {
                match sock.read(&mut buf) {
                    Ok(0) | Err(_) => break None,
                    Ok(n) => {
                        raw.extend_from_slice(&buf[..n]);
                        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") { break Some(pos + 4); }
                    }
                }
            };
            let Some(hend) = header_end else { return };
            let head = String::from_utf8_lossy(&raw[..hend]).to_lowercase();
            let clen: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
            while raw.len() < hend + clen {
                match sock.read(&mut buf) { Ok(0) | Err(_) => break, Ok(n) => raw.extend_from_slice(&buf[..n]) }
            }
            assert!(String::from_utf8_lossy(&raw).contains("\"stream\":true"), "stream flag must be sent");
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"a.txt\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":5}}\n\n",
                "data: [DONE]\n\n"
            );
            let resp = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: text/event-stream\r\n\r\n{}", body.len(), body);
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        });
        let p = HttpProvider {
            endpoint: format!("http://127.0.0.1:{port}/chat"),
            model: "m-test".into(),
            api_key: "test-key".into(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let mut seen = String::new();
        let r = p.stream_chat(&[Message::user("hi")], &[], &CancelToken::new(), &mut |d| seen.push_str(d)).unwrap();
        assert_eq!(r.content, "Hello");
        assert_eq!(seen, "Hello");
        assert_eq!(r.tool_calls.len(), 1);
        assert_eq!(r.tool_calls[0].name, "read_file");
        assert!(r.tool_calls[0].arguments.contains("a.txt"), "args assembled: {}", r.tool_calls[0].arguments);
        assert_eq!(r.prompt_tokens, 10);
    }

    #[cfg(feature = "http")]
    #[test]
    fn http_stream_cancellation_stops_mid_stream() {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let Ok((mut sock, _)) = listener.accept() else { return };
            let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(10)));
            let mut buf = [0u8; 8192];
            let mut raw = Vec::new();
            loop {
                match sock.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => { raw.extend_from_slice(&buf[..n]); if raw.windows(4).any(|w| w == b"\r\n\r\n") { break; } }
                }
            }
            let first = "data: {\"choices\":[{\"delta\":{\"content\":\"first\"}}]}\n\n";
            let resp1 = format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Type: text/event-stream\r\n\r\n{:x}\r\n{}\r\n", first.len(), first);
            let _ = sock.write_all(resp1.as_bytes());
            let _ = sock.flush();
            std::thread::sleep(std::time::Duration::from_millis(600));
            let second = "data: {\"choices\":[{\"delta\":{\"content\":\"second\"}}]}\n\n";
            let resp2 = format!("{:x}\r\n{}\r\n0\r\n\r\n", second.len(), second);
            let _ = sock.write_all(resp2.as_bytes());
            let _ = sock.flush();
        });
        let p = HttpProvider {
            endpoint: format!("http://127.0.0.1:{port}/chat"),
            model: "m-test".into(),
            api_key: "test-key".into(),
            drop_reasoning: std::sync::atomic::AtomicBool::new(false),
            max_output_tokens: 0,
            temperature: 0.0,
        };
        let tok = CancelToken::new();
        let tok2 = tok.clone();
        let mut seen = String::new();
        let started = std::time::Instant::now();
        let err = p.stream_chat(&[Message::user("hi")], &[], &tok, &mut |d| { seen.push_str(d); tok2.cancel(); }).unwrap_err();
        assert!(is_cancelled_error(&err), "err: {err}");
        assert_eq!(seen, "first", "only the first delta delivered");
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "cancel must not wait for stream end: {:?}", started.elapsed());
    }

    #[test]
    fn cancel_token_from_static_shares_signal_flag() {
        static FLAG: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        FLAG.store(false, std::sync::atomic::Ordering::Relaxed);
        let tok = CancelToken::from_static(&FLAG);
        let cloned = tok.clone();
        assert!(!tok.is_cancelled());
        // What an async-signal handler does: a plain relaxed store.
        FLAG.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(tok.is_cancelled());
        assert!(cloned.is_cancelled());
        // A pre-cancelled static token aborts provider calls
        // before the transport is touched.
        let mock = MockProvider { model: "m".to_string() };
        let mut called = false;
        let err = mock
            .stream_chat(&[Message::user("hi")], &[], &tok, &mut |_| called = true)
            .unwrap_err();
        assert!(is_cancelled_error(&err), "err: {err}");
        assert!(!called, "cancelled token must not start a provider call");
        FLAG.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(!tok.is_cancelled());
    }

}
