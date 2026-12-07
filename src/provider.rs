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

#[derive(Debug, Clone, PartialEq)]
pub struct AssistantReply {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cost_usd: f64,
}

impl AssistantReply {
    pub fn text(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            tool_calls: vec![],
            prompt_tokens: 0,
            completion_tokens: 0,
            cost_usd: 0.0,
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
        }
    }
    fn new(role: &str, content: impl Into<String>) -> Self {
        Self {
            role: role.to_string(),
            content: content.into(),
            tool_call_id: None,
            tool_name: None,
            tool_calls: vec![],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON Schema (as text; parsed only by the HTTP provider).
    pub parameters: &'static str,
}

/// The agent-computer interface (ACI). Designed poka-yoke style:
/// workspace-relative paths only, one obvious tool per job, required
/// args minimal, descriptions say when *not* to use a tool.
pub fn tool_definitions() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "list_files",
            description: "List files in the workspace (read-only). Call first when exploring an unfamiliar repo.",
            parameters: r#"{"type":"object","properties":{},"required":[]}"#,
        },
        ToolDef {
            name: "read_file",
            description: "Read a workspace text file in bounded pages (~8KB). Always read a file before editing it. For large files pass offset (character offset) to page through instead of using shell sed/cat.",
            parameters: r#"{"type":"object","properties":{"path":{"type":"string","description":"Workspace-relative path"},"offset":{"type":"integer","description":"Byte offset to start reading at (default 0)"}},"required":["path"]}"#,
        },
        ToolDef {
            name: "write_file",
            description: "Create or overwrite a workspace file with full content. Use for new files or wholesale rewrites; prefer edit_file for small changes.",
            parameters: r#"{"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"}},"required":["path","content"]}"#,
        },
        ToolDef {
            name: "edit_file",
            description: "Replace an exact string (all occurrences) in a workspace file. The find string must match the file exactly as read; prefer a unique anchor.",
            parameters: r#"{"type":"object","properties":{"path":{"type":"string"},"find":{"type":"string","description":"Exact text to replace"},"replace":{"type":"string"}},"required":["path","find","replace"]}"#,
        },
        ToolDef {
            name: "grep",
            description: "Search workspace text for a literal string. Returns path:line:content matches. Use to find definitions/usages before editing.",
            parameters: r#"{"type":"object","properties":{"pattern":{"type":"string"}},"required":["pattern"]}"#,
        },
        ToolDef {
            name: "run_shell",
            description: "Run a shell command in the workspace (tests/builds/git). Only when shell is enabled. Use to verify your changes.",
            parameters: r#"{"type":"object","properties":{"command":{"type":"string","description":"e.g. cargo test or python3 -m pytest -q"}},"required":["command"]}"#,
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

pub struct HttpProvider {
    pub endpoint: String,
    pub model: String,
    pub api_key: String,
}

impl Provider for HttpProvider {
    fn name(&self) -> &str {
        "http"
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
}

#[cfg(feature = "http")]
fn http_chat(
    p: &HttpProvider,
    messages: &[Message],
    tools: &[ToolDef],
) -> Result<AssistantReply, String> {
    let msgs: Vec<serde_json::Value> = messages
        .iter()
        .map(|m| {
            let mut obj = serde_json::json!({"role": m.role, "content": m.content});
            if let Some(id) = &m.tool_call_id {
                obj.as_object_mut()
                    .unwrap()
                    .insert("tool_call_id".into(), serde_json::Value::String(id.clone()));
            }
            if let Some(name) = &m.tool_name {
                obj.as_object_mut()
                    .unwrap()
                    .insert("name".into(), serde_json::Value::String(name.clone()));
            }
            if !m.tool_calls.is_empty() {
                let calls: Vec<serde_json::Value> = m
                    .tool_calls
                    .iter()
                    .map(|c| {
                        serde_json::json!({
                            "id": c.id,
                            "type": "function",
                            "function": {"name": c.name, "arguments": c.arguments}
                        })
                    })
                    .collect();
                obj.as_object_mut()
                    .unwrap()
                    .insert("tool_calls".into(), serde_json::Value::Array(calls));
            }
            obj
        })
        .collect();
    let tools_json: Vec<serde_json::Value> = tools
        .iter()
        .map(|t| {
            serde_json::json!({
                "type": "function",
                "function": {
                    "name": t.name,
                    "description": t.description,
                    "parameters": serde_json::from_str::<serde_json::Value>(t.parameters)
                        .unwrap_or_else(|_| serde_json::json!({"type":"object","properties":{}}))
                }
            })
        })
        .collect();
    let body = serde_json::json!({
        "model": p.model,
        "messages": msgs,
        "tools": tools_json,
        "tool_choice": "auto",
        "temperature": 0.2,
        "max_tokens": 4096,
    })
    .to_string();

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
                let text = resp
                    .into_string()
                    .map_err(|e| format!("provider read failed: {e}"))?;
                let value: serde_json::Value = serde_json::from_str(&text)
                    .map_err(|e| format!("provider response not JSON: {e}"))?;
                if let Some(err) = value.get("error") {
                    return Err(format!("provider error: {err}"));
                }
                let msg = &value["choices"][0]["message"];
                let content = msg["content"].as_str().unwrap_or("").to_string();
                let mut calls = Vec::new();
                if let Some(arr) = msg["tool_calls"].as_array() {
                    for c in arr {
                        let args = match &c["function"]["arguments"] {
                            serde_json::Value::String(s) => s.clone(),
                            serde_json::Value::Null => "{}".to_string(),
                            other => other.to_string(),
                        };
                        calls.push(ToolCall {
                            id: c["id"].as_str().unwrap_or("").to_string(),
                            name: c["function"]["name"]
                                .as_str()
                                .unwrap_or("")
                                .to_string(),
                            arguments: args,
                        });
                    }
                }
                return Ok(AssistantReply {
                    content,
                    tool_calls: calls,
                    prompt_tokens: value["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
                    completion_tokens: value["usage"]["completion_tokens"]
                        .as_u64()
                        .unwrap_or(0),
                    cost_usd: value["usage"]["cost"].as_f64().unwrap_or(0.0),
                });
            }
            Err(e) => {
                last_err = format!("provider request failed (attempt {}): {e}", attempt + 1);
                if attempt < 2 {
                    std::thread::sleep(std::time::Duration::from_millis(400 * (attempt + 1)));
                }
            }
        }
    }
    Err(last_err)
}

/// Mock unless a hosted provider is configured *and* a key exists.
pub fn provider_from_config(cfg: &Config) -> Box<dyn Provider> {
    match (cfg.provider.as_str(), cfg.api_key()) {
        ("mock", _) | (_, None) => Box::new(MockProvider {
            model: cfg.model.clone(),
        }),
        (_, Some(key)) => Box::new(HttpProvider {
            endpoint: cfg.endpoint.clone(),
            model: cfg.model.clone(),
            api_key: key,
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
    fn factory_defaults_to_mock_without_key() {
        let cfg = Config::default();
        assert_eq!(provider_from_config(&cfg).name(), "mock");
    }

    #[cfg(not(feature = "http"))]
    #[test]
    fn http_without_feature_explains_the_build() {
        let p = HttpProvider {
            endpoint: "https://example.invalid/v1/chat/completions".into(),
            model: "x".into(),
            api_key: "k".into(),
        };
        let err = p.complete("hi", &[]).unwrap_err();
        assert!(err.contains("--features http"), "err: {err}");
    }
}
