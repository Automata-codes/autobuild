# Changelog

## 0.2.0 — full codebase rebuild
- Lib+bin crate layout; thin `main.rs` over `autobuild_lib` (12 modules).
- `provider` seam: offline `MockProvider` + `HttpProvider`
  (`--features http`, chat-completions API, key from env only).
- Tools: exact-string `edit` with unified diff preview, workspace `grep`,
  bounded reads, approval-gated writes, opt-in shell. `sandbox` path jail
  extracted with binary detection and typed `ToolError`.
- `cli` pure parser: subcommands `doctor/init/mcp-serve`, flags
  `--yes/--allow-shell/--tui/--model/--provider/--endpoint`.
- `session_store`: local JSONL under `.autobuild/sessions/`; `/clear`
  wipes memory and disk. `--tui` boxed frames + status bar (`tui`).
- `mcp-serve`: stdio JSON-RPC discovery (`initialize`, `ping`, `tools/list`).
- Tests: 24 unit + 8 integration (RED-first), all green, zero warnings.

## 0.1.0 — vertical slice
- Splash REPL, plan-first agent loop, list/read/write tools, offline
  provider, Automata branding and gear-robot mark. 8 tests.
