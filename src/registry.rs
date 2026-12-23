//! Typed tool registry and atomic multi-file `apply_patch`.
//!
//! Every tool declares capability metadata (reads, writes, network, risk
//! class, cost profile) in one place. Tools are selected per task into a
//! bounded toolset instead of shipping every capability in every prompt.
//! Calls flow through the permission engine before the handler runs, and
//! every result carries the policy decision (action, risk, rule, reason)
//! so traces/audit show *why* a call was allowed, prompted, or refused.
//!
//! `apply_patch` is a unified-diff-style multi-file transaction:
//! all hunks are planned in memory first, then staged to sibling temp
//! files, then swapped in with backups. Any failure rolls the workspace
//! back to the exact pre-patch bytes (no half-applied multi-file edit).

use crate::contract::TaskContract;
use crate::events::{append_jsonl_safe, now_unix_ms};
use crate::json::Json;
use crate::policy::{PolicyAction, PolicyDecision, PolicyEngine, PolicyProfile, RiskClass};
use crate::sandbox::resolve_inside;
use crate::vault;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostProfile {
    pub est_tokens: u32,
    pub est_ms: u32,
}

impl CostProfile {
    pub fn new(est_tokens: u32, est_ms: u32) -> Self {
        Self {
            est_tokens,
            est_ms,
        }
    }

    pub fn to_json(&self) -> Json {
        let mut o = Json::object();
        o.insert("est_tokens", Json::num(self.est_tokens));
        o.insert("est_ms", Json::num(self.est_ms));
        o
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capabilities {
    pub reads: bool,
    pub writes: bool,
    pub network: bool,
    /// True when the tool can cause irreversible/outside effects if
    /// misused (shell, patch). Mutating workspace tools are `Risky`.
    pub risk: RiskClass,
    pub cost: CostProfile,
}

impl Capabilities {
    pub fn read() -> Self {
        Self {
            reads: true,
            writes: false,
            network: false,
            risk: RiskClass::Safe,
            cost: CostProfile::new(120, 5),
        }
    }

    pub fn write(risk: RiskClass) -> Self {
        Self {
            reads: true,
            writes: true,
            network: false,
            risk,
            cost: CostProfile::new(200, 20),
        }
    }

    pub fn network(est_tokens: u32) -> Self {
        Self {
            reads: false,
            writes: false,
            network: true,
            risk: RiskClass::Risky,
            cost: CostProfile::new(est_tokens, 500),
        }
    }

    pub fn to_json(&self) -> Json {
        let mut o = Json::object();
        o.insert("reads", Json::bool(self.reads));
        o.insert("writes", Json::bool(self.writes));
        o.insert("network", Json::bool(self.network));
        o.insert("risk", Json::str(self.risk.as_str()));
        o.insert("cost", self.cost.to_json());
        o
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub capabilities: Capabilities,
    /// JSON schema for arguments (same shape as provider tool defs).
    pub parameters: Json,
}

impl ToolSpec {
    pub fn to_json(&self) -> Json {
        let mut o = Json::object();
        o.insert("name", Json::str(&self.name));
        o.insert("description", Json::str(&self.description));
        o.insert("capabilities", self.capabilities.to_json());
        o.insert("parameters", self.parameters.clone());
        o
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub call_id: String,
    pub name: String,
    pub arguments: BTreeMap<String, Json>,
}

impl ToolCall {
    pub fn new(name: impl Into<String>, call_id: impl Into<String>) -> Self {
        Self {
            call_id: call_id.into(),
            name: name.into(),
            arguments: BTreeMap::new(),
        }
    }

    pub fn arg(mut self, key: impl Into<String>, value: Json) -> Self {
        self.arguments.insert(key.into(), value);
        self
    }

    pub fn arg_str(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.arguments.insert(key.into(), Json::str(value));
        self
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.arguments.get(key).and_then(|v| v.as_str())
    }

    pub fn to_json(&self) -> Json {
        let mut o = Json::object();
        o.insert("call_id", Json::str(&self.call_id));
        o.insert("name", Json::str(&self.name));
        let mut args = Json::object();
        for (k, v) in &self.arguments {
            args.insert(k.clone(), v.clone());
        }
        o.insert("arguments", args);
        o
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCallStatus {
    Ok,
    Error,
    Denied,
    NeedsApproval,
}

impl ToolCallStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ToolCallStatus::Ok => "ok",
            ToolCallStatus::Error => "error",
            ToolCallStatus::Denied => "denied",
            ToolCallStatus::NeedsApproval => "needs_approval",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    pub call_id: String,
    pub name: String,
    pub status: ToolCallStatus,
    pub output: String,
    pub error: Option<String>,
    pub policy_action: PolicyAction,
    pub policy_risk: RiskClass,
    pub policy_rule: String,
    pub policy_reason: String,
    pub timestamp_ms: u128,
}

impl ToolResult {
    pub fn ok(&self) -> bool {
        self.status == ToolCallStatus::Ok
    }

    pub fn to_json(&self) -> Json {
        let mut o = Json::object();
        o.insert("call_id", Json::str(&self.call_id));
        o.insert("name", Json::str(&self.name));
        o.insert("status", Json::str(self.status.as_str()));
        o.insert("output", Json::str(vault::redact(&self.output)));
        if let Some(e) = &self.error {
            o.insert("error", Json::str(vault::redact(e)));
        }
        o.insert("policy_action", Json::str(self.policy_action.as_str()));
        o.insert("policy_risk", Json::str(self.policy_risk.as_str()));
        o.insert("policy_rule", Json::str(&self.policy_rule));
        o.insert("policy_reason", Json::str(vault::redact(&self.policy_reason)));
        o.insert("timestamp_ms", Json::num(self.timestamp_ms));
        o
    }
}

#[derive(Debug, Clone)]
pub struct ToolRegistry {
    specs: BTreeMap<String, ToolSpec>,
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::standard()
    }
}

impl ToolRegistry {
    /// The 8 canonical workspace tools plus `apply_patch`.
    pub fn standard() -> Self {
        let mut r = Self {
            specs: BTreeMap::new(),
        };
        r.register(
            "list_files",
            "List workspace files (recursive, bounded).",
            Capabilities::read(),
            r#"{"type":"object","properties":{"path":{"type":"string"}}}"#,
        );
        r.register(
            "read_file",
            "Read a workspace file.",
            Capabilities::read(),
            r#"{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}"#,
        );
        r.register(
            "grep",
            "Search workspace text files (bounded results).",
            Capabilities::read(),
            r#"{"type":"object","properties":{"pattern":{"type":"string"},"path":{"type":"string"}},"required":["pattern"]}"#,
        );
        r.register(
            "stat_file",
            "Stat a workspace path.",
            Capabilities::read(),
            r#"{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}"#,
        );
        r.register(
            "write_file",
            "Write text to a workspace file (approval-gated).",
            Capabilities::write(RiskClass::Risky),
            r#"{"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"}},"required":["path","content"]}"#,
        );
        r.register(
            "append_file",
            "Append text to a workspace file (approval-gated).",
            Capabilities::write(RiskClass::Risky),
            r#"{"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"}},"required":["path","content"]}"#,
        );
        r.register(
            "edit_file",
            "Replace an exact unique string in a workspace file (approval-gated).",
            Capabilities::write(RiskClass::Risky),
            r#"{"type":"object","properties":{"path":{"type":"string"},"find":{"type":"string"},"replace":{"type":"string"},"replace_all":{"type":"boolean"}},"required":["path","find","replace"]}"#,
        );
        r.register(
            "apply_patch",
            "Atomically apply a unified-diff-style multi-file patch; rolls back on any failure.",
            Capabilities::write(RiskClass::Risky),
            r#"{"type":"object","properties":{"patch":{"type":"string"}},"required":["patch"]}"#,
        );
        r.register(
            "run_shell",
            "Run a shell command inside the sandbox (permission-engine classified; approval-gated).",
            Capabilities {
                reads: true,
                writes: true,
                network: true,
                risk: RiskClass::Destructive,
                cost: CostProfile::new(300, 2000),
            },
            r#"{"type":"object","properties":{"command":{"type":"string"},"cwd":{"type":"string"}},"required":["command"]}"#,
        );
        r.register(
            "spawn_swarm",
            "Run bounded worker sub-agents on contracts (explore read-only; implement/trial mutate under approval, host verifies).",
            Capabilities::write(RiskClass::Risky),
            r#"{"type":"object","properties":{"task":{"type":"string"},"workers":{"type":"integer"},"mode":{"type":"string"},"contracts":{"type":"array"}},"required":["contracts"]}"#,
        );
        r.register(
            "web_fetch",
            "Fetch a URL through the guarded client (SSRF/allowlist/robots) as readable text.",
            Capabilities {
                reads: true,
                writes: false,
                network: true,
                risk: RiskClass::Safe,
                cost: CostProfile::new(200, 500),
            },
            r#"{"type":"object","properties":{"url":{"type":"string"}},"required":["url"]}"#,
        );
        r.register(
            "web_search",
            "Search the web via the guarded client; fetch results before citing.",
            Capabilities {
                reads: true,
                writes: false,
                network: true,
                risk: RiskClass::Safe,
                cost: CostProfile::new(200, 500),
            },
            r#"{"type":"object","properties":{"query":{"type":"string"}},"required":["query"]}"#,
        );
        r.register(
            "git",
            "Git status/diff/log/branches/worktrees (read-only) plus approval-gated worktree/branch creation.",
            Capabilities::write(RiskClass::Risky),
            r#"{"type":"object","properties":{"action":{"type":"string"}},"required":["action"]}"#,
        );
        r.register(
            "browser",
            "Headless browser load (readable text) or screenshot inside the workspace.",
            Capabilities {
                reads: true,
                writes: true,
                network: true,
                risk: RiskClass::Safe,
                cost: CostProfile::new(400, 2000),
            },
            r#"{"type":"object","properties":{"url":{"type":"string"}},"required":["url"]}"#,
        );
        r
    }

    pub fn register(
        &mut self,
        name: &str,
        description: &str,
        capabilities: Capabilities,
        parameters_json: &str,
    ) {
        let parameters = Json::parse(parameters_json).unwrap_or_else(|_| Json::object());
        self.specs.insert(
            name.to_string(),
            ToolSpec {
                name: name.to_string(),
                description: description.to_string(),
                capabilities,
                parameters,
            },
        );
    }

    pub fn spec(&self, name: &str) -> Option<&ToolSpec> {
        self.specs.get(name)
    }

    pub fn names(&self) -> Vec<String> {
        self.specs.keys().cloned().collect()
    }

    pub fn specs(&self) -> Vec<&ToolSpec> {
        self.specs.values().collect()
    }

    /// Per-task tool selection. Profiles are explicit and bounded so a
    /// read-only investigation never receives shell or patch tools.
    pub fn toolset(&self, profile: &str) -> Vec<&ToolSpec> {
        let allowed: &[&str] = match profile {
            "read-only" => &["list_files", "read_file", "grep", "stat_file"],
            "edit" => &[
                "list_files",
                "read_file",
                "grep",
                "stat_file",
                "write_file",
                "append_file",
                "edit_file",
                "apply_patch",
            ],
            "full" | "workspace" => &[
                "list_files",
                "read_file",
                "grep",
                "stat_file",
                "write_file",
                "append_file",
                "edit_file",
                "apply_patch",
                "run_shell",
            ],
            _ => &["list_files", "read_file", "grep", "stat_file"],
        };
        let mut out: Vec<&ToolSpec> = allowed
            .iter()
            .filter_map(|n| self.specs.get(*n))
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// Select a toolset from a task contract: network-bearing tasks may
    /// request shell/network-capable tools; otherwise default to `edit`
    /// when requirements mention code changes, read-only for pure
    /// inspection. Unknown goals fail closed to read-only.
    pub fn toolset_for_contract(&self, contract: &TaskContract) -> Vec<&ToolSpec> {
        let goal = contract.goal.to_ascii_lowercase();
        let wants_shell = contract.constraints.network_allowlist.len() > 0
            || goal.contains("cargo test")
            || goal.contains("run test")
            || goal.contains("build")
            || goal.contains("verify")
            || goal.contains("shell");
        let wants_edit = goal.contains("write")
            || goal.contains("edit")
            || goal.contains("fix")
            || goal.contains("add")
            || goal.contains("change");
        if wants_shell {
            self.toolset("full")
        } else if wants_edit {
            self.toolset("edit")
        } else {
            self.toolset("read-only")
        }
    }

    /// Authorize and execute one tool call through the permission engine.
    /// `executor` runs the concrete tool only after policy allows it and
    /// receives the validated call. Every result carries the policy
    /// decision and is appended to `<trace>` when provided.
    pub fn dispatch<F>(
        &self,
        call: &ToolCall,
        workspace: &Path,
        policy: &mut PolicyEngine,
        approved: bool,
        trace_path: Option<&Path>,
        mut executor: F,
    ) -> ToolResult
    where
        F: FnMut(&ToolCall) -> Result<String, String>,
    {
        let Some(spec) = self.spec(&call.name) else {
            // Unknown tools are refused and audited, never dispatched.
            let decision = policy.evaluate_read("<unknown>");
            let result = ToolResult {
                call_id: call.call_id.clone(),
                name: call.name.clone(),
                status: ToolCallStatus::Denied,
                output: String::new(),
                error: Some(format!("unknown tool: {}", call.name)),
                policy_action: PolicyAction::Refuse,
                policy_risk: RiskClass::Unknown,
                policy_rule: "unknown-tool".to_string(),
                policy_reason: "tool is not registered; refusing dispatch".to_string(),
                timestamp_ms: now_unix_ms(),
            };
            let _ = decision;
            self.trace(&result, trace_path);
            return result;
        };
        let decision: PolicyDecision = if call.name == "run_shell" {
            let command = call.get_str("command").unwrap_or("");
            policy.evaluate_shell(command, workspace)
        } else if spec.capabilities.network {
            let host = call
                .get_str("url")
                .and_then(extract_url_host)
                .unwrap_or_default();
            let payload = call.to_json().to_string_compact();
            policy.evaluate_network(&host, payload.as_bytes(), approved)
        } else if spec.capabilities.writes {
            let path = call
                .get_str("path")
                .unwrap_or_else(|| if call.name == "apply_patch" { "<patch>" } else { "" });
            policy.evaluate_write(path, approved)
        } else {
            let path = call.get_str("path").unwrap_or(".");
            policy.evaluate_read(path)
        };
        let status_outcome: Result<String, (ToolCallStatus, String)> = match decision.action {
            PolicyAction::Refuse => Err((
                ToolCallStatus::Denied,
                format!(
                    "policy refused {} ({}): {}",
                    call.name,
                    decision.matched_rule,
                    decision.reason
                ),
            )),
            PolicyAction::Prompt if !approved => Err((
                ToolCallStatus::NeedsApproval,
                format!(
                    "policy requires approval for {} ({}): {}",
                    call.name,
                    decision.matched_rule,
                    decision.reason
                ),
            )),
            PolicyAction::Auto | PolicyAction::Prompt => executor(call).map_err(|e| {
                (
                    ToolCallStatus::Error,
                    vault::redact(&e),
                )
            }),
        };
        let result = match status_outcome {
            Ok(output) => ToolResult {
                call_id: call.call_id.clone(),
                name: call.name.clone(),
                status: ToolCallStatus::Ok,
                output: vault::redact(&output),
                error: None,
                policy_action: decision.action,
                policy_risk: decision.risk,
                policy_rule: decision.matched_rule.clone(),
                policy_reason: decision.reason.clone(),
                timestamp_ms: now_unix_ms(),
            },
            Err((status, error)) => ToolResult {
                call_id: call.call_id.clone(),
                name: call.name.clone(),
                status,
                output: String::new(),
                error: Some(vault::redact(&error)),
                policy_action: decision.action,
                policy_risk: decision.risk,
                policy_rule: decision.matched_rule.clone(),
                policy_reason: decision.reason.clone(),
                timestamp_ms: now_unix_ms(),
            },
        };
        self.trace(&result, trace_path);
        result
    }

    fn trace(&self, result: &ToolResult, trace_path: Option<&Path>) {
        if let Some(path) = trace_path {
            let line = result.to_json().to_string_compact();
            let _ = append_jsonl_safe(path, &line);
        }
    }
}

fn extract_url_host(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let hostport = rest.split(['/', '?', '#']).next()?;
    let host = hostport.rsplit('@').next()?;
    let host = if host.starts_with('[') {
        host.split(']').next().map(|h| format!("{h}]"))?
    } else {
        host.split(':').next()?.to_string()
    };
    if host.is_empty() {
        None
    } else {
        Some(host.to_ascii_lowercase())
    }
}

// ---------------------------------------------------------------------------
// Atomic multi-file patch
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchHunk {
    pub old_start: usize,
    pub old_count: usize,
    pub new_start: usize,
    pub new_count: usize,
    pub lines: Vec<PatchLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchLine {
    pub kind: char,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchFile {
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub hunks: Vec<PatchHunk>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchError {
    Malformed(String),
    UnsafePath(String),
    Conflict(String),
    Io(String),
}

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PatchError::Malformed(m) => write!(f, "malformed patch: {m}"),
            PatchError::UnsafePath(m) => write!(f, "unsafe patch path: {m}"),
            PatchError::Conflict(m) => write!(f, "patch conflict: {m}"),
            PatchError::Io(m) => write!(f, "patch io error: {m}"),
        }
    }
}

impl std::error::Error for PatchError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchOutcome {
    pub files_changed: Vec<String>,
    pub insertions: usize,
    pub deletions: usize,
    pub created: Vec<String>,
    pub deleted: Vec<String>,
}

fn parse_patch_path(raw: &str) -> Option<String> {
    let p = raw.split('\t').next().unwrap_or(raw).trim();
    if p == "/dev/null" {
        return None;
    }
    let p = p
        .strip_prefix("a/")
        .or_else(|| p.strip_prefix("b/"))
        .unwrap_or(p);
    Some(p.to_string())
}

/// Parse a unified-diff-style multi-file patch into file sections/hunks.
pub fn parse_patch(patch: &str) -> Result<Vec<PatchFile>, PatchError> {
    let lines: Vec<&str> = patch.lines().collect();
    let mut files: Vec<PatchFile> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() || line.starts_with('#') {
            i += 1;
            continue;
        }
        if let Some(rest) = line.strip_prefix("--- ") {
            let old_path = parse_patch_path(rest);
            i += 1;
            if i >= lines.len() || !lines[i].starts_with("+++ ") {
                return Err(PatchError::Malformed(
                    "--- header must be followed by +++ header".into(),
                ));
            }
            let new_path = parse_patch_path(&lines[i]["+++ ".len()..]);
            if old_path.is_none() && new_path.is_none() {
                return Err(PatchError::Malformed(
                    "both old and new paths are /dev/null".into(),
                ));
            }
            i += 1;
            let mut hunks = Vec::new();
            while i < lines.len() && lines[i].starts_with("@@ ") {
                let header = lines[i];
                let end = header
                    .find(" @@")
                    .ok_or_else(|| PatchError::Malformed(format!("bad hunk header: {header}")))?;
                let inside = &header[3..end];
                let mut parts = inside.split_whitespace();
                let old = parts
                    .next()
                    .and_then(|s| s.strip_prefix('-'))
                    .ok_or_else(|| PatchError::Malformed(format!("bad hunk old range: {header}")))?;
                let new = parts
                    .next()
                    .and_then(|s| s.strip_prefix('+'))
                    .ok_or_else(|| PatchError::Malformed(format!("bad hunk new range: {header}")))?;
                let parse_range = |s: &str| -> Result<(usize, usize), PatchError> {
                    let mut it = s.split(',');
                    let start = it
                        .next()
                        .unwrap_or("")
                        .parse::<usize>()
                        .map_err(|_| PatchError::Malformed(format!("bad range: {s}")))?;
                    let count = match it.next() {
                        Some(c) => c
                            .parse::<usize>()
                            .map_err(|_| PatchError::Malformed(format!("bad count: {s}")))?,
                        None => 1,
                    };
                    Ok((start, count))
                };
                let (old_start, old_count) = parse_range(old)?;
                let (new_start, new_count) = parse_range(new)?;
                i += 1;
                let mut hunk_lines = Vec::new();
                let mut old_seen = 0usize;
                let mut new_seen = 0usize;
                while i < lines.len() && (old_seen < old_count || new_seen < new_count) {
                    let l = lines[i];
                    if l.starts_with('\\') {
                        // "\ No newline at end of file" marker
                        i += 1;
                        continue;
                    }
                    let Some(first) = l.chars().next() else {
                        // A bare empty line in a diff means empty context line.
                        hunk_lines.push(PatchLine {
                            kind: ' ',
                            content: String::new(),
                        });
                        old_seen += 1;
                        new_seen += 1;
                        i += 1;
                        continue;
                    };
                    let content = l[first.len_utf8()..].to_string();
                    match first {
                        ' ' => {
                            old_seen += 1;
                            new_seen += 1;
                        }
                        '-' => {
                            old_seen += 1;
                        }
                        '+' => {
                            new_seen += 1;
                        }
                        other => {
                            return Err(PatchError::Malformed(format!(
                                "unexpected hunk line prefix {other:?}: {l}"
                            )))
                        }
                    }
                    if old_seen > old_count || new_seen > new_count {
                        return Err(PatchError::Malformed(format!(
                            "hunk counts exceed header ({old_count},{new_count}) at line {}",
                            i + 1
                        )));
                    }
                    hunk_lines.push(PatchLine {
                        kind: first,
                        content,
                    });
                    i += 1;
                }
                if old_seen != old_count || new_seen != new_count {
                    return Err(PatchError::Malformed(format!(
                        "hunk body counts ({old_seen},{new_seen}) do not match header ({old_count},{new_count})"
                    )));
                }
                hunks.push(PatchHunk {
                    old_start,
                    old_count,
                    new_start,
                    new_count,
                    lines: hunk_lines,
                });
            }
            if old_path.is_some() && new_path.is_some() && old_path != new_path {
                return Err(PatchError::Malformed(format!(
                    "renames are not supported (old={:?}, new={:?})",
                    old_path, new_path
                )));
            }
            if hunks.is_empty() && old_path.is_some() && new_path.is_some() {
                return Err(PatchError::Malformed(format!(
                    "no hunks for file {}",
                    new_path.unwrap_or_default()
                )));
            }
            if hunks.is_empty() && old_path.is_some() && new_path.is_none() {
                // Empty file deletion: valid, represented by headers.
            }
            files.push(PatchFile {
                old_path,
                new_path,
                hunks,
            });
        } else {
            return Err(PatchError::Malformed(format!(
                "unexpected line {}: {line}",
                i + 1
            )));
        }
    }
    if files.is_empty() {
        return Err(PatchError::Malformed("patch contains no file sections".into()));
    }
    Ok(files)
}

fn split_content_lines(text: &str) -> (Vec<String>, bool) {
    if text.is_empty() {
        return (Vec::new(), false);
    }
    let trailing = text.ends_with('\n');
    let body = if trailing { &text[..text.len() - 1] } else { text };
    (body.split('\n').map(str::to_string).collect(), trailing)
}

fn join_content_lines(lines: &[String], trailing_newline: bool) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut s = lines.join("\n");
    if trailing_newline {
        s.push('\n');
    }
    s
}

fn apply_hunks(
    path: &str,
    original: &str,
    hunks: &[PatchHunk],
) -> Result<(String, usize, usize), PatchError> {
    let (mut lines, mut trailing) = split_content_lines(original);
    let was_empty = original.is_empty();
    let mut offset: isize = 0;
    let mut insertions = 0usize;
    let mut deletions = 0usize;
    for (hi, hunk) in hunks.iter().enumerate() {
        let old_block: Vec<&str> = hunk
            .lines
            .iter()
            .filter(|l| l.kind == ' ' || l.kind == '-')
            .map(|l| l.content.as_str())
            .collect();
        let new_block: Vec<String> = hunk
            .lines
            .iter()
            .filter(|l| l.kind == ' ' || l.kind == '+')
            .map(|l| l.content.clone())
            .collect();
        let expected = if hunk.old_start == 0 {
            0isize
        } else {
            hunk.old_start as isize - 1 + offset
        }
        .max(0) as usize;
        let insertions_here = hunk.lines.iter().filter(|l| l.kind == '+').count();
        let deletions_here = hunk.lines.iter().filter(|l| l.kind == '-').count();
        let matches_at = |at: usize| -> bool {
            if at + old_block.len() > lines.len() {
                return false;
            }
            old_block
                .iter()
                .enumerate()
                .all(|(j, want)| lines[at + j] == *want)
        };
        let position = if old_block.is_empty() {
            expected.min(lines.len())
        } else if matches_at(expected) {
            expected
        } else {
            // Search forward from the cursor for exact context/removal
            // block; never fuzz content.
            let cursor = expected.min(lines.len());
            let mut found = None;
            for at in cursor..=lines.len().saturating_sub(old_block.len()) {
                if matches_at(at) {
                    found = Some(at);
                    break;
                }
            }
            match found {
                Some(at) => at,
                None => {
                    return Err(PatchError::Conflict(format!(
                        "hunk {hi} for {path} does not match workspace content (context not found)"
                    )))
                }
            }
        };
        lines.splice(position..position + old_block.len(), new_block);
        let delta = insertions_here as isize - deletions_here as isize;
        offset += delta;
        insertions += insertions_here;
        deletions += deletions_here;
    }
    if was_empty && !lines.is_empty() {
        trailing = true;
    }
    Ok((join_content_lines(&lines, trailing), insertions, deletions))
}

struct PlannedOp {
    rel: String,
    full: PathBuf,
    /// None = delete file.
    new_content: Option<String>,
    created: bool,
}

/// Apply a unified-diff-style multi-file patch atomically. All hunks are
/// validated and computed against original contents before the first
/// write; staged temp files are swapped with backups and any failure
/// restores every file to its exact original bytes.
pub fn apply_patch(workspace: &Path, patch: &str) -> Result<PatchOutcome, PatchError> {
    apply_patch_inner(workspace, patch, None)
}

fn apply_patch_inner(
    workspace: &Path,
    patch: &str,
    fail_after_ops: Option<usize>,
) -> Result<PatchOutcome, PatchError> {
    if vault::contains_secret(patch) {
        return Err(PatchError::Malformed(
            "patch contains secret-looking material; refusing to apply".into(),
        ));
    }
    let files = parse_patch(patch)?;
    let ws_canon = std::fs::canonicalize(workspace)
        .map_err(|e| PatchError::Io(format!("workspace unavailable: {e}")))?;
    let mut ops: Vec<PlannedOp> = Vec::new();
    let mut seen: BTreeMap<String, ()> = BTreeMap::new();
    let mut insertions = 0usize;
    let mut deletions = 0usize;
    for pf in &files {
        let rel = match (&pf.old_path, &pf.new_path) {
            (None, Some(n)) => n.clone(),
            (Some(o), None) => o.clone(),
            (Some(o), Some(_)) => o.clone(),
            (None, None) => unreachable!("validated in parser"),
        };
        if rel.trim().is_empty() {
            return Err(PatchError::UnsafePath("empty path".into()));
        }
        if !seen.insert(rel.clone(), ()).is_none() {
            return Err(PatchError::Malformed(format!(
                "duplicate file section for {rel}"
            )));
        }
        let full = resolve_inside(&ws_canon, &rel)
            .map_err(|e| PatchError::UnsafePath(format!("{rel}: {e}")))?;
        if let Ok(meta) = std::fs::symlink_metadata(&full) {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(PatchError::UnsafePath(format!(
                    "{rel} is a symlink or not a regular file"
                )));
            }
        }
        let is_new = pf.old_path.is_none();
        let is_delete = pf.new_path.is_none();
        if is_new {
            if full.exists() {
                return Err(PatchError::Conflict(format!(
                    "{rel} already exists; refusing create patch"
                )));
            }
            let mut content = String::new();
            // Build from hunks as insertions into empty file. A new file
            // patch may have context-free additions.
            let fake = String::new();
            let (out, ins, del) = apply_hunks(&rel, &fake, &pf.hunks)
                .map_err(|e| PatchError::Conflict(format!("{rel}: {e}")))?;
            content.push_str(&out);
            insertions += ins;
            deletions += del;
            ops.push(PlannedOp {
                rel,
                full,
                new_content: Some(content),
                created: true,
            });
        } else {
            let meta = std::fs::metadata(&full).map_err(|_| {
                PatchError::Conflict(format!("{rel} does not exist for modification"))
            })?;
            if meta.len() > 8 * 1024 * 1024 {
                return Err(PatchError::Io(format!("{rel} exceeds patch size cap")));
            }
            let original = std::fs::read(&full).map_err(|e| PatchError::Io(e.to_string()))?;
            if crate::sandbox::looks_binary(&original) {
                return Err(PatchError::Conflict(format!(
                    "{rel} is binary; text patch refused"
                )));
            }
            let original = String::from_utf8(original)
                .map_err(|_| PatchError::Conflict(format!("{rel} is not UTF-8 text")))?;
            if is_delete {
                deletions += pf
                    .hunks
                    .iter()
                    .flat_map(|h| h.lines.iter())
                    .filter(|l| l.kind == '-')
                    .count();
                ops.push(PlannedOp {
                    rel,
                    full,
                    new_content: None,
                    created: false,
                });
            } else {
                let (out, ins, del) = apply_hunks(&rel, &original, &pf.hunks)
                    .map_err(|e| PatchError::Conflict(format!("{rel}: {e}")))?;
                insertions += ins;
                deletions += del;
                ops.push(PlannedOp {
                    rel,
                    full,
                    new_content: Some(out),
                    created: false,
                });
            }
        }
    }
    if ops.is_empty() {
        return Err(PatchError::Malformed("no file operations".into()));
    }

    // Stage phase: write every replacement to a sibling temp file first.
    let nonce = format!("{}-{}", std::process::id(), now_unix_ms());
    struct Staged {
        op_idx: usize,
        temp: Option<PathBuf>,
        backup: Option<PathBuf>,
        dirs_created: Vec<PathBuf>,
    }
    let mut staged: Vec<Staged> = Vec::new();
    let cleanup = |staged: &mut Vec<Staged>, ops: &[PlannedOp], restore: bool| {
        for s in staged.iter().rev() {
            if restore {
                // Restore backup if we moved an original.
                if let Some(backup) = &s.backup {
                    if backup.exists() {
                        let _ = std::fs::remove_file(&ops[s.op_idx].full);
                        let _ = std::fs::rename(backup, &ops[s.op_idx].full);
                    }
                } else if ops[s.op_idx].created {
                    let _ = std::fs::remove_file(&ops[s.op_idx].full);
                }
            }
            if let Some(temp) = &s.temp {
                let _ = std::fs::remove_file(temp);
            }
            if let Some(backup) = &s.backup {
                let _ = std::fs::remove_file(backup);
            }
            for dir in s.dirs_created.iter().rev() {
                let _ = std::fs::remove_dir(dir);
            }
        }
    };

    for (idx, op) in ops.iter().enumerate() {
        let parent = op
            .full
            .parent()
            .ok_or_else(|| PatchError::UnsafePath(format!("{} has no parent", op.rel)))?;
        let mut dirs_created = Vec::new();
        if !parent.exists() {
            // Create missing parents one level at a time, recording each
            // so rollback can remove them.
            let mut missing = Vec::new();
            let mut cursor = parent.to_path_buf();
            while !cursor.exists() {
                // Ensure the parent chain does not escape via symlink.
                let probe = cursor
                    .strip_prefix(&ws_canon)
                    .unwrap_or(&cursor)
                    .to_string_lossy()
                    .into_owned();
                if resolve_inside(&ws_canon, &probe).is_err() {
                    return Err(PatchError::UnsafePath(format!(
                        "{} parent escapes workspace",
                        op.rel
                    )));
                }
                missing.push(cursor.clone());
                if !cursor.pop() {
                    break;
                }
            }
            for dir in missing.into_iter().rev() {
                std::fs::create_dir(&dir)
                    .map_err(|e| PatchError::Io(format!("create {}: {e}", dir.display())))?;
                dirs_created.push(dir);
            }
        }
        let mut entry = Staged {
            op_idx: idx,
            temp: None,
            backup: None,
            dirs_created,
        };
        if let Some(content) = &op.new_content {
            let temp = parent.join(format!(".autopatch-{nonce}-{idx}.tmp"));
            let write_res = (|| -> std::io::Result<()> {
                use std::io::Write as _;
                let mut f = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&temp)?;
                f.write_all(content.as_bytes())?;
                f.sync_all()?;
                Ok(())
            })();
            if let Err(e) = write_res {
                let _ = std::fs::remove_file(&temp);
                staged.push(entry);
                cleanup(&mut staged, &ops, false);
                return Err(PatchError::Io(format!("stage {}: {e}", op.rel)));
            }
            entry.temp = Some(temp);
        }
        staged.push(entry);
    }

    // Commit phase: move originals to backups, then temps into place.
    let mut applied: Vec<usize> = Vec::new();
    for (idx, op) in ops.iter().enumerate() {
        if let Some(limit) = fail_after_ops {
            if idx >= limit {
                cleanup(&mut staged, &ops, true);
                // Cleanup consumed backups/temps; clear markers.
                for s in staged.iter_mut() {
                    s.backup = None;
                    s.temp = None;
                    s.dirs_created.clear();
                }
                return Err(PatchError::Io(format!(
                    "injected failure after {limit} file operations"
                )));
            }
        }
        let entry = &mut staged[idx];
        if !op.created {
            let backup = op
                .full
                .parent()
                .unwrap()
                .join(format!(".autopatch-{nonce}-{idx}.bak"));
            if let Err(e) = std::fs::rename(&op.full, &backup) {
                cleanup(&mut staged, &ops, true);
                return Err(PatchError::Io(format!(
                    "backup {}: {e}",
                    op.rel
                )));
            }
            entry.backup = Some(backup);
        }
        if let Some(temp) = entry.temp.take() {
            if let Err(e) = std::fs::rename(&temp, &op.full) {
                // Put temp path back so cleanup removes it.
                entry.temp = Some(temp);
                cleanup(&mut staged, &ops, true);
                return Err(PatchError::Io(format!("commit {}: {e}", op.rel)));
            }
        }
        applied.push(idx);
    }
    // Success: drop backups (originals obsolete), keep created dirs.
    for s in &staged {
        if let Some(backup) = &s.backup {
            let _ = std::fs::remove_file(backup);
        }
    }
    // Sync parent dirs best-effort for crash durability.
    for op in &ops {
        if let Some(parent) = op.full.parent() {
            if let Ok(d) = std::fs::File::open(parent) {
                let _ = d.sync_all();
            }
        }
    }
    let mut files_changed: Vec<String> = Vec::new();
    let mut created = Vec::new();
    let mut deleted = Vec::new();
    for op in &ops {
        files_changed.push(op.rel.clone());
        if op.created {
            created.push(op.rel.clone());
        }
        if op.new_content.is_none() {
            deleted.push(op.rel.clone());
        }
    }
    Ok(PatchOutcome {
        files_changed,
        insertions,
        deletions,
        created,
        deleted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("ab-registry-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn registry_metadata_per_task_toolsets_and_policy_decisions() {
        let reg = ToolRegistry::standard();
        assert_eq!(reg.spec("read_file").unwrap().capabilities.risk, RiskClass::Safe);
        assert!(reg.spec("run_shell").unwrap().capabilities.network);
        assert!(reg.spec("apply_patch").unwrap().capabilities.writes);
        let read: Vec<String> = reg.toolset("read-only").iter().map(|s| s.name.clone()).collect();
        assert_eq!(read, vec!["grep", "list_files", "read_file", "stat_file"]);
        let edit: Vec<String> = reg.toolset("edit").iter().map(|s| s.name.clone()).collect();
        assert!(edit.contains(&"apply_patch".to_string()));
        assert!(!edit.contains(&"run_shell".to_string()));
        let full = reg.toolset("full");
        assert!(full.iter().any(|s| s.name == "run_shell"));

        // Contract-driven selection.
        let edit_contract = TaskContract::new(
            "write a.txt: hello",
            vec![crate::contract::AcceptanceCriterion::new(
                "c1",
                "a exists",
                crate::contract::CriterionCheck::FileExists { path: "a.txt".into() },
            )],
        );
        let ts = reg.toolset_for_contract(&edit_contract);
        assert!(ts.iter().any(|s| s.name == "apply_patch"));
        assert!(!ts.iter().any(|s| s.name == "run_shell"));
        let shell_contract = TaskContract::new(
            "run cargo test and fix",
            vec![crate::contract::AcceptanceCriterion::new(
                "c1",
                "verify",
                crate::contract::CriterionCheck::VerifyCommand { command: "cargo test".into() },
            )],
        );
        assert!(reg.toolset_for_contract(&shell_contract).iter().any(|s| s.name == "run_shell"));
        let read_contract = TaskContract::new(
            "explain the code",
            vec![crate::contract::AcceptanceCriterion::new(
                "c1",
                "file",
                crate::contract::CriterionCheck::FileExists { path: "src/lib.rs".into() },
            )],
        );
        assert!(!reg.toolset_for_contract(&read_contract)
            .iter()
            .any(|s| s.name == "write_file" || s.name == "run_shell"));

        // Dispatch carries policy decision and audits trace; refusals
        // never call executor.
        let ws = tmp("dispatch");
        let trace = ws.join(".autobuild").join("tool-trace.jsonl");
        std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
        let mut strict = PolicyEngine::new(PolicyProfile::strict(), None);
        let call = ToolCall::new("read_file", "c1").arg_str("path", "a.txt");
        let mut called = false;
        let res = reg.dispatch(&call, &ws, &mut strict, false, Some(&trace), |_| {
            called = true;
            Ok("content".into())
        });
        assert!(res.ok());
        assert!(called);
        assert_eq!(res.policy_action, PolicyAction::Auto);
        assert_eq!(res.policy_risk, RiskClass::Safe);
        assert_eq!(res.policy_rule, "read");

        // Strict profile prompts on write without approval; executor not run.
        let write_call = ToolCall::new("write_file", "c2")
            .arg_str("path", "a.txt")
            .arg_str("content", "hi");
        let mut invoked = false;
        let res2 = reg.dispatch(&write_call, &ws, &mut strict, false, Some(&trace), |_| {
            invoked = true;
            Ok("wrote".into())
        });
        assert!(!invoked);
        assert_eq!(res2.status, ToolCallStatus::NeedsApproval);
        assert_eq!(res2.policy_action, PolicyAction::Prompt);
        // Approved write runs.
        let res3 = reg.dispatch(&write_call, &ws, &mut strict, true, Some(&trace), |_| {
            Ok("wrote".into())
        });
        assert!(res3.ok());
        assert_eq!(res3.policy_action, PolicyAction::Auto);
        // Refused shell with obfuscation never executes.
        let sneaky = ToolCall::new("run_shell", "c3").arg_str("command", "eval $(id)");
        let mut shell_ran = false;
        let res4 = reg.dispatch(&sneaky, &ws, &mut strict, true, Some(&trace), |_| {
            shell_ran = true;
            Ok("no".into())
        });
        assert!(!shell_ran);
        assert_eq!(res4.status, ToolCallStatus::Denied);
        assert_eq!(res4.policy_action, PolicyAction::Refuse);
        assert_eq!(res4.policy_risk, RiskClass::Destructive);
        // Unknown tool denied, no executor.
        let unknown = ToolCall::new("exfiltrate_everything", "c4");
        let mut ran_unknown = false;
        let res5 = reg.dispatch(&unknown, &ws, &mut strict, true, Some(&trace), |_| {
            ran_unknown = true;
            Ok(String::new())
        });
        assert!(!ran_unknown);
        assert_eq!(res5.status, ToolCallStatus::Denied);
        // Trace records every call with policy decision, redacted.
        let trace_text = std::fs::read_to_string(&trace).unwrap();
        assert_eq!(trace_text.lines().count(), 5, "{trace_text}");
        assert!(trace_text.contains("\"policy_action\":\"allow\""), "{trace_text}");
        assert!(trace_text.contains("\"policy_action\":\"prompt\""), "{trace_text}");
        assert!(trace_text.contains("\"policy_action\":\"refuse\""), "{trace_text}");
        assert!(trace_text.contains("\"policy_rule\":\"safe-allowlist:git status\"")
            || trace_text.contains("\"policy_rule\":\"obfuscated\"" )
            || trace_text.contains("command-substitution"));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn apply_patch_multi_file_create_edit_delete_atomic() {
        let ws = tmp("patch-ok");
        std::fs::write(ws.join("a.txt"), "line1\nline2\nline3\n").unwrap();
        std::fs::write(ws.join("b.txt"), "old b\n").unwrap();
        let patch = "\
--- a/a.txt
+++ b/a.txt
@@ -1,3 +1,4 @@
 line1
-line2
+line2 changed
+extra
 line3
--- a/b.txt
+++ /dev/null
@@ -1 +0,0 @@
-old b
--- /dev/null
+++ b/sub/new.txt
@@ -0,0 +1,2 @@
+fresh
+file
";
        let out = apply_patch(&ws, patch).expect("patch applies");
        assert_eq!(
            std::fs::read_to_string(ws.join("a.txt")).unwrap(),
            "line1\nline2 changed\nextra\nline3\n"
        );
        assert!(!ws.join("b.txt").exists());
        assert_eq!(
            std::fs::read_to_string(ws.join("sub").join("new.txt")).unwrap(),
            "fresh\nfile\n"
        );
        assert_eq!(out.files_changed, vec!["a.txt", "b.txt", "sub/new.txt"]);
        assert_eq!(out.created, vec!["sub/new.txt"]);
        assert_eq!(out.deleted, vec!["b.txt"]);
        assert_eq!(out.insertions, 4);
        assert_eq!(out.deletions, 2);
        // No temp/backup files leaked.
        for entry in std::fs::read_dir(&ws).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            assert!(!name.starts_with(".autopatch"), "leaked {name}");
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn apply_patch_conflict_leaves_all_files_untouched() {
        let ws = tmp("patch-conflict");
        std::fs::write(ws.join("a.txt"), "alpha\n").unwrap();
        std::fs::write(ws.join("b.txt"), "expected\n").unwrap();
        let patch = "\
--- a/a.txt
+++ b/a.txt
@@ -1 +1 @@
-alpha
+ALPHA
--- a/b.txt
+++ b/b.txt
@@ -1 +1 @@
-mismatched
+CHANGED
";
        let err = apply_patch(&ws, patch).expect_err("conflict must fail");
        assert!(matches!(err, PatchError::Conflict(_)), "{err:?}");
        assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "alpha\n");
        assert_eq!(std::fs::read_to_string(ws.join("b.txt")).unwrap(), "expected\n");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn apply_patch_rolls_back_after_injected_mid_commit_failure() {
        let ws = tmp("patch-rollback");
        std::fs::write(ws.join("a.txt"), "a-old\n").unwrap();
        std::fs::write(ws.join("b.txt"), "b-old\n").unwrap();
        let patch = "\
--- a/a.txt
+++ b/a.txt
@@ -1 +1 @@
-a-old
+a-new
--- a/b.txt
+++ b/b.txt
@@ -1 +1 @@
-b-old
+b-new
--- /dev/null
+++ b/c.txt
@@ -0,0 +1 @@
+c-new
";
        // Failure after 2 ops: a.txt and b.txt applied, c.txt commit
        // fails -> everything returns to original bytes.
        let err = apply_patch_inner(&ws, patch, Some(2)).expect_err("injected failure");
        assert!(matches!(err, PatchError::Io(_)), "{err:?}");
        assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "a-old\n");
        assert_eq!(std::fs::read_to_string(ws.join("b.txt")).unwrap(), "b-old\n");
        assert!(!ws.join("c.txt").exists());
        for entry in std::fs::read_dir(&ws).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            assert!(!name.starts_with(".autopatch"), "leaked {name}");
        }
        // Without injected failure the same patch applies cleanly.
        let ok = apply_patch(&ws, patch).expect("clean apply");
        assert_eq!(ok.files_changed.len(), 3);
        assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "a-new\n");
        assert_eq!(std::fs::read_to_string(ws.join("b.txt")).unwrap(), "b-new\n");
        assert_eq!(std::fs::read_to_string(ws.join("c.txt")).unwrap(), "c-new\n");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn apply_patch_refuses_escapes_symlinks_binary_and_secrets() {
        let ws = tmp("patch-safe");
        let outside = tmp("patch-outside");
        std::fs::write(outside.join("secret.txt"), "outside\n").unwrap();
        // Escape path.
        let esc = "\
--- a/../escape.txt
+++ b/../escape.txt
@@ -1 +1 @@
-x
+y
";
        assert!(matches!(apply_patch(&ws, esc), Err(PatchError::UnsafePath(_))));
        // Absolute path.
        let abs = "\
--- /dev/null
+++ /tmp/evil.txt
@@ -0,0 +1 @@
+evil
";
        assert!(matches!(apply_patch(&ws, abs), Err(PatchError::UnsafePath(_))));
        // Symlink target refused.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.join("secret.txt"), ws.join("link.txt")).unwrap();
            let link_patch = "\
--- a/link.txt
+++ b/link.txt
@@ -1 +1 @@
-outside
+pwned
";
            assert!(matches!(
                apply_patch(&ws, link_patch),
                Err(PatchError::UnsafePath(_))
            ));
            assert_eq!(
                std::fs::read_to_string(outside.join("secret.txt")).unwrap(),
                "outside\n"
            );
        }
        // Binary target refused.
        std::fs::write(ws.join("bin.dat"), [0u8, 1, 2, 3]).unwrap();
        let bin_patch = "\
--- a/bin.dat
+++ b/bin.dat
@@ -1 +1 @@
-x
+y
";
        assert!(matches!(apply_patch(&ws, bin_patch), Err(PatchError::Conflict(_))));
        // Secret-looking material refused before writing.
        let secret_patch = "\
--- /dev/null
+++ b/key.txt
@@ -0,0 +1 @@
+AKIAABCDEFGHIJKLMNOP
";
        assert!(matches!(apply_patch(&ws, secret_patch), Err(PatchError::Malformed(_))));
        assert!(!ws.join("key.txt").exists());
        // Malformed patch yields no writes.
        assert!(apply_patch(&ws, "not a patch").is_err());
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn apply_patch_handles_line_offsets_multiple_hunks() {
        let ws = tmp("patch-multi-hunk");
        std::fs::write(ws.join("m.txt"), "1\n2\n3\n4\n5\n6\n7\n").unwrap();
        let patch = "\
--- a/m.txt
+++ b/m.txt
@@ -2,2 +2,2 @@
-2
+TWO
 3
@@ -6,2 +6,2 @@
 6
-7
+SEVEN
";
        let out = apply_patch(&ws, patch).unwrap();
        assert_eq!(out.insertions, 2);
        assert_eq!(out.deletions, 2);
        assert_eq!(
            std::fs::read_to_string(ws.join("m.txt")).unwrap(),
            "1\nTWO\n3\n4\n5\n6\nSEVEN\n"
        );
        let _ = std::fs::remove_dir_all(&ws);
    }
}
