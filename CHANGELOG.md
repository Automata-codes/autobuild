# Changelog

## 0.3.0 — real model tool-loop + benchmarks
- Provider trait is now chat-with-tools (`Message`/native `tool_calls`):
  model → sandbox tools → ground-truth results → model, with bounded
  context, per-turn read cache, `max_turns` stopping rule, perf line
  (ms/tools/provider) per turn, and HTTP retries/backoff.
- Direct one-shot grammar anchored to first word + filename/command
  tokens (live-found hijack: “empty list” in a bugfix task).
- `--unattended` approval mode; `AUTOBUILD_MAX_TURNS/UNATTENDED`.
- Benchmark harness (`benchmarks/`): 5 isolated tasks, external
  checkers, pass@1/time scoring. First real run **5/5 (100%)**,
  mean 5.6s on `stealth/tinsel-alpha`. Mock provider scores 0/5 by
  design (no model) — recorded as baseline, never gamed.
- 38 tests green (27 unit + 3 loop + 8 integration), zero warnings.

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
