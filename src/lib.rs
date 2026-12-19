//! Autobuild library crate. The `autobuild` binary (`main.rs`) is a thin
//! shell over these modules; unit tests live beside each module and
//! `tests/codebase.rs` exercises the public seams end to end.
//!
//! Module map:
//! - `theme`    Automata palette + splash (single source of brand truth)
//! - `config`   local key=value config + env overrides
//! - `sandbox`  workspace-locked paths, binary detection, tool errors
//! - `tools`    list/read/write/edit/grep/run behind approval gates
//! - `diff`     line diff previews for edits
//! - `provider` MockProvider (offline) / HttpProvider (`--features http`)
//! - `agent`    prompt -> plan -> approved tools -> summary
//! - `bandit`   UCB1 learned orchestration: swarm outcomes ledger -> topology suggestions
//! - `cli`      pure argument parsing (`parse_args`)
//! - `session`  interactive REPL + slash commands
//! - `session_store` local JSONL persistence (`.autobuild/sessions/`)
//! - `tui`      boxed terminal frames + status bar
//! - `mcp`      stdio JSON-RPC server (`autobuild mcp-serve`): initialize/ping/tools/list + gated tools/call
pub mod agent;
pub mod bandit;
pub mod cli;
pub mod config;
pub mod diff;
pub mod json;
pub mod logo_art;
pub mod mcp_client;
pub mod mcp;
pub mod provider;
pub mod research;
pub mod swarm;
pub mod sandbox;
pub mod search;
pub mod session;
pub mod session_store;
pub mod theme;
pub mod tools;
pub mod tui;
