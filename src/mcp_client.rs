//! MCP client: connect to operator-configured external MCP
//! servers over stdio (newline-delimited JSON-RPC), discover
//! their tools, and call them on behalf of the agent loop.
//!
//! Trust model: server specs come only from operator config
//! (`mcp_server`/`mcp_servers` keys or `AUTOBUILD_MCP_SERVERS`);
//! repo config can never spawn a process here. Spawn is direct
//! argv execution (never a shell). The child gets a minimal env
//! allowlist (no provider keys) and its stderr is discarded so
//! a chatty server cannot scribble on the agent's terminal.
//! Exposed tool names are `mcp__<server>__<tool>` (sanitized,
//! capped at 64 chars, de-duplicated); results are capped.

use std::collections::HashSet;
use std::io::{BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

use crate::config::McpServerSpec;
use crate::json::Value;
use crate::provider::ToolDef;

pub const MCP_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
pub const MCP_CALL_TIMEOUT: Duration = Duration::from_secs(60);
/// Bounded request/response lines (the server side allows 16MiB;
/// the client keeps its worst case tighter).
pub const MCP_MAX_LINE_BYTES: usize = 4 * 1024 * 1024;
pub const MCP_MAX_OUTPUT_CHARS: usize = 32_000;
pub const MCP_MAX_SCHEMA_CHARS: usize = 16_000;
const MAX_LIST_PAGES: usize = 20;

enum ReaderMsg {
    Line(String),
    TooLong,
    InvalidUtf8,
    /// IO error / EOF text for diagnostics.
    Closed(String),
}

#[derive(Debug, Clone)]
pub struct RemoteTool {
    /// Original tool name on the remote server.
    pub name: String,
    /// Name exposed to the model (`mcp__<server>__<tool>`).
    pub exposed: String,
    pub description: String,
    pub schema: Value,
}

pub struct McpClient {
    server_name: String,
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<ReaderMsg>,
    next_id: u64,
    connect_timeout: Duration,
    call_timeout: Duration,
    pub tools: Vec<RemoteTool>,
    /// Tools skipped during discovery (invalid name/schema or
    /// a schema over the size cap), with reasons.
    pub skipped: Vec<String>,
}

/// Bound a server-supplied diagnostic string before it can
/// reach plan/transcript surfaces: strip terminal controls and
/// cap length (server text is untrusted input).
fn sanitize_diag(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .filter(|c| !c.is_control() || *c == '\t')
        .collect();
    cap_chars(&cleaned, 500)
}

fn cap_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push_str(&format!("\n[... output truncated at {max} chars by MCP client]"));
    out
}

/// Sanitize a remote tool name segment for the exposed tool name:
/// keep `[A-Za-z0-9_-]`, map everything else to `_`.
fn sanitize_segment(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            out.push(c);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        out.push('_');
    }
    out
}

fn hash_suffix(s: &str) -> String {
    // FNV-1a 32-bit, short hex — collision disambiguation only.
    let mut h: u32 = 0x811c_9dc5;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{:06x}", h & 0xffffff)
}

/// Build the exposed name for a remote tool, capped at 64 chars
/// (OpenAI function-name limit) with a hash suffix when capped.
pub fn exposed_tool_name(server: &str, tool: &str) -> String {
    let candidate = format!(
        "mcp__{}__{}",
        sanitize_segment(server),
        sanitize_segment(tool)
    );
    if candidate.chars().count() <= 64 {
        return candidate;
    }
    let suffix = hash_suffix(&candidate);
    let budget = 64 - suffix.len() - 1; // '_' + hash
    let mut base: String = candidate.chars().take(budget).collect();
    while base.ends_with('_') && base.len() > 5 {
        base.pop();
    }
    format!("{base}_{suffix}")
}

/// Minimal env for MCP children: enough for the process to find
/// helpers and locate itself, but no secrets (in particular no
/// `AUTOBUILD_API_KEY`). Mirrors the shell tool's allowlist.
fn mcp_child_env() -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    const KEYS: [&str; 13] = [
        "PATH", "HOME", "USER", "LOGNAME", "LANG", "LC_ALL", "TMPDIR", "TEMP", "TMP",
        "TERM", "SYSTEMROOT", "SystemRoot", "PATHEXT",
    ];
    KEYS.iter()
        .filter_map(|k| std::env::var_os(k).map(|v| (std::ffi::OsString::from(k), v)))
        .collect()
}

fn default_schema() -> Value {
    crate::json::parse(r#"{"type":"object","properties":{}}"#)
        .expect("static default schema parses")
}

impl McpClient {
    pub fn connect(spec: &McpServerSpec, cwd: &Path) -> Result<Self, String> {
        Self::connect_with_timeouts(spec, cwd, MCP_CONNECT_TIMEOUT, MCP_CALL_TIMEOUT)
    }

    pub fn connect_with_timeouts(
        spec: &McpServerSpec,
        cwd: &Path,
        connect_timeout: Duration,
        call_timeout: Duration,
    ) -> Result<Self, String> {
        let Some(program) = spec.argv.first() else {
            return Err(format!("MCP server '{}' has an empty command", spec.name));
        };
        let mut cmd = Command::new(program);
        cmd.args(&spec.argv[1..])
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env_clear()
            .envs(mcp_child_env());
        let mut child = cmd.spawn().map_err(|e| {
            format!(
                "MCP server '{}' failed to start ({program:?}): {e}",
                spec.name
            )
        })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| format!("MCP server '{}' has no stdin pipe", spec.name))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| format!("MCP server '{}' has no stdout pipe", spec.name))?;
        let (tx, rx) = std::sync::mpsc::sync_channel::<ReaderMsg>(64);
        std::thread::spawn(move || reader_thread(stdout, tx));
        let mut client = Self {
            server_name: spec.name.clone(),
            child,
            stdin,
            rx,
            next_id: 1,
            connect_timeout,
            call_timeout,
            tools: Vec::new(),
            skipped: Vec::new(),
        };
        client.initialize()?;
        client.list_tools()?;
        Ok(client)
    }

    fn send_line(&mut self, line: &str) -> Result<(), String> {
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|_| self.stdin.write_all(b"\n"))
            .and_then(|_| self.stdin.flush())
            .map_err(|e| format!("MCP server '{}' write failed: {e}", self.server_name))
    }

    fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let req = Value::Object(vec![
            ("jsonrpc".to_string(), Value::String("2.0".to_string())),
            ("id".to_string(), Value::Number(id as f64)),
            ("method".to_string(), Value::String(method.to_string())),
            ("params".to_string(), params),
        ]);
        self.send_line(&req.to_compact_string())?;
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| {
                    format!(
                        "MCP server '{}' timed out after {}s waiting for {method}",
                        self.server_name,
                        timeout.as_secs()
                    )
                })?;
            match self.rx.recv_timeout(remaining) {
                Ok(ReaderMsg::Line(line)) => {
                    let msg = crate::json::parse(&line).map_err(|e| {
                        format!(
                            "MCP server '{}' sent invalid JSON for {method}: {e}",
                            self.server_name
                        )
                    })?;
                    // Server-initiated request: we implement none
                    // of the reverse-direction features; answer
                    // with a proper JSON-RPC error.
                    if let Some(sid) = msg.get("id").cloned() {
                        if msg.get("method").is_some() {
                            let err = Value::Object(vec![
                                ("jsonrpc".to_string(), Value::String("2.0".to_string())),
                                ("id".to_string(), sid),
                                (
                                    "error".to_string(),
                                    Value::Object(vec![
                                        ("code".to_string(), Value::Number(-32601.0)),
                                        (
                                            "message".to_string(),
                                            Value::String(
                                                "autobuild MCP client does not support server-initiated requests"
                                                    .to_string(),
                                            ),
                                        ),
                                    ]),
                                ),
                            ]);
                            let _ = self.send_line(&err.to_compact_string());
                            continue;
                        }
                        if sid == Value::Number(id as f64) {
                            if let Some(err) = msg.get("error") {
                                let message = sanitize_diag(
                                    err.get("message")
                                        .and_then(Value::as_str)
                                        .unwrap_or(""),
                                );
                                let message = if message.is_empty() {
                                    sanitize_diag(&err.to_compact_string())
                                } else {
                                    message
                                };
                                return Err(format!(
                                    "MCP server '{}' {method} failed: {}",
                                    self.server_name, message
                                ));
                            }
                            return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
                        }
                        // A response for another id: stale or
                        // raced; keep waiting for ours.
                        continue;
                    }
                    // Notification (no id): ignore.
                }
                Ok(ReaderMsg::TooLong) => {
                    return Err(format!(
                        "MCP server '{}' sent a line over the {MCP_MAX_LINE_BYTES}-byte cap for {method}",
                        self.server_name
                    ));
                }
                Ok(ReaderMsg::InvalidUtf8) => {
                    return Err(format!(
                        "MCP server '{}' sent non-UTF-8 output for {method}",
                        self.server_name
                    ));
                }
                Ok(ReaderMsg::Closed(why)) => {
                    return Err(format!(
                        "MCP server '{}' closed the connection during {method}: {why}",
                        self.server_name
                    ));
                }
                Err(RecvTimeoutError::Timeout) => {
                    return Err(format!(
                        "MCP server '{}' timed out after {}s waiting for {method}",
                        self.server_name,
                        timeout.as_secs()
                    ));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(format!(
                        "MCP server '{}' closed the connection during {method}",
                        self.server_name
                    ));
                }
            }
        }
    }

    fn initialize(&mut self) -> Result<(), String> {
        let params = Value::Object(vec![
            (
                "protocolVersion".to_string(),
                Value::String("2024-11-05".to_string()),
            ),
            ("capabilities".to_string(), Value::Object(vec![])),
            (
                "clientInfo".to_string(),
                Value::Object(vec![
                    ("name".to_string(), Value::String("autobuild".to_string())),
                    (
                        "version".to_string(),
                        Value::String(env!("CARGO_PKG_VERSION").to_string()),
                    ),
                ]),
            ),
        ]);
        self.request("initialize", params, self.connect_timeout)?;
        let notice = Value::Object(vec![
            ("jsonrpc".to_string(), Value::String("2.0".to_string())),
            (
                "method".to_string(),
                Value::String("notifications/initialized".to_string()),
            ),
        ]);
        self.send_line(&notice.to_compact_string())
    }

    fn list_tools(&mut self) -> Result<(), String> {
        let mut cursor: Option<String> = None;
        for _page in 0..MAX_LIST_PAGES {
            let params = match &cursor {
                Some(c) => {
                    Value::Object(vec![("cursor".to_string(), Value::String(c.clone()))])
                }
                None => Value::Object(vec![]),
            };
            let result = self.request("tools/list", params, self.connect_timeout)?;
            let Some(items) = result.get("tools").and_then(Value::as_array) else {
                return Err(format!(
                    "MCP server '{}' tools/list result has no tools array",
                    self.server_name
                ));
            };
            for item in items {
                self.ingest_tool(item);
            }
            match result.get("nextCursor").and_then(Value::as_str) {
                Some(next) if !next.is_empty() => cursor = Some(next.to_string()),
                _ => return Ok(()),
            }
        }
        Err(format!(
            "MCP server '{}' tools/list pagination exceeded {MAX_LIST_PAGES} pages",
            self.server_name
        ))
    }

    fn ingest_tool(&mut self, item: &Value) {
        let Some(name_value) = item.get("name") else {
            self.skipped.push("tool without a name".to_string());
            return;
        };
        let Some(name) = name_value.as_str().filter(|n| !n.is_empty() && n.len() <= 128) else {
            self.skipped
                .push(format!("tool with an invalid name: {}", name_value.to_compact_string()));
            return;
        };
        let description = cap_chars(
            item.get("description").and_then(Value::as_str).unwrap_or(""),
            4_000,
        );
        let schema = match item.get("inputSchema") {
            Some(s) if s.is_object() => s.clone(),
            _ => default_schema(),
        };
        if schema.to_compact_string().chars().count() > MCP_MAX_SCHEMA_CHARS {
            self.skipped
                .push(format!("tool '{name}': inputSchema exceeds {MCP_MAX_SCHEMA_CHARS} chars"));
            return;
        }
        self.tools.push(RemoteTool {
            exposed: exposed_tool_name(&self.server_name, name),
            name: name.to_string(),
            description,
            schema,
        });
    }

    /// Tool definitions for the provider, in discovery order.
    pub fn tool_definitions(&self) -> Vec<ToolDef> {
        self.tools
            .iter()
            .map(|t| ToolDef {
                name: t.exposed.clone(),
                description: format!(
                    "[MCP server '{}' tool '{}'] {} Requires approval like other external tools; list it in allow_tools or approve live to run without prompting.",
                    self.server_name,
                    t.name,
                    if t.description.is_empty() { "(no description)" } else { &t.description }
                ),
                parameters: t.schema.to_compact_string(),
            })
            .collect()
    }

    /// Call a remote tool by its ORIGINAL name with JSON arguments.
    pub fn call_tool(&mut self, original_name: &str, arguments_json: &str) -> Result<String, String> {
        let arguments = crate::json::parse(arguments_json).map_err(|e| {
            format!("arguments for MCP tool '{original_name}' are not valid JSON: {e}")
        })?;
        if !arguments.is_object() {
            return Err(format!(
                "arguments for MCP tool '{original_name}' must be a JSON object"
            ));
        }
        let params = Value::Object(vec![
            (
                "name".to_string(),
                Value::String(original_name.to_string()),
            ),
            ("arguments".to_string(), arguments),
        ]);
        let result = self.request("tools/call", params, self.call_timeout)?;
        let is_error = result.get("isError").and_then(Value::as_bool).unwrap_or(false);
        let mut text = String::new();
        if let Some(content) = result.get("content").and_then(Value::as_array) {
            for item in content {
                if !text.is_empty() {
                    text.push('\n');
                }
                match item.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        text.push_str(item.get("text").and_then(Value::as_str).unwrap_or(""))
                    }
                    Some(other) => {
                        text.push_str(&format!("[{other} content omitted]"));
                    }
                    None => text.push_str(&item.to_compact_string()),
                }
            }
        }
        if text.is_empty() {
            if let Some(structured) = result.get("structuredContent") {
                text = structured.to_compact_string();
            }
        }
        let text = cap_chars(&text, MCP_MAX_OUTPUT_CHARS);
        if is_error {
            return Err(format!(
                "MCP tool '{original_name}' on server '{}' reported an error: {text}",
                self.server_name
            ));
        }
        Ok(text)
    }

    pub fn server_name(&self) -> &str {
        &self.server_name
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        // Closing stdin then killing: a well-behaved server exits
        // on EOF; kill guarantees no lingering child either way
        // (short-lived CLI runs must not orphan server processes).
        let _ = self.stdin.flush();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn reader_thread(stdout: std::process::ChildStdout, tx: SyncSender<ReaderMsg>) {
    let mut reader = BufReader::new(stdout);
    loop {
        match crate::mcp::read_bounded_line(&mut reader, MCP_MAX_LINE_BYTES) {
            Ok(crate::mcp::LineRead::Line(line)) => {
                if tx.send(ReaderMsg::Line(line)).is_err() {
                    return;
                }
            }
            Ok(crate::mcp::LineRead::TooLong) => {
                if tx.send(ReaderMsg::TooLong).is_err() {
                    return;
                }
            }
            Ok(crate::mcp::LineRead::InvalidUtf8) => {
                if tx.send(ReaderMsg::InvalidUtf8).is_err() {
                    return;
                }
            }
            Ok(crate::mcp::LineRead::Eof) => {
                let _ = tx.send(ReaderMsg::Closed("stdout EOF".to_string()));
                return;
            }
            Err(e) => {
                let _ = tx.send(ReaderMsg::Closed(e.to_string()));
                return;
            }
        }
    }
}

/// All connected external MCP servers for one Agent run, plus
/// the routing table from exposed names to (client, original
/// name) and human-readable setup diagnostics.
pub struct McpManager {
    clients: Vec<McpClient>,
    routes: std::collections::HashMap<String, (usize, String)>,
    pub errors: Vec<String>,
}

impl McpManager {
    pub fn from_specs(specs: &[McpServerSpec], cwd: &Path) -> Self {
        let mut clients = Vec::new();
        let mut errors = Vec::new();
        let mut routes: std::collections::HashMap<String, (usize, String)> =
            std::collections::HashMap::new();
        let mut taken: HashSet<String> = crate::provider::tool_definitions()
            .iter()
            .map(|d| d.name.clone())
            .collect();
        for spec in specs {
            match McpClient::connect(spec, cwd) {
                Ok(mut client) => {
                    let idx = clients.len();
                    // De-duplicate exposed names across servers
                    // (and against built-ins) with _2/_3 suffixes.
                    for tool in client.tools.iter_mut() {
                        let mut candidate = tool.exposed.clone();
                        let mut n = 2usize;
                        while taken.contains(&candidate) {
                            candidate = format!("{}__{n}", tool.exposed);
                            if candidate.chars().count() > 64 {
                                candidate = format!(
                                    "{}_{}",
                                    tool.exposed
                                        .chars()
                                        .take(64usize.saturating_sub(4))
                                        .collect::<String>(),
                                    n
                                );
                            }
                            n += 1;
                        }
                        taken.insert(candidate.clone());
                        tool.exposed = candidate.clone();
                        routes.insert(candidate, (idx, tool.name.clone()));
                    }
                    clients.push(client);
                }
                Err(e) => errors.push(e),
            }
        }
        Self {
            clients,
            routes,
            errors,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.clients.is_empty()
    }

    pub fn tool_definitions(&self) -> Vec<ToolDef> {
        let mut out = Vec::new();
        for client in &self.clients {
            out.extend(client.tool_definitions());
        }
        out
    }

    /// True when `name` is routed to an external MCP tool.
    pub fn routes(&self, name: &str) -> bool {
        self.routes.contains_key(name)
    }

    pub fn call(&mut self, exposed_name: &str, arguments_json: &str) -> Result<String, String> {
        let Some((idx, original)) = self.routes.get(exposed_name).cloned() else {
            return Err(format!("unknown MCP tool: {exposed_name}"));
        };
        let Some(client) = self.clients.get_mut(idx) else {
            return Err(format!("MCP server for '{exposed_name}' is gone"));
        };
        client.call_tool(&original, arguments_json)
    }

    /// One line per server (or failure), for doctor/plan surfaces.
    pub fn diagnostics(&self) -> Vec<String> {
        let mut out: Vec<String> = self.errors.clone();
        for client in &self.clients {
            out.push(format!(
                "mcp server '{}': {} tool(s) available{}",
                client.server_name,
                client.tools.len(),
                if client.skipped.is_empty() {
                    String::new()
                } else {
                    format!(" ({} skipped: {})", client.skipped.len(), client.skipped.join("; "))
                }
            ));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_fake_server(dir: &Path) -> std::path::PathBuf {
        let path = dir.join("fake_mcp.py");
        std::fs::write(
            &path,
            r#"
import json, sys

TOOLS = [
    {"name": "echo", "description": "Echo text back",
     "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
    {"name": "boom", "description": "Always errors",
     "inputSchema": {"type": "object", "properties": {}}},
    {"name": "weird.name/x", "description": "Odd name",
     "inputSchema": {"type": "object", "properties": {}}},
]

def send(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()

def main():
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        msg = json.loads(line)
        method = msg.get("method")
        mid = msg.get("id")
        if method == "initialize":
            send({"jsonrpc": "2.0", "id": mid, "result": {"protocolVersion": "2024-11-05", "capabilities": {}, "serverInfo": {"name": "fake", "version": "1"}}})
        elif method == "notifications/initialized":
            continue
        elif method == "tools/list":
            send({"jsonrpc": "2.0", "id": mid, "result": {"tools": TOOLS}})
        elif method == "tools/call":
            name = msg["params"]["name"]
            args = msg["params"].get("arguments", {})
            if name == "echo":
                send({"jsonrpc": "2.0", "id": mid, "result": {"content": [{"type": "text", "text": "echo: " + str(args.get("text", ""))}], "isError": False}})
            elif name == "boom":
                send({"jsonrpc": "2.0", "id": mid, "result": {"content": [{"type": "text", "text": "kaboom"}], "isError": True}})
            else:
                send({"jsonrpc": "2.0", "id": mid, "result": {"content": [{"type": "text", "text": "odd ok"}], "isError": False}})
        elif mid is not None:
            send({"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": "unknown method"}})

main()
"#,
        )
        .unwrap();
        path
    }

    #[test]
    fn fake_mcp_server_end_to_end() {
        let dir = std::env::temp_dir().join(format!("ab-mcpclient-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = write_fake_server(&dir);
        let spec = McpServerSpec {
            name: "fake".to_string(),
            argv: vec!["python3".to_string(), script.to_string_lossy().into_owned()],
        };
        let mut mgr = McpManager::from_specs(std::slice::from_ref(&spec), &dir);
        assert!(mgr.errors.is_empty(), "{:?}", mgr.errors);
        let defs = mgr.tool_definitions();
        let names: Vec<&str> = defs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, vec!["mcp__fake__echo", "mcp__fake__boom", "mcp__fake__weird_name_x"], "{names:?}");
        let echo = defs.iter().find(|d| d.name == "mcp__fake__echo").unwrap();
        assert!(echo.description.contains("MCP server 'fake'"), "{}", echo.description);
        assert!(echo.parameters.contains("\"text\""), "{}", echo.parameters);
        // Happy path call.
        let out = mgr.call("mcp__fake__echo", r#"{"text":"hi there"}"#).unwrap();
        assert_eq!(out, "echo: hi there");
        // isError surfaces as Err with the server's text.
        let err = mgr.call("mcp__fake__boom", "{}").unwrap_err();
        assert!(err.contains("kaboom"), "{err}");
        // Odd remote names route via their sanitized exposed name.
        assert_eq!(mgr.call("mcp__fake__weird_name_x", "{}").unwrap(), "odd ok");
        // Non-object arguments are refused client-side.
        let err = mgr.call("mcp__fake__echo", "[1,2]").unwrap_err();
        assert!(err.contains("must be a JSON object"), "{err}");
        let diag = mgr.diagnostics();
        assert!(diag.iter().any(|d| d.contains("mcp server 'fake': 3 tool(s)")), "{diag:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_server_is_reported_not_fatal() {
        let dir = std::env::temp_dir().join(format!("ab-mcpmissing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let spec = McpServerSpec {
            name: "gone".to_string(),
            argv: vec!["definitely-not-a-real-binary-autobuild-test".to_string()],
        };
        let mgr = McpManager::from_specs(std::slice::from_ref(&spec), &dir);
        assert!(mgr.is_empty());
        assert_eq!(mgr.tool_definitions().len(), 0);
        assert!(
            mgr.errors.iter().any(|e| e.contains("failed to start")),
            "{:?}",
            mgr.errors
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exposed_names_sanitize_and_cap() {
        assert_eq!(exposed_tool_name("docs", "get.page"), "mcp__docs__get_page");
        let long = exposed_tool_name("a-very-long-server-name-for-tests", &"t".repeat(80));
        assert!(long.chars().count() <= 64, "{long}");
        assert!(long.starts_with("mcp__"), "{long}");
    }
}
