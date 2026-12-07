//! Minimal MCP-style JSON-RPC over stdio: `autobuild mcp-serve`.
//! Hand-rolled JSON string handling (stdlib only, default build) is
//! enough for initialize / ping / tools/list — the discovery surface
//! editors use to find Autobuild's tools. Tool *execution* stays in the
//! agent loop where approvals live.

use std::io::{BufRead, Write};

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn extract_id(line: &str) -> String {
    if let Some(pos) = line.find("\"id\"") {
        let rest = &line[pos + 4..];
        if let Some(colon) = rest.find(':') {
            let tail = rest[colon + 1..].trim_start();
            let token: String = tail
                .chars()
                .take_while(|c| *c != ',' && *c != '}' && !c.is_whitespace())
                .collect();
            if !token.is_empty() {
                return token;
            }
        }
    }
    "null".to_string()
}

fn extract_method(line: &str) -> Option<String> {
    let pos = line.find("\"method\"")?;
    let rest = &line[pos + 8..];
    let colon = rest.find(':')?;
    let tail = rest[colon + 1..].trim_start().strip_prefix('"')?;
    let end = tail.find('"')?;
    Some(tail[..end].to_string())
}

const TOOLS_JSON: &str = r#"[
  {"name":"autobuild_list","description":"List workspace files (read-only)"},
  {"name":"autobuild_read","description":"Read a workspace file, bounded"},
  {"name":"autobuild_write","description":"Write a workspace file (approval required)"},
  {"name":"autobuild_edit","description":"Exact-string edit in a workspace file (approval required)"},
  {"name":"autobuild_grep","description":"Search workspace text (read-only)"},
  {"name":"autobuild_run","description":"Run a shell command (opt-in only)"}
]"#;

/// Handle one JSON-RPC line. `None` for non-JSON input (ignored on the wire).
pub fn handle_line(line: &str) -> Option<String> {
    let method = extract_method(line)?;
    let id = extract_id(line);
    let result = match method.as_str() {
        "initialize" => format!(
            r#"{{"protocolVersion":"2024-11-05","capabilities":{{"tools":{{}}}},"serverInfo":{{"name":"Autobuild","version":"{}"}}}}"#,
            crate::theme::VERSION
        ),
        "ping" => "{}".to_string(),
        "tools/list" => format!("{{\"tools\":{TOOLS_JSON}}}"),
        other => {
            return Some(format!(
                r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32601,"message":"method not found: {}"}}}}"#,
                json_escape(other)
            ))
        }
    };
    Some(format!(r#"{{"jsonrpc":"2.0","id":{id},"result":{result}}}"#))
}

pub fn serve() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if let Some(resp) = handle_line(&line) {
            println!("{resp}");
            let _ = stdout.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_tools_and_unknown() {
        let r = handle_line(r#"{"jsonrpc":"2.0","id":7,"method":"initialize"}"#).unwrap();
        assert!(r.contains("\"id\":7") && r.contains("Autobuild"));
        let r = handle_line(r#"{"id":"abc","method":"tools/list"}"#).unwrap();
        assert!(r.contains("\"id\":\"abc\"") && r.contains("autobuild_edit"));
        let r = handle_line(r#"{"id":1,"method":"nope"}"#).unwrap();
        assert!(r.contains("-32601"));
        assert!(handle_line("hello").is_none());
    }

    #[test]
    fn escapes_json() {
        assert_eq!(json_escape("a\"b\nc\\d"), "a\\\"b\\nc\\\\d");
        assert_eq!(json_escape("\u{1}"), "\\u0001");
    }
}
