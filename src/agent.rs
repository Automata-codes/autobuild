//! The agent loop: prompt -> plan -> approved tools -> summary.
//! Intents are recognised deterministically (list/read/write/edit/grep/run);
//! anything else goes to the configured `Provider` for a draft plan.
//! Tool execution never bypasses the approval/sandbox seams in `tools`.

use crate::config::Config;
use crate::provider::{provider_from_config, Provider};
use crate::tools;
use std::path::Path;

pub struct TurnResult {
    pub plan: Vec<String>,
    pub summary: String,
    pub tool_output: Option<String>,
    /// Unified preview for edit/write turns (audit before trust).
    pub preview: Option<String>,
}

pub struct Agent<'a> {
    pub cfg: &'a Config,
    pub provider: Box<dyn Provider>,
    /// In-memory conversation. `/clear` empties it; nothing is uploaded.
    pub history: Vec<(String, String)>,
}

impl<'a> Agent<'a> {
    pub fn new(cfg: &'a Config) -> Self {
        Self {
            cfg,
            provider: provider_from_config(cfg),
            history: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.history.clear();
    }

    pub fn provider_name(&self) -> &str {
        self.provider.name()
    }

    /// Plan first, act second. Mutating tools only run when `approved`.
    pub fn run(&mut self, prompt: &str, approved: bool) -> TurnResult {
        let ws: &Path = &self.cfg.workspace;
        let mut plan = vec![format!("Understand: {prompt}")];
        let lower = prompt.to_lowercase();
        let mut preview: Option<String> = None;

        let (summary, tool_output) = if lower.contains("list") || lower.contains("what files") {
            plan.push("Inspect workspace tree (read-only)".into());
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
        } else if let Some(rest) = extract_after_ci(prompt, "grep ")
            .or_else(|| extract_after_ci(prompt, "search "))
        {
            let needle = rest.trim().to_string();
            plan.push(format!("Search workspace text for {needle:?} (read-only)"));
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
        } else if let Some(rest) = extract_after_ci(prompt, "edit ") {
            match parse_edit(rest) {
                Some((path, find, repl)) => {
                    plan.push(format!("Edit {path}: {find:?} -> {repl:?}"));
                    if approved {
                        if let Ok(old) = tools::read_file(ws, &path, 1_048_576) {
                            preview = Some(crate::diff::render_diff(
                                &old,
                                &old.replace(&find, &repl),
                            ));
                        }
                    }
                    match tools::edit_replace(ws, &path, &find, &repl, approved) {
                        Ok(p) => (format!("Edited {}.", p.display()), Some("approval recorded".into())),
                        Err(e) => (
                            format!("Not edited: {e}. Re-run with --yes to approve."),
                            None,
                        ),
                    }
                }
                None => (
                    "Edit syntax: edit <path>: <find> => <repl>".to_string(),
                    None,
                ),
            }
        } else if let Some(rest) = extract_after_ci(prompt, "read ") {
            let target = first_token(rest);
            plan.push(format!("Read {target} (bounded, inside workspace)"));
            match tools::read_file(ws, &target, 16_384) {
                Ok(text) => (format!("Read {target} ({} bytes shown).", text.len()), Some(text)),
                Err(e) => (format!("Read failed: {e}"), None),
            }
        } else if let Some(rest) = extract_after_ci(prompt, "write ") {
            let (path, content) = match rest.split_once(": ") {
                Some((p, c)) => (first_token(p), c.trim().to_string()),
                None => (first_token(rest), String::new()),
            };
            plan.push(format!("Write {path} ({} bytes)", content.len()));
            if approved {
                let old = tools::read_file(ws, &path, 1_048_576).unwrap_or_default();
                preview = Some(crate::diff::render_diff(&old, &content));
            }
            match tools::write_file(ws, &path, &content, approved) {
                Ok(p) => (format!("Wrote {}.", p.display()), Some("approval recorded".into())),
                Err(e) => (
                    format!("Not written: {e}. Re-run with --yes to approve."),
                    None,
                ),
            }
        } else if let Some(rest) = extract_after_ci(prompt, "run ") {
            plan.push("Run shell command (opt-in only)".into());
            match tools::run_shell(ws, rest.trim(), self.cfg.allow_shell) {
                Ok(out) => ("Command finished.".into(), Some(out)),
                Err(e) => (format!("Shell blocked: {e}"), None),
            }
        } else {
            plan.push(format!(
                "Draft a step-by-step plan via {} provider",
                self.provider.name()
            ));
            plan.push("Or name a tool: list files · read <path> · grep <term> · edit <path>: a => b".into());
            let drafted = self
                .provider
                .complete(prompt, &self.history)
                .unwrap_or_else(|e| format!("provider unavailable: {e}"));
            let summary = format!(
                "Local provider ({} / {}): {}",
                self.cfg.provider, self.cfg.model, drafted
            );
            (summary, None)
        };

        self.history.push((prompt.to_string(), summary.clone()));
        TurnResult {
            plan,
            summary,
            tool_output,
            preview,
        }
    }
}

/// Edit syntax on the original-case prompt: `<path>: <find> => <repl>`.
fn parse_edit(rest: &str) -> Option<(String, String, String)> {
    let (path_part, remainder) = rest.split_once(": ")?;
    let (find, repl) = remainder.split_once(" => ")?;
    Some((first_token(path_part), find.to_string(), repl.trim().to_string()))
}

/// Case-insensitive needle search that returns original-case remainder.
fn extract_after_ci<'b>(haystack: &'b str, needle_lower: &str) -> Option<&'b str> {
    let lower = haystack.to_lowercase();
    let idx = lower.find(needle_lower)?;
    // Byte-index/length note: needle is ASCII, and case-folding ASCII
    // preserves byte offsets for the prompts this seam accepts.
    Some(&haystack[idx + needle_lower.len()..])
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
        assert!(r.summary.contains("Local provider"));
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
}
