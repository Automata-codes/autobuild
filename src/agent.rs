//! The agent loop, v0.1.
//!
//! Architecture in one line: prompt -> plan -> approved tools -> summary.
//! The `Provider` seam is where a hosted model plugs in later; v0.1 ships
//! a deterministic local provider so the product works offline, shows
//! clients the full UX, and never needs a key to demo.

use crate::config::Config;
use crate::tools;
use std::path::Path;

pub struct TurnResult {
    pub plan: Vec<String>,
    pub summary: String,
    pub tool_output: Option<String>,
}

pub struct Agent<'a> {
    pub cfg: &'a Config,
    /// In-memory conversation. `/clear` empties it; nothing is uploaded.
    pub history: Vec<(String, String)>,
}

impl<'a> Agent<'a> {
    pub fn new(cfg: &'a Config) -> Self {
        Self {
            cfg,
            history: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.history.clear();
    }

    /// Plan first, act second. Mutating tools only run when `approved`.
    pub fn run(&mut self, prompt: &str, approved: bool) -> TurnResult {
        let ws: &Path = &self.cfg.workspace;
        let mut plan = vec![format!("Understand: {prompt}")];
        let lower = prompt.to_lowercase();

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
        } else if let Some(rest) = extract_after(&lower, "read ") {
            let target = first_token(rest);
            plan.push(format!("Read {target} (bounded, inside workspace)"));
            match tools::read_file(ws, &target, 16_384) {
                Ok(text) => (format!("Read {target} ({} bytes shown).", text.len()), Some(text)),
                Err(e) => (format!("{}: {e}", "Read failed"), None),
            }
        } else if let Some(rest) = extract_after(&lower, "write ") {
            // Syntax: write <path>: <content>
            let (path, content) = match rest.split_once(": ") {
                Some((p, c)) => (first_token(p), c.trim().to_string()),
                None => (first_token(rest), String::new()),
            };
            plan.push(format!("Write {path} ({} bytes)", content.len()));
            match tools::write_file(ws, &path, &content, approved) {
                Ok(p) => (
                    format!("Wrote {}.", p.display()),
                    Some("approval recorded".into()),
                ),
                Err(e) => (
                    format!("Not written: {e}. Re-run with --yes to approve."),
                    None,
                ),
            }
        } else if let Some(rest) = extract_after(&lower, "run ") {
            plan.push("Run shell command (opt-in only)".into());
            match tools::run_shell(ws, rest.trim(), self.cfg.allow_shell) {
                Ok(out) => ("Command finished.".into(), Some(out)),
                Err(e) => (format!("Shell blocked: {e}"), None),
            }
        } else {
            plan.push("Draft a step-by-step plan (local provider)".into());
            plan.push("Name the exact files/commands you want; try: list files, read <path>".into());
            let summary = format!(
                "Local provider ({} / {}): plan ready for \"{}\". \
                 Configure AUTOBUILD_PROVIDER + AUTOBUILD_API_KEY for a hosted model; \
                 the tool seam above is already live.",
                self.cfg.provider, self.cfg.model, prompt
            );
            (summary, None)
        };

        self.history.push((prompt.to_string(), summary.clone()));
        TurnResult {
            plan,
            summary,
            tool_output,
        }
    }
}

fn extract_after<'b>(haystack: &'b str, needle: &str) -> Option<&'b str> {
    haystack.find(needle).map(|i| &haystack[i + needle.len()..])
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
}
