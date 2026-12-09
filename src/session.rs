//! Interactive session: splash, prompt loop, slash commands, local
//! session persistence. `/clear` removes the conversation from memory
//! *and* deletes the on-disk JSONL — local-first, no telemetry.

use crate::agent::Agent;
use crate::config::Config;
use crate::session_store::SessionStore;
use crate::theme;
use crate::tui;
use std::io::{BufRead, Write};

pub fn render_turn(prompt: &str, result: &crate::agent::TurnResult) {
    println!("{}", theme::paint(theme::TEXT_DIM, &format!("› {prompt}")));
    for (i, step) in result.plan.iter().enumerate() {
        println!(
            "  {} {}",
            theme::paint(theme::ACCENT, &format!("[{}/{}]", i + 1, result.plan.len())),
            step
        );
    }
    if let Some(preview) = &result.preview {
        println!("  {}", theme::paint(theme::ACCENT, "diff preview:"));
        for line in preview.lines() {
            let hex = if line.starts_with('+') {
                theme::OK
            } else if line.starts_with('-') {
                theme::ERR
            } else {
                theme::TEXT_DIM
            };
            println!("    {}", theme::paint(hex, line));
        }
    }
    if let Some(out) = &result.tool_output {
        for line in out.lines() {
            println!("    {}", line);
        }
    }
    println!("  {}", theme::paint(theme::ACCENT_STRONG, &result.summary));
    println!(
        "  {}",
        theme::paint(
            theme::TEXT_FAINT,
            &format!(
                "perf {}ms · tools {} · provider {} · tok {}+{} ${:.4} cached {}",
                result.elapsed_ms,
                result.tool_calls,
                result.provider_name,
                result.prompt_tokens,
                result.completion_tokens,
                result.cost_usd,
                result.cached_tokens
            )
        )
    );
}

pub fn interactive(cfg: &Config) {
    run_session(cfg, false);
}

pub fn interactive_tui(cfg: &Config) {
    run_session(cfg, true);
}

fn run_session(cfg: &Config, tui_mode: bool) {
    print!("{}", theme::splash());
    let store = SessionStore::new(&cfg.workspace);
    if cfg.workspace.join(".autobuild").exists() {
        println!(
            "  {}",
            theme::paint(theme::TEXT_FAINT, &format!("session store: {} entr(ies) on disk", store.count()))
        );
    }
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    let mut agent = Agent::new(cfg);
    // Resume: turns persisted by earlier processes re-enter history
    // (bounded to the last 6) instead of starting with amnesia.
    let resumed = agent.seed_history(store.load());
    if resumed > 0 {
        println!(
            "  {}",
            theme::paint(
                theme::TEXT_FAINT,
                &format!("resumed {resumed} previous turn(s) from disk")
            )
        );
    }

    if tui_mode {
        let width = 72;
        println!(
            "{}",
            tui::frame(
                "AUTOBUILD — Automata",
                "splash above · type below\ntools: list · read · grep · edit · write · run",
                &tui::status_bar(agent.provider_name(), &cfg.model, 0),
                width,
            )
        );
    }

    loop {
        print!("{}", theme::paint(theme::ACCENT_STRONG, "\nautobuild › "));
        let _ = std::io::stdout().flush();
        let Some(Ok(line)) = lines.next() else {
            println!();
            break;
        };
        let input = line.trim();
        if input.is_empty() {
            continue;
        }
        match input {
            "/exit" | "/quit" | "/q" => break,
            "/help" => println!("{}", help_text()),
            "/clear" => {
                agent.clear();
                let _ = store.clear();
                println!("  Conversation cleared from memory and disk.");
            }
            "/theme" => {
                println!("  Automata gray system:");
                for (role, hex) in theme::palette() {
                    println!("    {:16} {}", role, hex);
                }
            }
            "/model" => println!(
                "  provider={} ({}) model={} endpoint={}",
                cfg.provider,
                agent.provider_name(),
                cfg.model,
                cfg.endpoint
            ),
            "/tools" => println!(
                "  list (read) · read <path> · grep <term> ·\n  \
                 write <path>: <text> --yes · edit <path>: a => b --yes · run <cmd> (shell opt-in)"
            ),
            "/doctor" => println!("  {}", doctor(cfg)),
            _ if input.starts_with('/') => println!("  Unknown command. Try /help"),
            _ => {
                let (clean, yes_token) = strip_yes_token(input);
                let approved = yes_token || cfg.auto_approve;
                let result = agent.run(&clean, approved);
                let _ = store.append("user", &clean);
                let _ = store.append("assistant", &result.summary);
                render_turn(&clean, &result);
                if tui_mode {
                    println!(
                        "{}",
                        tui::frame(
                            "AUTOBUILD",
                            &result.summary,
                            &tui::status_bar(agent.provider_name(), &cfg.model, agent.history.len()),
                            72,
                        )
                    );
                }
            }
        }
    }
    println!(
        "{}",
        theme::paint(theme::TEXT_DIM, "  Autobuild session ended. Work local, ship proud.")
    );
}

/// Seed agent history from the on-disk session store, but only
/// when a store already exists. One-shot/benchmark runs in fresh
/// workspaces must not create state (or pollute patch captures);
/// workspaces with a prior interactive session resume continuity.
pub fn seed_from_store(agent: &mut Agent, store: &SessionStore) -> usize {
    if !store.path.exists() {
        return 0;
    }
    agent.seed_history(store.load_recent(12))
}

/// Approval consent is an exact trailing `--yes` token (its own
/// whitespace-delimited word at end of line), stripped once.
/// A mere mention of `--yes` inside the text never approves, and
/// content occurrences are never deleted.
pub fn strip_yes_token(input: &str) -> (String, bool) {
    let trimmed = input.trim_end();
    if let Some(rest) = trimmed.strip_suffix("--yes") {
        if rest.is_empty() || rest.ends_with(char::is_whitespace) {
            return (rest.trim().to_string(), true);
        }
    }
    (trimmed.to_string(), false)
}

pub fn doctor(cfg: &Config) -> String {
    let key = if cfg.api_key().is_some() {
        "api key: present (env, never stored)"
    } else {
        "api key: none — local provider active"
    };
    // Capability transparency: surface the configured runtime state
    // (effort, verification gate, episodic memory, tool surface,
    // compiled-in http support) instead of making users guess.
    let verify = if cfg.verify_command.is_empty() {
        "off".to_string()
    } else {
        let cmd: String = cfg.verify_command.chars().take(60).collect();
        if cfg.verify_trusted {
            format!("{cmd} (trusted)")
        } else {
            format!("{cmd} (needs shell consent)")
        }
    };
    let lessons = if cfg.lessons_file.is_empty() {
        "off".to_string()
    } else {
        match crate::agent::load_lessons_excerpt(&cfg.workspace, &cfg.lessons_file, cfg.lessons_trusted) {
            Some(ex) => format!(
                "{} ({} chars loaded)",
                cfg.lessons_file,
                ex.chars().count()
            ),
            None => format!("{} (missing)", cfg.lessons_file),
        }
    };
    format!(
        "workspace={} provider={} model={} endpoint={} max_turns={} auto_approve={} shell={} {key} | effort={} verify={} lessons={} tools={} http_feature={} shell_timeout={}s",
        cfg.workspace.display(),
        cfg.provider,
        cfg.model,
        cfg.endpoint,
        cfg.max_turns,
        cfg.auto_approve,
        if cfg.allow_shell { "allowed" } else { "disabled" },
        crate::provider::reasoning_effort_for(&cfg.model),
        verify,
        lessons,
        crate::provider::tool_definitions().len(),
        if cfg!(feature = "http") { "on" } else { "off" },
        cfg.shell_timeout
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_from_store_only_when_store_exists() {
        // One-shot resume must not create state in fresh workspaces
        // (benchmarks/scripts run there): seed only when a session
        // store already exists, capped at the last 6 paired turns.
        let dir = std::env::temp_dir().join(format!("ab-seedstore-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let store = SessionStore::new(&dir);
        let mut agent = Agent::new(&cfg);
        assert_eq!(seed_from_store(&mut agent, &store), 0);
        assert!(!store.path.exists(), "seeding created a store in a fresh workspace");
        for i in 0..8 {
            store.append("user", &format!("q{i}")).unwrap();
            store.append("assistant", &format!("a{i}")).unwrap();
        }
        assert_eq!(seed_from_store(&mut agent, &store), 6);
        assert_eq!(agent.history[0].0, "q2");
        assert_eq!(agent.history[5].1, "a7");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn yes_approval_requires_trailing_token() {
        // Consent must be an exact trailing token, not a substring
        // mention: "explain --yes" must not approve writes, and a
        // trailing approval token is stripped exactly once.
        assert_eq!(
            strip_yes_token("write a.txt: hi --yes"),
            ("write a.txt: hi".to_string(), true)
        );
        assert_eq!(
            strip_yes_token("explain --yes flag"),
            ("explain --yes flag".to_string(), false)
        );
        assert_eq!(
            strip_yes_token("write a.txt: x--yes"),
            ("write a.txt: x--yes".to_string(), false)
        );
        assert_eq!(strip_yes_token("--yes"), (String::new(), true));
        assert_eq!(
            strip_yes_token("write a.txt: --yes --yes"),
            ("write a.txt: --yes".to_string(), true)
        );
    }

    #[test]
    fn doctor_shows_effort_verify_lessons_and_tools() {
        let mut cfg = Config::default();
        let line = doctor(&cfg);
        assert!(line.contains("effort=max"), "{line}");
        assert!(line.contains("verify=off"), "{line}");
        assert!(line.contains("lessons=off"), "{line}");
        assert!(line.contains("tools=6"), "{line}");
        assert!(line.contains("shell_timeout=180"), "{line}");
        cfg.verify_command = "cargo test".to_string();
        cfg.lessons_file = ".autobuild/lessons.md".to_string();
        let line = doctor(&cfg);
        assert!(line.contains("verify=cargo test"), "{line}");
        assert!(line.contains("(needs shell consent)"), "{line}");
        assert!(line.contains("lessons=.autobuild/lessons.md"), "{line}");
        cfg.model = "other/model".to_string();
        assert!(doctor(&cfg).contains("effort=default"), "non-muse effort");
    }
}

pub fn help_text() -> &'static str {
    "Commands:\n  \
     /help    this text\n  \
     /model   show provider + model + endpoint\n  \
     /tools   show agent tool syntax\n  \
     /doctor  workspace + config health\n  \
     /theme   show Automata brand palette\n  \
     /clear   remove this conversation from memory and disk\n  \
     /exit    quit\n\
     Try:  list files  ·  read README.md  ·  grep autobuild\n      \
     write notes.txt: hello --yes  ·  edit notes.txt: hello => hi --yes"
}
