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
                "perf {}ms · tools {} · provider {} · tok {}+{} ${:.4}",
                result.elapsed_ms,
                result.tool_calls,
                result.provider_name,
                result.prompt_tokens,
                result.completion_tokens,
                result.cost_usd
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
                let approved = input.contains("--yes") || cfg.auto_approve;
                let clean = input.replace("--yes", "").trim().to_string();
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

pub fn doctor(cfg: &Config) -> String {
    let key = if cfg.api_key().is_some() {
        "api key: present (env, never stored)"
    } else {
        "api key: none — local provider active"
    };
    format!(
        "workspace={} provider={} model={} endpoint={} max_turns={} auto_approve={} shell={} {key}",
        cfg.workspace.display(),
        cfg.provider,
        cfg.model,
        cfg.endpoint,
        cfg.max_turns,
        cfg.auto_approve,
        if cfg.allow_shell { "allowed" } else { "disabled" }
    )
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
