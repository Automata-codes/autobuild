//! Agent-loop tests with a scripted provider: verifies the real
//! ReAct-style loop (model -> tool calls -> ground truth -> model)
//! without network or API keys. Written RED-first for v0.3.

use autobuild_lib::agent::Agent;
use autobuild_lib::config::Config;
use autobuild_lib::provider::{
    tool_definitions, AssistantReply, Message, Provider, ToolCall,
};
use std::cell::RefCell;
use std::collections::VecDeque;

struct ScriptedProvider {
    replies: RefCell<VecDeque<AssistantReply>>,
}

impl Provider for ScriptedProvider {
    fn name(&self) -> &str {
        "scripted"
    }
    fn chat(
        &self,
        _messages: &[Message],
        _tools: &[autobuild_lib::provider::ToolDef],
    ) -> Result<AssistantReply, String> {
        self.replies
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| "script exhausted".to_string())
    }
}

fn tool_reply(id: &str, name: &str, arguments: &str) -> AssistantReply {
    AssistantReply {
        content: String::new(),
        tool_calls: vec![ToolCall {
            id: id.to_string(),
            name: name.to_string(),
            arguments: arguments.to_string(),
        }],
        prompt_tokens: 0,
        completion_tokens: 0,
        cached_tokens: 0,
        reasoning_tokens: 0,
        cost_usd: 0.0,
        finish_reason: None,
    }
}

fn tmpws(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ab-loop-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn loop_reads_edits_and_finishes() {
    let ws = tmpws("fix");
    std::fs::write(
        ws.join("stats.py"),
        "def average(xs):\n    return sum(xs) / len(xs)\n",
    )
    .unwrap();
    let provider = ScriptedProvider {
        replies: RefCell::new(VecDeque::from(vec![
            tool_reply("c1", "read_file", r#"{"path":"stats.py"}"#),
            tool_reply(
                "c2",
                "edit_file",
                r#"{"path":"stats.py","find":"return sum(xs) / len(xs)","replace":"if not xs:\n    raise ValueError('empty list')\n    return sum(xs) / len(xs)"}"#,
            ),
            AssistantReply::text("Fixed average for empty lists."),
        ])),
    };
    let mut cfg = Config::default();
    cfg.workspace = ws.clone();
    let mut agent = Agent::with_provider(Box::new(provider), &cfg);
    let result = agent.run("fix the average bug in stats.py", true);
    assert!(result.summary.contains("Fixed average"), "summary: {}", result.summary);
    assert_eq!(result.tool_calls, 2, "plan: {:?}", result.plan);
    let body = std::fs::read_to_string(ws.join("stats.py")).unwrap();
    assert!(body.contains("ValueError"), "file: {body}");
    let _ = std::fs::remove_dir_all(&ws);
}

#[test]
fn loop_stops_at_max_turns() {
    let ws = tmpws("maxturns");
    std::fs::write(ws.join("a.txt"), "hi\n").unwrap();
    let provider = ScriptedProvider {
        replies: RefCell::new(
            (0..10)
                .map(|i| tool_reply(&format!("c{i}"), "read_file", r#"{"path":"a.txt"}"#))
                .collect(),
        ),
    };
    let mut cfg = Config::default();
    cfg.workspace = ws.clone();
    cfg.max_turns = 2;
    let mut agent = Agent::with_provider(Box::new(provider), &cfg);
    let result = agent.run("keep reading a.txt forever", true);
    assert!(result.summary.contains("max turns"), "summary: {}", result.summary);
    assert_eq!(result.tool_calls, 2);
    let _ = std::fs::remove_dir_all(&ws);
}

#[test]
fn tool_definitions_cover_core_tools() {
    let defs = tool_definitions();
    let names: Vec<&str> = defs.iter().map(|t| t.name.as_str()).collect();
    for expected in ["list_files", "read_file", "write_file", "edit_file", "grep", "run_shell"] {
        assert!(names.contains(&expected), "missing {expected} in {names:?}");
    }
}
