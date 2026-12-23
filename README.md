<p align="center">
  <img src="assets/logo.svg" width="120" alt="Autobuild gear-robot logo">
</p>

<h1 align="center">Autobuild</h1>
<p align="center"><b>Automata's professional coding agent for the terminal.</b><br>
Plan → approved tools → summary. Local-first, no telemetry, Rust throughout.</p>

<p align="center">
  <code>Rust</code> · <code>offline by default</code> · <code>Apache-2.0</code> · <code>v0.3.0</code>
</p>

---

Autobuild is a clean-room terminal coding agent built fresh in Rust under
the **Automata** brand — steel-gray, precise, and made to feel like a tool
engineers trust and clients respect. Its functionality follows the proven
shape of modern terminal agents (prompt, plan, tools, approval, summary);
every line of code, copy and artwork here is original. See
[`docs/DESIGN.md`](docs/DESIGN.md) and [`NOTICE`](NOTICE).

## Quick start

```bash
cargo build --release          # Rust stable, stdlib-only — nothing to fetch
cargo build --release --features http   # + hosted provider (HTTPS)
./target/release/autobuild     # splash + interactive session
./target/release/autobuild --tui        # framed terminal session
./target/release/autobuild --fullscreen # Codex-style full-screen terminal UI
./target/release/autobuild web          # local web app on 127.0.0.1:7681
AUTOBUILD_WEB_TOKEN=secret ./target/release/autobuild web  # require X-Autobuild-Token
./target/release/autobuild "list files"
./target/release/autobuild "grep TODO"
./target/release/autobuild "edit src/main.rs: old => new" --yes
./target/release/autobuild "write notes.txt: ship it" --yes
./target/release/autobuild "append notes.txt: more" --yes
AUTOBUILD_ALLOW_SHELL=1 ./target/release/autobuild "run cargo test"
cargo test                     # full suites, default + --features http (counts in CHANGELOG.md)
```

Config: `~/.autocodes/config`, then `./.autobuild/config` (run `autobuild init`),
then environment (`AUTOBUILD_MODEL`, `AUTOBUILD_PROVIDER`,
`AUTOBUILD_ALLOW_SHELL`, `AUTOBUILD_API_KEY`). Keys are read from the
environment at call time and never written to disk by Autobuild.

## What it does today (v0.3 codebase)

| Capability | Behaviour |
| --- | --- |
| Interactive + TUI | Automata splash, `autobuild ›` prompt, `--tui` boxed frames, and `--fullscreen` Codex-style streaming TUI (transcript, live plan/tool, diffs, approval/trust/status overlays, slash palette, OSC title) |
| Web app (`autobuild web`) | Embedded Codex-style light UI: sidebar task history, live 500 ms running state, review cards with real diffs, stats/status/shortcuts/activity modals, mobile drawer, token gate on `/api/*` |
| `/clear` | Removes the conversation from memory **and** disk — nothing uploaded |
| Read-only tools | List, bounded read, workspace `grep` (binary-safe, workspace-locked) |
| Write, append + edit tools | Refuse without approval; show a unified **diff preview**; append without rewriting the whole file; loud failure on absent patterns |
| Shell tool | Off by default; opt-in env/config only |
| Session store | Local JSONL in `.autobuild/sessions/` (your workspace, your disk) |
| Session traces | `autobuild traces` / `/traces`: export the transcript as JSONL (bounded, refused by name when blocked/oversized) |
| Verification gate | `--verify <cmd>`: finish only when the command passes after changes |
| Episodic memory | `--lessons <path>`: run outcomes injected + appended; `NOTES.md` progress notes resume across sessions |
| Plan-first output | Numbered steps, diff, then a one-line summary — audit-friendly |
| Providers | Offline deterministic mock by default; `HttpProvider` with `--features http` |
| Events + live surfaces | Typed event spine (`.autobuild/events.jsonl`, `progress_ui`, `timeline` diffs/activity) feeds the terminal + web UI; `/deep` research prompt + parallel `spawn_swarm` workers |
| Extra tools | `apply_patch`, `git`, `browser`, `web_search`/`web_fetch` (when configured), `spawn_swarm`, plus MCP mirrors |
| MCP server | `autobuild mcp-serve` — stdio `initialize` / `ping` / `tools/list` / gated `tools/call` |
| `doctor` / `init` | Health check (incl. progress-notes state); per-project config + `NOTES.md` scaffold |

## Architecture

```
main.rs (thin) ─► cli ─► config ─► session/--tui ─► agent ─► provider (mock|http)
                                                └─► tools ─► sandbox · diff
mcp-serve (stdio JSON-RPC) · session_store (local JSONL) · theme (brand)
```

Lib+bin crate: 12 modules in `autobuild_lib`, thin binary shell.
Full map, invariants and build matrix: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).
Frontier audit, competitor judgement & phased build plan (UI rebuild, swarm,
deep research, events spine): [`docs/FRONTIER_PLAN.md`](docs/FRONTIER_PLAN.md) ·
exact UI spec + prototype: [`docs/UI_SPEC.md`](docs/UI_SPEC.md) ·
[`docs/ui/frontier.html`](docs/ui/frontier.html) · Codex-clone recon ledger
(observed/inferred/unknown, tokens, geometry, additive `/api/*` contract,
explicit brand deviations): [`docs/CODEX_CLONE_SPEC.md`](docs/CODEX_CLONE_SPEC.md). The architecture doc above
predates the P0 cognition modules (`contract`, `planner`, `events`, `swarm`,
`progress_ui`); FRONTIER_PLAN.md §1/§3 is the current map.

## Brand

Automata steel-gray on near-black (`#0c0e10` → `#eceef1`), one red antenna
light (`#c43b3b`), and our own smiling gear-robot with a `</>` brow.
Full system: [`BRAND.md`](BRAND.md) · tokens: [`branding/tokens.json`](branding/tokens.json) ·
marks: [`assets/logo.svg`](assets/logo.svg), [`assets/icon.svg`](assets/icon.svg).

## Roadmap

- **v0.2** ✅ hosted-provider feature build, diff/grep/edit tools, `--tui` frames, session store, MCP discovery + gated tool execution
- **v0.3** ✅ This codebase: verification gate, episodic lessons, progress-notes resume, benchmark harness (see CHANGELOG.md)
- **v0.4** Per-command shell approvals, session resume picker, repo map
- **v0.5** Sub-agent delegation, plugins

## Rebrand skill

The method that produced this repo — licence check, functional recon,
clean-room rewrite in a fresh folder with fresh history, brand sweep — is
packaged as a reusable agent skill:
[`skills/rebrand-rewrite/SKILL.md`](skills/rebrand-rewrite/SKILL.md).
Point it at any GitHub project: it rebuilds the *function* as your own
product instead of renaming someone else's code.

## Licence

Apache-2.0 — see [`LICENSE`](LICENSE) and [`NOTICE`](NOTICE).
