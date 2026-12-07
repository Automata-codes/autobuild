# Autobuild architecture (v0.2 codebase)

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
   ├─► mcp::serve (stdio JSON-RPC discovery: initialize / ping / tools/list)
   └─► doctor / init / --help / --version
```

## Modules

| Module | Responsibility | Key API |
| --- | --- | --- |
| `theme` | Automata palette, splash | `palette()`, `splash()`, `VERSION` |
| `config` | key=value files + env, endpoint/model/provider | `Config::load/set/api_key` |
| `sandbox` | path jail, binary sniffing, `ToolError` | `resolve_inside`, `looks_binary` |
| `tools` | list/read/write/edit/grep/run (approval-gated) | `read_file`, `edit_replace`, `grep`, `run_shell` |
| `diff` | LCS line diff | `line_diff`, `render_diff` |
| `provider` | model seam | `Provider` trait, `MockProvider`, `HttpProvider`, `provider_from_config` |
| `agent` | intents → plan → tools → summary | `Agent::run(prompt, approved)` |
| `cli` | pure arg parsing | `parse_args` → `ParsedArgs`/`Action` |
| `session` | REPL, `/clear`, `/tools`, `--tui` | `interactive`, `interactive_tui`, `doctor` |
| `session_store` | `.autobuild/sessions/session.jsonl` | `append/load/count/clear` |
| `tui` | boxed frames + status bar (pure) | `frame`, `status_bar` |
| `mcp` | stdio discovery server | `handle_line`, `serve`, `json_escape` |

## Invariants (tested)

- No tool writes outside the workspace; `..`/absolute paths rejected.
- Writes/edits require recorded approval (`--yes`); shell off by default.
- Edit with an absent pattern fails loudly (`PatternNotFound`).
- Provider key comes from `AUTOBUILD_API_KEY` at call time, never stored.
- `/clear` empties memory **and** deletes the session file.
- Default build is stdlib-only; hosted HTTP is `--features http` (`ureq`).

## Build matrix

```bash
cargo test                          # 24 unit + 8 integration
cargo build --release               # offline stdlib binary (~430K)
cargo build --release --features http   # + hosted provider (~2.3M)
```
