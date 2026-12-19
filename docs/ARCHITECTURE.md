# Autobuild architecture (v0.3 codebase)

Lib + bin crate. `src/main.rs` is a thin shell; all behaviour lives in
`autobuild_lib` so unit tests (beside each module) and integration tests
(`tests/codebase.rs`) exercise the same seams clients use.

```
main.rs ──► cli::parse_args (pure) ──► Config::load (files → env)
   │
   ├─► session (REPL / --tui frames, slash commands)
   │      └─► agent::Agent ──► provider (Mock | Http behind --features http)
   │             └─► tools ──► sandbox (workspace-locked paths)
   │                    ├─► diff (edit/write previews)
   │                    └─► session_store (local JSONL, /clear deletes)
   ├─► mcp::serve (stdio JSON-RPC: initialize / ping / tools/list + gated tools/call)
   └─► doctor / init / --help / --version
```

## Modules

| Module | Responsibility | Key API |
| --- | --- | --- |
| `theme` | Automata palette, splash | `palette()`, `splash()`, `VERSION` |
| `config` | key=value files + env, endpoint/model/provider | `Config::load/set/api_key` |
| `sandbox` | path jail, binary sniffing, `ToolError` | `resolve_inside`, `looks_binary` |
| `tools` | list/read/write/edit/grep/run (approval-gated); optional bubblewrap shell sandbox (fail-closed) | `read_file`, `edit_replace`, `grep`, `run_shell_status_in_cancellable_opts` |
| `diff` | LCS line diff | `line_diff`, `render_diff` |
| `provider` | model seam | `Provider` trait, `MockProvider`, `HttpProvider`, `provider_from_config` |
| `agent` | intents → plan → tools → summary | `Agent::run(prompt, approved)` |
| `bandit` | UCB1 learned orchestration: swarm outcomes ledger (`.autobuild/swarm/outcomes.jsonl`) → `/swarm` topology suggestions (cold-start safe, deterministic) | `suggest`, `ingest`, `policy_note` |
| `cli` | pure arg parsing | `parse_args` → `ParsedArgs`/`Action` |
| `session` | REPL, `/clear`, `/tools`, `--tui` | `interactive`, `interactive_tui`, `doctor` |
| `session_store` | `.autobuild/sessions/session.jsonl` | `append/load/count/clear` |
| `tui` | boxed frames + status bar (pure) | `frame`, `status_bar` |
| `mcp` | stdio JSON-RPC server (gated tools/call) | `handle_line_with_config`, `serve`, `json_escape` |
| `mcp_client` | stdio JSON-RPC client to operator-configured external MCP servers (discovery + approval-gated calls) | `McpManager::from_specs`, `McpClient::connect` |
| `json` | Minimal stdlib JSON parser/serializer (no serde in default builds) | `parse`, `Value::to_compact_string` |

## Invariants (tested)

- No *structured* tool (read/write/edit/grep/list/stat) writes outside the workspace; `..`/absolute paths rejected. Shell, when explicitly enabled, is not a sandbox: it runs with the user's privileges (filtered environment) and can access the filesystem and network.
- Writes/edits require recorded approval (`--yes` / `auto_approve`); shell off by default.
- Edit with an absent pattern fails loudly (`PatternNotFound`).
- Provider key comes from `AUTOBUILD_API_KEY` at call time, never stored.
- `/clear` empties memory **and** deletes the session file.
- Default build is stdlib-only; hosted HTTP is `--features http` (`ureq`).

## Build matrix

```bash
cargo test                          # full suites, default + --features http (counts in CHANGELOG.md)
cargo build --release               # offline stdlib binary
cargo build --release --features http   # + hosted provider
```
