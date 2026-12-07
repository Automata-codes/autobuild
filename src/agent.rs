//! The agent loop.
//!
//! Two entry paths, one tool layer:
//! - **Direct commands** (`list files`, `read X`, `grep Y`,
//!   `edit X: a => b --yes`, `write X: …`, `run …`) execute one approved
//!   tool — the CLI grammar engineers type by hand.
//! - **General tasks** go through the model loop: system prompt +
//!   bounded repo context → provider `chat` with native tool calls →
//!   execute tools in the sandbox → feed results back as ground truth →
//!   repeat until the model answers or `max_turns` stopping condition.
//!
//! Nothing is pattern-matched to specific benchmark tasks: the loop is
//! the generic LLM-drives-tools pattern, and tools are the same
//! approval-gated primitives everywhere.

use crate::config::Config;
use crate::provider::{
    provider_from_config, tool_definitions, Message, Provider, ToolCall,
};
use crate::tools;
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

pub struct TurnResult {
    pub plan: Vec<String>,
    pub summary: String,
    pub tool_output: Option<String>,
    pub preview: Option<String>,
    pub elapsed_ms: u64,
    pub tool_calls: usize,
    pub provider_name: String,
}

pub struct Agent<'a> {
    pub cfg: &'a Config,
    pub provider: Box<dyn Provider>,
    pub history: Vec<(String, String)>,
}

const SYSTEM_PROMPT_TEMPLATE: &str = "\
You are Autobuild, a precise senior coding agent working in the workspace at {workspace}.

How to work:
- Inspect before you edit: use list_files, read_file and grep to learn the code.
- Prefer edit_file for small changes (exact find string from a read), write_file for new files.
- Paths are workspace-relative. Stay inside the workspace.
- After changing code, VERIFY: run_shell the relevant tests/build when shell is available, read failures as ground truth, and fix. Never claim success on unverified changes when you could have tested.
- If a tool returns ERROR, change approach (re-read the file, use a different anchor) instead of repeating the identical call.
- Minimal scope: no unrelated refactors, no invented APIs — read the actual signatures.
- When finished, answer with a concise final summary: what changed, which files, and how you verified it.";

impl<'a> Agent<'a> {
    pub fn new(cfg: &'a Config) -> Self {
        Self {
            cfg,
            provider: provider_from_config(cfg),
            history: Vec::new(),
        }
    }

    pub fn with_provider(provider: Box<dyn Provider>, cfg: &'a Config) -> Self {
        Self {
            cfg,
            provider,
            history: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.history.clear();
    }

    pub fn provider_name(&self) -> &str {
        self.provider.name()
    }

    pub fn run(&mut self, prompt: &str, approved: bool) -> TurnResult {
        let started = Instant::now();
        let ws: &Path = &self.cfg.workspace;
        let provider_name = self.provider.name().to_string();
        let mut plan = vec![format!("Understand: {prompt}")];
        let lower = prompt.to_lowercase();
        let mut preview: Option<String> = None;
        let mut tool_calls: usize = 0;
        let approved_eff = approved || self.cfg.auto_approve;

        // Direct commands are anchored: the first word decides. A general
        // task merely *mentioning* "list/read/run…" must reach the model
        // loop, never a pattern branch (found live against a hosted model).
        let trimmed = lower.trim();
        let words: Vec<&str> = trimmed.split_whitespace().collect();
        let first_word = words.first().copied().unwrap_or("");
        let second_word = words.get(1).copied().unwrap_or("");
        // Direct grammar is strict (benchmark-driven): `write x: …` needs a
        // filename-like path, `run …` needs a command-like token, etc.
        // Natural requests ("Write a script that…", "Read the file and
        // fix it") fall through to the model loop instead of being
        // misparsed as one-shot commands.
        let is_list_cmd = trimmed == "list"
            || trimmed.starts_with("what files")
            || ((first_word == "list" || first_word == "ls")
                && matches!(second_word, "files" | "file" | "everything" | "all" | "workspace" | "repo" | "repository" | "dir" | "directory" | "contents"));
        let grep_rest = if (first_word == "grep" || first_word == "search")
            && !second_word.is_empty()
            && second_word != "for"
        {
            extract_after_ci(prompt, "grep ").or_else(|| extract_after_ci(prompt, "search "))
        } else {
            None
        };
        let edit_rest = if first_word == "edit" {
            extract_after_ci(prompt, "edit ").filter(|rest| {
                parse_edit(rest).map(|(p, _, _)| looks_like_path(&p)).unwrap_or(false)
            })
        } else {
            None
        };
        let read_rest = if first_word == "read" && looks_like_path(second_word) {
            extract_after_ci(prompt, "read ")
        } else {
            None
        };
        let write_rest = if first_word == "write" {
            extract_after_ci(prompt, "write ").filter(|rest| {
                rest.split_once(": ")
                    .map(|(p, _)| p.trim() == first_token(p) && looks_like_path(p.trim()))
                    .unwrap_or(false)
            })
        } else {
            None
        };
        let run_rest = if first_word == "run" && looks_like_command(second_word) {
            extract_after_ci(prompt, "run ")
        } else {
            None
        };
        let (summary, tool_output) = if is_list_cmd {
            plan.push("Inspect workspace tree (read-only)".into());
            tool_calls = 1;
            match tools::list_files(ws, 200) {
                Ok(files) => {
                    let body = if files.is_empty() {
                        "(empty workspace)".to_string()
                    } else {
                        files.join("\n")
                    };
                    plan.push(format!("Report {} paths", files.len()));
                    (format!("Workspace contains {} entries.", files.len()), Some(body))
                }
                Err(e) => (format!("Could not list workspace: {e}"), None),
            }
        } else if let Some(rest) = grep_rest {
            let needle = rest.trim().to_string();
            plan.push(format!("Search workspace text for {needle:?} (read-only)"));
            tool_calls = 1;
            match tools::grep(ws, &needle, 50) {
                Ok(hits) => {
                    let n = hits.len();
                    let body = if hits.is_empty() {
                        "(no matches)".to_string()
                    } else {
                        hits.join("\n")
                    };
                    plan.push(format!("Report {n} match(es)"));
                    (format!("Found {n} match(es) for {needle:?}."), Some(body))
                }
                Err(e) => (format!("Search failed: {e}"), None),
            }
        } else if let Some(rest) = edit_rest {
            match parse_edit(rest) {
                Some((path, find, repl)) => {
                    plan.push(format!("Edit {path}: {find:?} -> {repl:?}"));
                    if approved_eff {
                        tool_calls = 1;
                        if let Ok(old) = tools::read_file(ws, &path, 1_048_576) {
                            preview = Some(crate::diff::render_diff(
                                &old,
                                &old.replace(&find, &repl),
                            ));
                        }
                    }
                    match tools::edit_replace(ws, &path, &find, &repl, approved_eff) {
                        Ok(p) => (format!("Edited {}.", p.display()), Some("approval recorded".into())),
                        Err(e) => (
                            format!("Not edited: {e}. Re-run with --yes to approve."),
                            None,
                        ),
                    }
                }
                None => ("Edit syntax: edit <path>: <find> => <repl>".to_string(), None),
            }
        } else if let Some(rest) = read_rest {
            let target = first_token(rest);
            plan.push(format!("Read {target} (bounded, inside workspace)"));
            tool_calls = 1;
            match tools::read_file(ws, &target, 16_384) {
                Ok(text) => (format!("Read {target} ({} bytes shown).", text.len()), Some(text)),
                Err(e) => (format!("Read failed: {e}"), None),
            }
        } else if let Some(rest) = write_rest {
            let (path, content) = match rest.split_once(": ") {
                Some((p, c)) => (first_token(p), c.trim().to_string()),
                None => (first_token(rest), String::new()),
            };
            plan.push(format!("Write {path} ({} bytes)", content.len()));
            if approved_eff {
                tool_calls = 1;
                let old = tools::read_file(ws, &path, 1_048_576).unwrap_or_default();
                preview = Some(crate::diff::render_diff(&old, &content));
            }
            match tools::write_file(ws, &path, &content, approved_eff) {
                Ok(p) => (format!("Wrote {}.", p.display()), Some("approval recorded".into())),
                Err(e) => (
                    format!("Not written: {e}. Re-run with --yes to approve."),
                    None,
                ),
            }
        } else if let Some(rest) = run_rest {
            plan.push("Run shell command (opt-in only)".into());
            tool_calls = 1;
            match tools::run_shell(ws, rest.trim(), self.cfg.allow_shell) {
                Ok(out) => ("Command finished.".into(), Some(out)),
                Err(e) => (format!("Shell blocked: {e}"), None),
            }
        } else {
            // General task: model-driven loop.
            let (final_text, output, calls) =
                self.run_llm_loop(prompt, approved_eff, &mut plan);
            tool_calls = calls;
            (final_text, output)
        };

        self.history.push((prompt.to_string(), summary.clone()));
        TurnResult {
            plan,
            summary,
            tool_output,
            preview,
            elapsed_ms: started.elapsed().as_millis() as u64,
            tool_calls,
            provider_name,
        }
    }

    /// The real loop: provider ↔ tools with ground-truth feedback,
    /// bounded context, per-turn read cache, and a hard stopping rule.
    fn run_llm_loop(
        &mut self,
        prompt: &str,
        approved: bool,
        plan: &mut Vec<String>,
    ) -> (String, Option<String>, usize) {
        let ws = self.cfg.workspace.clone();
        let system = SYSTEM_PROMPT_TEMPLATE.replace("{workspace}", &ws.display().to_string());
        let mut messages: Vec<Message> = vec![Message::system(system)];
        // Bounded history: last 6 turns (context budget is a perf dial).
        for (u, a) in self.history.iter().rev().take(6).rev() {
            messages.push(Message::user(u.clone()));
            messages.push(Message::assistant(a.clone()));
        }
        messages.push(Message::user(format!(
            "{}\n\nTask: {prompt}",
            self.repo_context()
        )));

        let tools = tool_definitions();
        let mut cache: HashMap<String, String> = HashMap::new();
        let mut transcript: Vec<String> = Vec::new();
        let mut executed = 0usize;

        for _turn in 0..self.cfg.max_turns {
            let reply = match self.provider.chat(&messages, &tools) {
                Ok(r) => r,
                Err(e) => {
                    return (
                        format!("Provider error ({} / {}): {e}", self.provider.name(), self.cfg.model),
                        non_empty(transcript),
                        executed,
                    )
                }
            };
            if reply.tool_calls.is_empty() {
                let text = if reply.content.trim().is_empty() {
                    "Provider returned an empty final answer.".to_string()
                } else {
                    reply.content
                };
                let summary = if self.provider.name() == "mock" {
                    format!("Local provider (mock / {}): {text}", self.cfg.model)
                } else {
                    format!("Provider ({} / {}): {text}", self.provider.name(), self.cfg.model)
                };
                return (summary, non_empty(transcript), executed);
            }
            let mut assistant_msg = Message::assistant(reply.content.clone());
            assistant_msg.tool_calls = reply.tool_calls.clone();
            messages.push(assistant_msg);
            for call in &reply.tool_calls {
                plan.push(format!("Tool: {} {}", call.name, call_brief(call)));
                let result = self.execute_tool(call, approved, &mut cache);
                transcript.push(format!("{} -> {}", call.name, first_line(&result)));
                messages.push(Message::tool(result, &call.id, &call.name));
                executed += 1;
            }
        }
        (
            format!(
                "Stopped after reaching max turns ({}); work may be incomplete — inspect the workspace and continue the task.",
                self.cfg.max_turns
            ),
            non_empty(transcript),
            executed,
        )
    }

    fn repo_context(&self) -> String {
        let ws = &self.cfg.workspace;
        let mut ctx = String::from("Workspace map:");
        match tools::list_files(ws, 120) {
            Ok(files) => {
                ctx.push('\n');
                ctx.push_str(&truncate(&files.join("\n"), 4000));
            }
            Err(_) => ctx.push_str("\n(empty or unreadable)"),
        }
        if let Ok(readme) = tools::read_file(ws, "README.md", 2_000) {
            ctx.push_str("\n\nREADME excerpt:\n");
            ctx.push_str(&truncate(&readme, 2_000));
        }
        truncate(&ctx, 6_000)
    }

    fn execute_tool(
        &self,
        call: &ToolCall,
        approved: bool,
        cache: &mut HashMap<String, String>,
    ) -> String {
        let ws = &self.cfg.workspace;
        let args = &call.arguments;
        let result: Result<String, String> = (|| {
            match call.name.as_str() {
                "list_files" => tools::list_files(ws, 200)
                    .map(|f| f.join("\n"))
                    .map_err(|e| e.to_string()),
                "read_file" => {
                    let path = arg_string(args, "path").ok_or("missing arg: path")?;
                    if let Some(hit) = cache.get(&path) {
                        return Ok(hit.clone());
                    }
                    let text = tools::read_file(ws, &path, 16_384).map_err(|e| e.to_string())?;
                    cache.insert(path, text.clone());
                    Ok(text)
                }
                "write_file" => {
                    let path = arg_string(args, "path").ok_or("missing arg: path")?;
                    let content = arg_string(args, "content").unwrap_or_default();
                    let p = tools::write_file(ws, &path, &content, approved)
                        .map_err(|e| e.to_string())?;
                    cache.remove(&path);
                    Ok(format!("wrote {} ({} bytes)", p.display(), content.len()))
                }
                "edit_file" => {
                    let path = arg_string(args, "path").ok_or("missing arg: path")?;
                    let find = arg_string(args, "find").ok_or("missing arg: find")?;
                    let repl = arg_string(args, "replace").unwrap_or_default();
                    let p = tools::edit_replace(ws, &path, &find, &repl, approved)
                        .map_err(|e| e.to_string())?;
                    cache.remove(&path);
                    Ok(format!("edited {}", p.display()))
                }
                "grep" => {
                    let pattern = arg_string(args, "pattern")
                        .or_else(|| arg_string(args, "needle"))
                        .or_else(|| arg_string(args, "query"))
                        .ok_or("missing arg: pattern")?;
                    tools::grep(ws, &pattern, 50)
                        .map(|h| {
                            if h.is_empty() {
                                "(no matches)".to_string()
                            } else {
                                h.join("\n")
                            }
                        })
                        .map_err(|e| e.to_string())
                }
                "run_shell" => {
                    let command = arg_string(args, "command").ok_or("missing arg: command")?;
                    tools::run_shell(ws, &command, self.cfg.allow_shell)
                        .map_err(|e| e.to_string())
                }
                other => Err(format!("unknown tool: {other}")),
            }
        })();
        match result {
            Ok(text) => truncate(&text, 12_000),
            Err(e) => format!("ERROR: {e}"),
        }
    }
}

fn non_empty(v: Vec<String>) -> Option<String> {
    if v.is_empty() {
        None
    } else {
        Some(v.join("\n"))
    }
}

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").to_string()
}

fn call_brief(call: &ToolCall) -> String {
    let mut brief = String::new();
    for key in ["path", "pattern", "command"] {
        if let Some(v) = arg_string(&call.arguments, key) {
            brief = format!("{key}={}", truncate(&v, 80));
            break;
        }
    }
    brief
}

pub fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let kept: String = s.chars().take(max_chars).collect();
    format!("{kept}\n…[truncated]")
}

/// Minimal JSON-object string-arg extraction (default build has no
/// serde). Handles the escapes a model actually emits: \" \\ \n \r \t
/// \b \f \/ \uXXXX including surrogate pairs.
pub fn arg_string(json: &str, key: &str) -> Option<String> {
    let start = value_start(json, key)?;
    parse_json_string(&json[start..])
}

fn value_start(json: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)? + needle.len();
    let colon = json[pos..].find(':')? + pos + 1;
    let mut i = colon;
    let bytes = json.as_bytes();
    while i < bytes.len() && (bytes[i] as char).is_whitespace() {
        i += 1;
    }
    Some(i)
}

fn parse_json_string(s: &str) -> Option<String> {
    let mut chars = s.chars();
    if chars.next()? != '"' {
        return None;
    }
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'b' => out.push('\u{0008}'),
                'f' => out.push('\u{000C}'),
                'u' => {
                    let hex1: String = chars.by_ref().take(4).collect();
                    let mut code = u32::from_str_radix(&hex1, 16).ok()?;
                    // Surrogate pair: combine \uD83D\uDE00 style sequences.
                    if (0xD800..0xDC00).contains(&code) {
                        let save: String = chars.clone().collect();
                        let mut probe = save.chars();
                        if probe.next() == Some('\\') && probe.next() == Some('u') {
                            let hex2: String = probe.by_ref().take(4).collect();
                            if let Ok(low) = u32::from_str_radix(&hex2, 16) {
                                if (0xDC00..0xE000).contains(&low) {
                                    code = 0x10000
                                        + (((code - 0xD800) << 10) | (low - 0xDC00));
                                    for _ in 0..6 {
                                        chars.next();
                                    }
                                }
                            }
                        }
                    }
                    out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// Edit syntax on the original-case prompt: `<path>: <find> => <repl>`.
fn parse_edit(rest: &str) -> Option<(String, String, String)> {
    let (path_part, remainder) = rest.split_once(": ")?;
    let (find, repl) = remainder.split_once(" => ")?;
    Some((first_token(path_part), find.to_string(), repl.trim().to_string()))
}

fn extract_after_ci<'b>(haystack: &'b str, needle_lower: &str) -> Option<&'b str> {
    let lower = haystack.to_lowercase();
    let idx = lower.find(needle_lower)?;
    Some(&haystack[idx + needle_lower.len()..])
}

/// Filename-like token: has an extension/slash, or is an ALL-CAPS name
/// like README. Used to keep natural-language prompts out of the direct
/// one-shot grammar.
fn looks_like_path(token: &str) -> bool {
    let t = token.trim_matches(|c| c == '"' || c == '\'' || c == '`' || c == ':');
    if t.is_empty() {
        return false;
    }
    if t.contains('.') || t.contains('/') {
        return true;
    }
    t.len() >= 2
        && t.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn looks_like_command(token: &str) -> bool {
    matches!(
        token,
        "cargo" | "python3" | "python" | "pytest" | "npm" | "npx" | "node" | "git" | "make"
            | "go" | "ls" | "bash" | "sh" | "rustc" | "deno" | "bun" | "pnpm" | "yarn"
    ) || token.contains('/')
}

fn first_token(s: &str) -> String {
    s.trim()
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|c| c == '"' || c == '\'' || c == '`')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn generic_prompt_plans_without_touching_disk() {
        let mut cfg = Config::default();
        cfg.workspace = std::env::temp_dir();
        let mut agent = Agent::new(&cfg);
        let r = agent.run("design a cache for me", false);
        assert!(!r.plan.is_empty());
        assert!(r.summary.contains("Local provider"), "{}", r.summary);
    }

    #[test]
    fn edit_syntax_parses_and_preserves_case() {
        let (p, f, r) = parse_edit("Src/Main.rs: Hello World => Goodbye World").unwrap();
        assert_eq!(p, "Src/Main.rs");
        assert_eq!(f, "Hello World");
        assert_eq!(r, "Goodbye World");
    }

    #[test]
    fn write_content_preserves_case() {
        let dir = std::env::temp_dir().join(format!("ab-agent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let mut agent = Agent::new(&cfg);
        let r = agent.run("write Note.txt: HelloMixedCase", true);
        assert!(r.summary.contains("Wrote"), "{}", r.summary);
        assert_eq!(
            std::fs::read_to_string(dir.join("Note.txt")).unwrap(),
            "HelloMixedCase"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn general_task_mentioning_list_reaches_model_loop() {
        // Regression (live-found): "empty list" in a bugfix task must not
        // be hijacked by the direct `list` command branch.
        let mut cfg = Config::default();
        cfg.workspace = std::env::temp_dir();
        let mut agent = Agent::new(&cfg);
        let r = agent.run("fix the empty list bug in stats.py", false);
        assert!(r.summary.contains("Local provider"), "{}", r.summary);
        assert_eq!(r.tool_calls, 0);
    }

    #[test]
    fn natural_prompts_are_not_hijacked_by_direct_grammar() {
        // "Write a script that…" / "Read the file and fix it" are general
        // tasks for the model loop, not one-shot write/read commands.
        let mut cfg = Config::default();
        cfg.workspace = std::env::temp_dir();
        let mut agent = Agent::new(&cfg);
        for prompt in [
            "Write a script that sums a CSV column",
            "Read the stats file and fix the bug in it",
            "Run a quick sanity check on this project",
        ] {
            let r = agent.run(prompt, false);
            assert!(
                r.summary.contains("Local provider"),
                "prompt hijacked: {prompt} -> {r:?}",
                r = r.plan
            );
            assert_eq!(r.tool_calls, 0, "prompt: {prompt}");
        }
    }

    #[test]
    fn arg_string_decodes_escapes() {
        let j = r#"{"path":"a/b.rs","content":"line1\nline2 \"q\" \\ A"}"#;
        assert_eq!(arg_string(j, "path").unwrap(), "a/b.rs");
        assert_eq!(arg_string(j, "content").unwrap(), "line1\nline2 \"q\" \\ A");
        assert_eq!(arg_string(j, "missing"), None);
    }
}
