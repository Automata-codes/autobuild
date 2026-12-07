//! Interactive session: splash, prompt loop, slash commands.
//! `/clear` removes the conversation from memory — the product promise
//! is local-first: no telemetry, no upload, history stays on this disk.

use crate::agent::Agent;
use crate::config::Config;
use crate::theme;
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
    if let Some(out) = &result.tool_output {
        for line in out.lines() {
            println!("    {}", line);
        }
    }
    println!("  {}", theme::paint(theme::ACCENT_STRONG, &result.summary));
}

pub fn interactive(cfg: &Config) {
    print!("{}", theme::splash());
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    let mut agent = Agent::new(cfg);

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
                println!("  Conversation cleared from memory.");
            }
            "/theme" => {
                println!("  Automata gray system:");
                for (role, hex) in theme::palette() {
                    println!("    {:16} {}", role, hex);
                }
            }
            "/model" => println!("  provider={} model={}", cfg.provider, cfg.model),
            "/doctor" => println!("  {}", doctor(cfg)),
            _ if input.starts_with('/') => {
                println!("  Unknown command. Try /help");
            }
            _ => {
                let approved = input.contains("--yes");
                let clean = input.replace("--yes", "").trim().to_string();
                let result = agent.run(&clean, approved);
                render_turn(&clean, &result);
            }
        }
    }
    println!("{}", theme::paint(theme::TEXT_DIM, "  Autobuild session ended. Work local, ship proud."));
}

pub fn doctor(cfg: &Config) -> String {
    let key = if cfg.api_key().is_some() {
        "api key: present (env, never stored)"
    } else {
        "api key: none — local provider active"
    };
    format!(
        "workspace={} provider={} model={} shell={} {key}",
        cfg.workspace.display(),
        cfg.provider,
        cfg.model,
        if cfg.allow_shell { "allowed" } else { "disabled" }
    )
}

pub fn help_text() -> &'static str {
    "Commands:\n  \
     /help    this text\n  \
     /model   show provider + model\n  \
     /doctor  workspace + config health\n  \
     /theme   show Automata brand palette\n  \
     /clear   remove this conversation from memory\n  \
     /exit    quit\n\
     Try:  list files  ·  read README.md  ·  write notes.txt: hello --yes"
}
