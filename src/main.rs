//! Autobuild — Automata's professional terminal coding agent.
//! Binary name, folder (`autocodes`) and brand are all ours: clean-room
//! Rust, written from a functional spec. See NOTICE and docs/DESIGN.md.

mod agent;
mod config;
mod session;
mod theme;
mod tools;

use config::Config;
use std::process::ExitCode;

const VERSION: &str = "0.1.0";

const HELP: &str = "\
AUTOBUILD  ·  Automata coding agent  (autocodes)

USAGE
  autobuild                      interactive session
  autobuild \"<prompt>\"           one-shot task, e.g. autobuild \"list files\"
  autobuild doctor               config + workspace health
  autobuild init                 create ./.autobuild/config in this folder
  autobuild --help | --version

FLAGS
  --yes                          approve writes for this one-shot run
  --allow-shell                  allow shell tool for this run (default off)
  --model <name>                 override model for this run
  --provider <name>              override provider (default: mock/offline)

EXAMPLES
  autobuild \"read Cargo.toml\"
  autobuild \"write notes.txt: ship it\" --yes
  AUTOBUILD_ALLOW_SHELL=1 autobuild \"run cargo test\"

Local-first: no telemetry. /clear removes the conversation from memory.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut cfg = Config::load();
    let mut approved = false;
    let mut prompt_parts: Vec<String> = Vec::new();
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" | "help" => {
                print!("{HELP}");
                return ExitCode::SUCCESS;
            }
            "--version" | "-V" | "version" => {
                println!("autobuild {VERSION} (Automata · autocodes)");
                return ExitCode::SUCCESS;
            }
            "--yes" | "-y" => approved = true,
            "--allow-shell" => cfg.allow_shell = true,
            "--model" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    cfg.set("model", v);
                }
            }
            "--provider" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    cfg.set("provider", v);
                }
            }
            a if a.starts_with("--model=") => cfg.set("model", &a["--model=".len()..]),
            a if a.starts_with("--provider=") => {
                cfg.set("provider", &a["--provider=".len()..])
            }
            "doctor" if prompt_parts.is_empty() => {
                println!("{}", theme::paint(theme::ACCENT_STRONG, &session::doctor(&cfg)));
                return ExitCode::SUCCESS;
            }
            "init" if prompt_parts.is_empty() => {
                match init_project(&cfg) {
                    Ok(p) => println!("Created {} — edit it, then run `autobuild`.", p.display()),
                    Err(e) => {
                        eprintln!("init failed: {e}");
                        return ExitCode::FAILURE;
                    }
                }
                return ExitCode::SUCCESS;
            }
            other => prompt_parts.push(other.to_string()),
        }
        i += 1;
    }

    if prompt_parts.is_empty() {
        session::interactive(&cfg);
        return ExitCode::SUCCESS;
    }

    let prompt = prompt_parts.join(" ");
    let mut agent = agent::Agent::new(&cfg);
    let result = agent.run(&prompt, approved);
    session::render_turn(&prompt, &result);
    ExitCode::SUCCESS
}

fn init_project(cfg: &Config) -> std::io::Result<std::path::PathBuf> {
    let dir = cfg.workspace.join(".autobuild");
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("config");
    if !file.exists() {
        std::fs::write(
            &file,
            "# Autobuild project config — key=value, env vars override these.\n\
             model=autobuild-auto\nprovider=mock\nallow_shell=false\n",
        )?;
    }
    Ok(file)
}
