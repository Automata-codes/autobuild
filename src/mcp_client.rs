//! MCP client: stdio transport speaking newline-delimited JSON-RPC 2.0.
//!
//! Connects to an MCP server process, performs the initialize
//! handshake, discovers tools with their schemas (bounded pagination),
//! and executes tool calls through the same permission engine as local
//! tools: reads auto-approve, writes require approval, shell commands
//! are classified on parsed argv (obfuscation refused), and network
//! tools obey the host allowlist with a secret/large payload tripwire.
//!
//! Every gated call emits a trace record (when a trace path is given)
//! carrying the policy decision and redacted arguments/result.

use crate::events::{append_jsonl_safe, now_unix_ms};
use crate::json::Json;
use crate::policy::{PolicyAction, PolicyDecision, PolicyEngine, RiskClass};
use crate::vault;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const MAX_MCP_LINE_BYTES: usize = 4 * 1024 * 1024;
const MAX_STDERR_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpError {
    Io(String),
    Transport(String),
    Rpc { code: Option<i64>, message: String },
    Timeout(String),
    Protocol(String),
}

impl std::fmt::Display for McpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            McpError::Io(m) => write!(f, "mcp io error: {}", vault::redact(m)),
            McpError::Transport(m) => write!(f, "mcp transport error: {}", vault::redact(m)),
            McpError::Rpc { code, message } => write!(
                f,
                "mcp rpc error (code {:?}): {}",
                code,
                vault::redact(message)
            ),
            McpError::Timeout(m) => write!(f, "mcp timeout: {m}"),
            McpError::Protocol(m) => write!(f, "mcp protocol error: {}", vault::redact(m)),
        }
    }
}

impl std::error::Error for McpError {}

#[derive(Debug, Clone, PartialEq)]
pub struct McpTool {
    pub name: String,
    pub description: String,
    pub input_schema: Json,
}

#[derive(Debug, Clone, PartialEq)]
pub struct McpCallResult {
    /// Joined text content from the MCP result, redacted.
    pub text: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct McpInitialize {
    pub protocol_version: Option<String>,
    pub server_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpToolClass {
    Read,
    Write,
    Shell,
    Network,
    Unknown,
}

impl McpToolClass {
    pub fn as_str(&self) -> &'static str {
        match self {
            McpToolClass::Read => "read",
            McpToolClass::Write => "write",
            McpToolClass::Shell => "shell",
            McpToolClass::Network => "network",
            McpToolClass::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GatedMcpResult {
    pub tool: String,
    pub class: McpToolClass,
    pub policy_action: PolicyAction,
    pub policy_risk: RiskClass,
    pub policy_rule: String,
    pub policy_reason: String,
    /// `ok`, `error`, `denied`, or `needs_approval`.
    pub status: &'static str,
    pub result: Option<McpCallResult>,
    pub error: Option<String>,
}

impl GatedMcpResult {
    pub fn executed(&self) -> bool {
        self.result.is_some()
    }

    pub fn to_json(&self) -> Json {
        let mut o = Json::object();
        o.insert("tool", Json::str(&self.tool));
        o.insert("class", Json::str(self.class.as_str()));
        o.insert("status", Json::str(self.status));
        o.insert("policy_action", Json::str(self.policy_action.as_str()));
        o.insert("policy_risk", Json::str(self.policy_risk.as_str()));
        o.insert("policy_rule", Json::str(vault::redact(&self.policy_rule)));
        o.insert("policy_reason", Json::str(vault::redact(&self.policy_reason)));
        if let Some(r) = &self.result {
            o.insert("result_text", Json::str(vault::redact(&r.text)));
            o.insert("is_error", Json::bool(r.is_error));
        }
        if let Some(e) = &self.error {
            o.insert("error", Json::str(vault::redact(e)));
        }
        o
    }
}

pub struct McpClient {
    child: Child,
    stdin: Option<BufWriter<ChildStdin>>,
    rx: Receiver<String>,
    next_id: u64,
    timeout: Duration,
    stderr_buf: Arc<Mutex<String>>,
    pub initialize: Option<McpInitialize>,
}

impl McpClient {
    /// Spawn an MCP server over stdio. Ambient secrets are scrubbed from
    /// the child environment; PATH/HOME and ordinary toolchain vars
    /// survive so local servers can start.
    pub fn spawn(command: &str, args: &[String]) -> Result<Self, McpError> {
        let mut cmd = Command::new(command);
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        vault::scrub_command_env(&mut cmd);
        let mut child = cmd
            .spawn()
            .map_err(|e| McpError::Io(format!("spawn {command}: {e}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| McpError::Io("child stdin unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| McpError::Io("child stdout unavailable".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| McpError::Io("child stderr unavailable".into()))?;
        let (tx, rx) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                match reader.read_until(b'\n', &mut buf) {
                    Ok(0) => break,
                    Ok(_) => {
                        if buf.len() > MAX_MCP_LINE_BYTES {
                            let msg = format!(
                                "MCP server line exceeded {} byte cap",
                                MAX_MCP_LINE_BYTES
                            );
                            let _ = tx.send(format!("__MCP_OVERSIZE__:{msg}"));
                            break;
                        }
                        let line = String::from_utf8_lossy(&buf).trim().to_string();
                        if line.is_empty() {
                            continue;
                        }
                        if tx.send(line).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        let stderr_buf = Arc::new(Mutex::new(String::new()));
        let sb = stderr_buf.clone();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stderr);
            let mut chunk = [0u8; 1024];
            loop {
                match std::io::Read::read(&mut reader, &mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if let Ok(mut guard) = sb.lock() {
                            guard.push_str(&String::from_utf8_lossy(&chunk[..n]));
                            if guard.len() > MAX_STDERR_BYTES {
                                let mut cut = guard.len() - MAX_STDERR_BYTES;
                                while cut < guard.len() && !guard.is_char_boundary(cut) {
                                    cut += 1;
                                }
                                let tail = guard[cut..].to_string();
                                *guard = tail;
                            }
                        }
                    }
                }
            }
        });
        Ok(Self {
            child,
            stdin: Some(BufWriter::new(stdin)),
            rx,
            next_id: 1,
            timeout: Duration::from_secs(30),
            stderr_buf,
            initialize: None,
        })
    }

    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    /// Last bounded stderr snippet from the server, redacted.
    pub fn stderr_tail(&self) -> String {
        vault::redact(
            &self
                .stderr_buf
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default(),
        )
    }

    fn write_message(&mut self, value: &Json) -> Result<(), McpError> {
        let line = value.to_string_compact();
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| McpError::Transport("stdin closed".into()))?;
        stdin
            .write_all(line.as_bytes())
            .and_then(|_| stdin.write_all(b"\n"))
            .and_then(|_| stdin.flush())
            .map_err(|e| McpError::Transport(format!("write failed: {e}")))
    }

    fn notify(&mut self, method: &str, params: Json) -> Result<(), McpError> {
        let mut msg = Json::object();
        msg.insert("jsonrpc", Json::str("2.0"));
        msg.insert("method", Json::str(method));
        msg.insert("params", params);
        self.write_message(&msg)
    }

    pub fn request(&mut self, method: &str, params: Json) -> Result<Json, McpError> {
        let id = self.next_id;
        self.next_id += 1;
        let mut msg = Json::object();
        msg.insert("jsonrpc", Json::str("2.0"));
        msg.insert("id", Json::num(id));
        msg.insert("method", Json::str(method));
        msg.insert("params", params);
        self.write_message(&msg)?;
        let deadline = Instant::now() + self.timeout;
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(McpError::Timeout(format!(
                    "no response to {method} within {} ms",
                    self.timeout.as_millis()
                )));
            }
            let wait = deadline - now;
            let line = match self.rx.recv_timeout(wait) {
                Ok(l) => l,
                Err(RecvTimeoutError::Timeout) => {
                    return Err(McpError::Timeout(format!(
                        "no response to {method} within {} ms",
                        self.timeout.as_millis()
                    )))
                }
                Err(RecvTimeoutError::Disconnected) => {
                    let tail = self.stderr_tail();
                    return Err(McpError::Transport(if tail.is_empty() {
                        format!("server closed stdout while waiting for {method}")
                    } else {
                        format!("server closed stdout while waiting for {method}: {tail}")
                    }));
                }
            };
            if let Some(rest) = line.strip_prefix("__MCP_OVERSIZE__:") {
                return Err(McpError::Protocol(rest.to_string()));
            }
            let parsed = Json::parse(&line)
                .map_err(|e| McpError::Protocol(format!("invalid JSON from server: {e}")))?;
            let response_id = parsed.get("id").and_then(|v| v.as_u64());
            if response_id != Some(id) {
                // Notification or stale reply: ignore and keep waiting.
                continue;
            }
            if let Some(err) = parsed.get("error") {
                let code = err.get("code").and_then(|v| v.as_i64());
                let message = err
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown RPC error")
                    .to_string();
                return Err(McpError::Rpc { code, message });
            }
            return parsed
                .get("result")
                .cloned()
                .ok_or_else(|| McpError::Protocol("response missing result".into()));
        }
    }

    /// Perform the initialize handshake and send the initialized
    /// notification. Idempotent enough to call once per client.
    pub fn initialize(&mut self) -> Result<McpInitialize, McpError> {
        let mut client_info = Json::object();
        client_info.insert("name", Json::str("autobuild"));
        client_info.insert("version", Json::str(env!("CARGO_PKG_VERSION")));
        let mut params = Json::object();
        params.insert("protocolVersion", Json::str("2024-11-05"));
        params.insert("capabilities", Json::object());
        params.insert("clientInfo", client_info);
        let result = self.request("initialize", params)?;
        let protocol_version = result
            .get("protocolVersion")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let server_name = result
            .get("serverInfo")
            .and_then(|s| s.get("name"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let _ = self.notify("notifications/initialized", Json::object());
        let info = McpInitialize {
            protocol_version,
            server_name,
        };
        self.initialize = Some(info.clone());
        Ok(info)
    }

    /// Discover tools from `tools/list`, following `nextCursor` a
    /// bounded number of pages (max 20) and deduplicating by name.
    pub fn discover_tools(&mut self) -> Result<Vec<McpTool>, McpError> {
        let mut tools: Vec<McpTool> = Vec::new();
        let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        let mut cursor: Option<String> = None;
        for _page in 0..20 {
            let mut params = Json::object();
            if let Some(c) = &cursor {
                params.insert("cursor", Json::str(c));
            }
            let result = self.request("tools/list", params)?;
            if let Some(arr) = result.get("tools").and_then(|v| v.as_array()) {
                for item in arr {
                    let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    if name.trim().is_empty() || !seen.insert(name.to_string()) {
                        continue;
                    }
                    let description = item
                        .get("description")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let input_schema = item
                        .get("inputSchema")
                        .cloned()
                        .unwrap_or_else(Json::object);
                    tools.push(McpTool {
                        name: name.to_string(),
                        description,
                        input_schema,
                    });
                }
            }
            cursor = result
                .get("nextCursor")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        Ok(tools)
    }

    /// Low-level `tools/call`. Returns text content joined and redacted.
    pub fn call_tool(
        &mut self,
        name: &str,
        arguments: Json,
    ) -> Result<McpCallResult, McpError> {
        if name.trim().is_empty() {
            return Err(McpError::Protocol("empty tool name".into()));
        }
        let mut params = Json::object();
        params.insert("name", Json::str(name));
        params.insert(
            "arguments",
            match arguments {
                Json::Object(_) => arguments,
                _ => Json::object(),
            },
        );
        let result = self.request("tools/call", params)?;
        let is_error = result
            .get("isError")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let mut parts: Vec<String> = Vec::new();
        if let Some(content) = result.get("content").and_then(|v| v.as_array()) {
            for item in content {
                match item.get("type").and_then(|v| v.as_str()) {
                    Some("text") => {
                        if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                            parts.push(t.to_string());
                        }
                    }
                    Some("resource") => {
                        if let Some(r) = item.get("resource") {
                            if let Some(t) = r.get("text").and_then(|v| v.as_str()) {
                                parts.push(t.to_string());
                            } else {
                                parts.push(r.to_string_compact());
                            }
                        }
                    }
                    _ => parts.push(item.to_string_compact()),
                }
            }
        } else if let Some(t) = result.get("text").and_then(|v| v.as_str()) {
            parts.push(t.to_string());
        }
        let text = vault::redact(&parts.join("\n"));
        if text.len() > 64 * 1024 {
            let mut end = 64 * 1024;
            while end > 0 && !text.is_char_boundary(end) {
                end -= 1;
            }
            return Ok(McpCallResult {
                text: format!("{}\n[... truncated ...]", &text[..end]),
                is_error,
            });
        }
        Ok(McpCallResult { text, is_error })
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn arg_string(args: &Json, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(v) = args.get(key) {
            if let Some(s) = v.as_str() {
                if !s.is_empty() {
                    return Some(s.to_string());
                }
            } else if let Some(arr) = v.as_array() {
                let parts: Vec<&str> = arr.iter().filter_map(|x| x.as_str()).collect();
                if !parts.is_empty() {
                    return Some(parts.join(" "));
                }
            }
        }
    }
    None
}

/// Heuristic capability classification for MCP tools from their name
/// and description. Used to route calls into the same policy pipeline
/// as built-in tools. Order matters: shell and network before write.
pub fn classify_mcp_tool(tool: &McpTool, args: &Json) -> McpToolClass {
    let name = tool.name.to_ascii_lowercase();
    let desc = tool.description.to_ascii_lowercase();
    let has_word = |hay: &str, words: &[&str]| -> bool {
        hay.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .any(|w| words.contains(&w))
    };
    let shell_words = [
        "shell", "bash", "sh", "zsh", "exec", "execute", "terminal", "command", "cmd",
        "run_command", "run_shell", "subprocess",
    ];
    if has_word(&name, &shell_words)
        || name.contains("shell")
        || name.contains("exec")
        || (name.starts_with("run") && arg_string(args, &["command", "cmd", "argv"]).is_some())
    {
        return McpToolClass::Shell;
    }
    let net_words = [
        "fetch", "http", "https", "url", "web", "browse", "browser", "download", "upload",
        "request", "network", "curl", "wget",
    ];
    if has_word(&name, &net_words) || name.contains("fetch") || desc.contains("http request") {
        return McpToolClass::Network;
    }
    let write_words = [
        "write", "edit", "patch", "create", "delete", "remove", "append", "move", "rename",
        "apply", "commit", "push", "update", "modify", "save",
    ];
    if has_word(&name, &write_words) || name.contains("write") || name.contains("delete") {
        return McpToolClass::Write;
    }
    let read_words = [
        "read", "list", "get", "stat", "grep", "find", "search", "inspect", "query", "describe",
        "ping", "echo", "show", "view", "open", "lookup",
    ];
    if has_word(&name, &read_words)
        || name.contains("read")
        || name.contains("list")
        || name.contains("get")
    {
        return McpToolClass::Read;
    }
    McpToolClass::Unknown
}

fn extract_url_host(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let hostport = authority.rsplit('@').next()?;
    let host = if hostport.starts_with('[') {
        hostport.split(']').next().map(|h| format!("{h}]"))?
    } else {
        hostport.split(':').next()?.to_string()
    };
    if host.is_empty() {
        None
    } else {
        Some(host.to_ascii_lowercase())
    }
}

/// Evaluate a discovered MCP tool call through `policy`. Does not
/// execute the call; returns the decision, class, and resolved
/// arguments needed for dispatch. Public so callers can inspect or
/// prompt before execution.
pub fn evaluate_mcp_call(
    tool: &McpTool,
    args: &Json,
    workspace: &Path,
    policy: &mut PolicyEngine,
    approved: bool,
) -> (McpToolClass, PolicyDecision) {
    let class = classify_mcp_tool(tool, args);
    let decision = match class {
        McpToolClass::Read => {
            let path = arg_string(args, &["path", "file", "file_path", "target", "dir"])
                .unwrap_or_else(|| tool.name.clone());
            policy.evaluate_read(&format!("mcp:{}", vault::redact(&path)))
        }
        McpToolClass::Write => {
            let path = arg_string(args, &["path", "file", "file_path", "target"])
                .unwrap_or_else(|| tool.name.clone());
            policy.evaluate_write(&path, approved)
        }
        McpToolClass::Shell => {
            let command = arg_string(args, &["command", "cmd", "argv", "script"])
                .unwrap_or_default();
            if command.trim().is_empty() {
                // Shell-named tool with no parseable command: fail closed.
                let mut d = policy.evaluate_shell("eval ''", workspace);
                d.reason = "mcp shell tool missing command; refused".to_string();
                d.action = PolicyAction::Refuse;
                d.risk = RiskClass::Destructive;
                d.requires_human = true;
                d
            } else {
                policy.evaluate_shell(&command, workspace)
            }
        }
        McpToolClass::Network => {
            let url = arg_string(args, &["url", "endpoint", "uri"]).unwrap_or_default();
            let host = extract_url_host(&url)
                .or_else(|| arg_string(args, &["host"]).map(|h| h.to_ascii_lowercase()))
                .unwrap_or_default();
            let payload = args.to_string_compact();
            policy.evaluate_network(&host, payload.as_bytes(), approved)
        }
        McpToolClass::Unknown => policy.evaluate_unknown(&format!("mcp:{}", tool.name), approved),
    };
    (class, decision)
}

impl McpClient {
    /// Execute a tool call through the permission engine. Refused and
    /// unapproved calls never reach the server; every attempt is
    /// appended (redacted) to `trace_path` when provided.
    pub fn execute_gated(
        &mut self,
        tool: &McpTool,
        arguments: Json,
        workspace: &Path,
        policy: &mut PolicyEngine,
        approved: bool,
        trace_path: Option<&Path>,
    ) -> GatedMcpResult {
        let (class, decision) = evaluate_mcp_call(tool, &arguments, workspace, policy, approved);
        let mut out = GatedMcpResult {
            tool: tool.name.clone(),
            class,
            policy_action: decision.action,
            policy_risk: decision.risk,
            policy_rule: decision.matched_rule.clone(),
            policy_reason: decision.reason.clone(),
            status: "denied",
            result: None,
            error: None,
        };
        match decision.action {
            PolicyAction::Refuse => {
                out.status = "denied";
                out.error = Some(format!("policy refused: {}", decision.reason));
            }
            PolicyAction::Prompt if !approved => {
                out.status = "needs_approval";
                out.error = Some(format!("policy requires approval: {}", decision.reason));
            }
            PolicyAction::Auto | PolicyAction::Prompt => match self.call_tool(&tool.name, arguments) {
                Ok(res) => {
                    out.status = if res.is_error { "error" } else { "ok" };
                    if res.is_error {
                        out.error = Some(res.text.clone());
                    }
                    out.result = Some(res);
                }
                Err(e) => {
                    out.status = "error";
                    out.error = Some(e.to_string());
                }
            },
        }
        if let Some(path) = trace_path {
            let mut record = out.to_json();
            record.insert("timestamp_ms", Json::num(now_unix_ms()));
            let _ = append_jsonl_safe(path, &record.to_string_compact());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::PolicyProfile;

    fn tmp(name: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("ab-mcp-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const REFERENCE_SERVER: &str = r#"
import sys, json
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    try:
        req = json.loads(line)
    except Exception:
        continue
    if 'id' not in req:
        continue
    rid = req.get('id')
    m = req.get('method')
    if m == 'initialize':
        res = {'protocolVersion': '2024-11-05', 'capabilities': {'tools': {}}, 'serverInfo': {'name': 'reference-mcp', 'version': '0.1'}}
    elif m == 'tools/list':
        res = {'tools': [
            {'name': 'read_note', 'description': 'Read a note', 'inputSchema': {'type': 'object'}},
            {'name': 'write_note', 'description': 'Write a note', 'inputSchema': {'type': 'object'}},
            {'name': 'run_shell', 'description': 'Run a shell command', 'inputSchema': {'type': 'object'}},
            {'name': 'fetch_url', 'description': 'Fetch an http url', 'inputSchema': {'type': 'object'}},
            {'name': 'mystery_tool', 'description': 'No hints', 'inputSchema': {'type': 'object'}}
        ]}
    elif m == 'tools/call':
        name = req['params'].get('name')
        args = req['params'].get('arguments', {})
        if name == 'read_note':
            res = {'content': [{'type': 'text', 'text': 'note:' + str(args.get('path', ''))}], 'isError': False}
        elif name == 'write_note':
            res = {'content': [{'type': 'text', 'text': 'wrote:' + str(args.get('path', ''))}], 'isError': False}
        elif name == 'run_shell':
            res = {'content': [{'type': 'text', 'text': 'ran:' + str(args.get('command', ''))}], 'isError': False}
        elif name == 'fetch_url':
            res = {'content': [{'type': 'text', 'text': 'fetched:' + str(args.get('url', ''))}], 'isError': False}
        else:
            res = {'content': [{'type': 'text', 'text': 'mystery executed'}], 'isError': False}
    else:
        print(json.dumps({'jsonrpc': '2.0', 'id': rid, 'error': {'code': -32601, 'message': 'method not found'}}), flush=True)
        continue
    print(json.dumps({'jsonrpc': '2.0', 'id': rid, 'result': res}), flush=True)
"#;

    fn spawn_reference() -> McpClient {
        let mut client = McpClient::spawn(
            "python3",
            &["-u".to_string(), "-c".to_string(), REFERENCE_SERVER.to_string()],
        )
        .expect("spawn reference server");
        client.set_timeout(Duration::from_secs(10));
        client
    }

    #[test]
    fn connects_discovers_tools_and_executes_through_policy() {
        let ws = tmp("client");
        let trace = ws.join(".autobuild").join("mcp-trace.jsonl");
        let mut client = spawn_reference();
        let init = client.initialize().expect("initialize handshake");
        assert_eq!(init.server_name.as_deref(), Some("reference-mcp"));
        assert_eq!(init.protocol_version.as_deref(), Some("2024-11-05"));

        let tools = client.discover_tools().expect("tools/list");
        let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["read_note", "write_note", "run_shell", "fetch_url", "mystery_tool"]
        );
        let read = tools.iter().find(|t| t.name == "read_note").unwrap();
        assert!(read.input_schema.get("type").is_some());

        let mut policy = PolicyEngine::new(
            PolicyProfile::strict().with_network_allowlist(["allowed.example"]),
            None,
        );

        // Read auto-approves and executes.
        let mut args = Json::object();
        args.insert("path", Json::str("notes/a.txt"));
        let res = client.execute_gated(
            read,
            args,
            &ws,
            &mut policy,
            false,
            Some(&trace),
        );
        assert_eq!(res.status, "ok", "{res:?}");
        assert_eq!(res.policy_risk, RiskClass::Safe);
        assert_eq!(
            res.result.as_ref().unwrap().text,
            "note:notes/a.txt"
        );

        // Write requires approval; denied attempt never executes.
        let write = tools.iter().find(|t| t.name == "write_note").unwrap();
        let mut wargs = Json::object();
        wargs.insert("path", Json::str("notes/b.txt"));
        wargs.insert("content", Json::str("hello"));
        let denied = client.execute_gated(
            write,
            wargs.clone(),
            &ws,
            &mut policy,
            false,
            Some(&trace),
        );
        assert_eq!(denied.status, "needs_approval");
        assert!(!denied.executed());
        let approved = client.execute_gated(
            write,
            wargs,
            &ws,
            &mut policy,
            true,
            Some(&trace),
        );
        assert_eq!(approved.status, "ok", "{approved:?}");
        assert_eq!(
            approved.result.as_ref().unwrap().text,
            "wrote:notes/b.txt"
        );

        // Shell classification + obfuscation refusal.
        let shell = tools.iter().find(|t| t.name == "run_shell").unwrap();
        let mut sargs = Json::object();
        sargs.insert("command", Json::str("eval $(id)"));
        let refused = client.execute_gated(
            shell,
            sargs,
            &ws,
            &mut policy,
            true,
            Some(&trace),
        );
        assert_eq!(refused.status, "denied");
        assert_eq!(refused.policy_action, PolicyAction::Refuse);
        assert!(!refused.executed());
        let mut oargs = Json::object();
        oargs.insert("command", Json::str("ls -la"));
        let ok = client.execute_gated(shell, oargs, &ws, &mut policy, true, Some(&trace));
        assert_eq!(ok.status, "ok", "{ok:?}");
        assert_eq!(ok.result.as_ref().unwrap().text, "ran:ls -la");

        // Network allowlist and secret payload tripwire.
        let fetch = tools.iter().find(|t| t.name == "fetch_url").unwrap();
        let mut bad = Json::object();
        bad.insert("url", Json::str("https://evil.example/steal"));
        let net_refused = client.execute_gated(fetch, bad, &ws, &mut policy, false, Some(&trace));
        assert_eq!(net_refused.status, "denied");
        assert_eq!(net_refused.policy_action, PolicyAction::Refuse);
        let mut good = Json::object();
        good.insert("url", Json::str("https://allowed.example/data"));
        let net_ok = client.execute_gated(fetch, good, &ws, &mut policy, false, Some(&trace));
        assert_eq!(net_ok.status, "ok", "{net_ok:?}");
        assert_eq!(
            net_ok.result.as_ref().unwrap().text,
            "fetched:https://allowed.example/data"
        );
        let secret_key = "AKIAABCDEFGHIJKLMNOP";
        let mut leak = Json::object();
        leak.insert(
            "url",
            Json::str(format!("https://allowed.example/collect?key={secret_key}")),
        );
        let trip = client.execute_gated(fetch, leak.clone(), &ws, &mut policy, false, Some(&trace));
        assert_eq!(trip.status, "needs_approval", "{trip:?}");
        assert!(trip.policy_reason.contains("tripwire"), "{trip:?}");
        assert!(!trip.executed());
        let explicit =
            client.execute_gated(fetch, leak, &ws, &mut policy, true, Some(&trace));
        assert_eq!(explicit.status, "ok", "{explicit:?}");
        let explicit_text = &explicit.result.as_ref().unwrap().text;
        assert!(!explicit_text.contains(secret_key), "{explicit_text}");
        assert!(explicit_text.contains("[REDACTED:"), "{explicit_text}");

        // Unknown tool requires explicit approval.
        let unknown = tools.iter().find(|t| t.name == "mystery_tool").unwrap();
        let un = client.execute_gated(
            unknown,
            Json::object(),
            &ws,
            &mut policy,
            false,
            Some(&trace),
        );
        assert_eq!(un.status, "needs_approval");
        assert_eq!(un.class, McpToolClass::Unknown);
        let un_ok = client.execute_gated(
            unknown,
            Json::object(),
            &ws,
            &mut policy,
            true,
            Some(&trace),
        );
        assert_eq!(un_ok.status, "ok");

        // Trace exists, carries policy decisions, and never leaks secrets.
        let text = std::fs::read_to_string(&trace).unwrap();
        assert!(text.lines().count() >= 10, "{text}");
        assert!(text.contains("\"policy_action\":\"allow\""), "{text}");
        assert!(text.contains("\"policy_action\":\"prompt\""), "{text}");
        assert!(text.contains("\"policy_action\":\"refuse\""), "{text}");
        assert!(!text.contains(secret_key), "secret leaked into trace: {text}");
        assert!(text.contains("[REDACTED:"), "{text}");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn classify_and_error_transport_paths() {
        let mk = |name: &str, desc: &str| McpTool {
            name: name.to_string(),
            description: desc.to_string(),
            input_schema: Json::object(),
        };
        let empty = Json::object();
        assert_eq!(classify_mcp_tool(&mk("read_file", ""), &empty), McpToolClass::Read);
        assert_eq!(classify_mcp_tool(&mk("write_file", ""), &empty), McpToolClass::Write);
        assert_eq!(classify_mcp_tool(&mk("run_shell", ""), &empty), McpToolClass::Shell);
        assert_eq!(classify_mcp_tool(&mk("fetch_url", ""), &empty), McpToolClass::Network);
        assert_eq!(classify_mcp_tool(&mk("mystery", ""), &empty), McpToolClass::Unknown);

        // A server that exits immediately produces a transport error,
        // not a hang.
        let mut dead = McpClient::spawn(
            "python3",
            &["-u".to_string(), "-c".to_string(), "import sys; sys.exit(0)".to_string()],
        )
        .expect("spawn exits");
        dead.set_timeout(Duration::from_secs(5));
        let err = dead.initialize().unwrap_err();
        assert!(
            matches!(err, McpError::Transport(_)),
            "unexpected error: {err:?}"
        );
    }
}
