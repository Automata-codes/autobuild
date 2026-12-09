//! Autobuild — Automata's professional terminal coding agent.
//! Thin binary shell: parse with `cli`, configure, dispatch.
//! All behaviour lives in the `autobuild_lib` crate (see `src/lib.rs`).

use autobuild_lib::agent::Agent;
use autobuild_lib::cli::{parse_args, Action};
use autobuild_lib::config::Config;
use autobuild_lib::{mcp, session, theme};
use std::process::ExitCode;

const HELP: &str = "\
AUTOBUILD  ·  Automata coding agent  (autocodes)

USAGE
  autobuild                      interactive session
  autobuild --tui                framed terminal session
  autobuild \"<prompt>\"           one-shot task, e.g. autobuild \"list files\"
  autobuild doctor               config + workspace health
  autobuild init                 create ./.autobuild/config in this folder
  autobuild mcp-serve            MCP-style discovery server on stdio
  autobuild --help | --version

FLAGS
  --yes                          approve writes/edits for this run
  --allow-shell                  allow shell tool for this run (default off)
  --unattended                   pre-approve writes/edits (benchmarks/scripts)
  --model <name>                 override model for this run
  --provider <name>              http (default; offline mock without a key) or mock
  --endpoint <url>               provider endpoint (chat-completions API)
  --max-turns <n>                max model-loop turns per task (default 50, max 200, env AUTOBUILD_MAX_TURNS)
  --verify <cmd>                 gate: run <cmd> after edits; finish only if it passes (env AUTOBUILD_VERIFY)
  --lessons <path>               episodic memory file: injected into context, failed runs appended (env AUTOBUILD_LESSONS)

EXAMPLES
  autobuild \"read Cargo.toml\"
  autobuild \"grep TODO\"
  autobuild \"edit src/main.rs: old => new\" --yes
  AUTOBUILD_ALLOW_SHELL=1 autobuild \"run cargo test\"
  cargo build --features http  # hosted provider build

Local-first: no telemetry. /clear removes the conversation from memory and disk.
";

/// Checked CLI writes (false on EPIPE/write error): entry-point
/// prints must never panic via println!/eprintln! when stdout or
/// stderr is a closed pipe (cycles 74–76 policy).
fn out_line<W: std::io::Write>(w: &mut W, text: &str) -> bool {
    writeln!(w, "{text}").is_ok()
}

fn out_str<W: std::io::Write>(w: &mut W, text: &str) -> bool {
    w.write_all(text.as_bytes()).is_ok()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let parsed = match parse_args(&args) {
        Ok(p) => p,
        Err(e) => {
            let mut err = std::io::stderr().lock();
            out_line(&mut err, &format!("autobuild: {e}\n\n{HELP}"));
            return ExitCode::from(2);
        }
    };

    let mut cfg = Config::load();
    if parsed.allow_shell {
        cfg.allow_shell = true;
    }
    if parsed.unattended {
        cfg.set("auto_approve", "true");
    }
    if let Some(v) = &parsed.model {
        cfg.set("model", v);
    }
    if let Some(v) = &parsed.provider {
        cfg.set("provider", v);
    }
    if let Some(v) = &parsed.endpoint {
        cfg.set("endpoint", v);
    }
    if let Some(v) = parsed.max_turns {
        cfg.set("max_turns", &v.to_string());
    }
    if let Some(v) = &parsed.verify_command {
        cfg.set("verify_command", v);
        cfg.verify_trusted = true;
    }
    if let Some(v) = &parsed.lessons_file {
        cfg.set("lessons_file", v);
        cfg.lessons_trusted = true;
    }

    match parsed.action {
        Action::Help => {
            let mut out = std::io::stdout().lock();
            out_str(&mut out, HELP);
            ExitCode::SUCCESS
        }
        Action::Version => {
            let mut out = std::io::stdout().lock();
            out_line(&mut out, &format!("autobuild {} (Automata · autocodes)", theme::VERSION));
            ExitCode::SUCCESS
        }
        Action::Doctor => {
            let mut out = std::io::stdout().lock();
            out_line(&mut out, &theme::paint(theme::ACCENT_STRONG, &session::doctor(&cfg)));
            ExitCode::SUCCESS
        }
        Action::Init => match init_project(&cfg) {
            Ok(p) => {
                let mut out = std::io::stdout().lock();
                out_line(&mut out, &format!("Created {} — edit it, then run `autobuild`.", p.display()));
                ExitCode::SUCCESS
            }
            Err(e) => {
                let mut err = std::io::stderr().lock();
                out_line(&mut err, &format!("init failed: {e}"));
                ExitCode::FAILURE
            }
        },
        Action::McpServe => {
            mcp::serve(&cfg);
            ExitCode::SUCCESS
        }
        Action::Interactive => {
            if parsed.tui {
                session::interactive_tui(&cfg);
            } else {
                session::interactive(&cfg);
            }
            ExitCode::SUCCESS
        }
        Action::Once(prompt) => {
            let mut agent = Agent::new(&cfg);
            // Resume continuity only where a session store already
            // exists (prior interactive use); fresh one-shot and
            // benchmark workspaces stay pristine, and only a resumed
            // workspace gets this turn appended back to its store.
            let store = autobuild_lib::session_store::SessionStore::new(&cfg.workspace);
            let seeded = session::seed_from_store(&mut agent, &store);
            let result = agent.run(&prompt, parsed.approved);
            if seeded > 0 {
                let _ = store.append("user", &prompt);
                let _ = store.append("assistant", &result.summary);
            }
            session::render_turn(&prompt, &result);
            ExitCode::SUCCESS
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_writes_survive_broken_pipe() {
        // println!/eprintln! panic on EPIPE: `--help | head -1`
        // or a closed stdout must not crash the CLI entry prints.
        struct BrokenWriter;
        impl std::io::Write for BrokenWriter {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut sink = BrokenWriter;
        assert!(!out_line(&mut sink, "hello"));
        assert!(!out_str(&mut sink, "hello"));
        let mut buf: Vec<u8> = Vec::new();
        assert!(out_line(&mut buf, "hello"));
        assert_eq!(String::from_utf8_lossy(&buf), "hello\n");
    }
}

fn init_project(cfg: &Config) -> std::io::Result<std::path::PathBuf> {
    let dir = cfg.workspace.join(".autobuild");
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("config");
    if !file.exists() {
        std::fs::write(
            &file,
            "# Autobuild project config — key=value, env vars override these.\n\
             model=meta/muse-ember-1.1:free\nprovider=http\nallow_shell=false\n\
             # endpoint=https://api.autobuild.local/v1/chat/completions\n",
        )?;
    }
    Ok(file)
}
