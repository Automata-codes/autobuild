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

External MCP servers (operator config only — repo config can never spawn a
process): add `mcp_server=<name>=<command> [args...]` lines to
`~/.autocodes/config` (repeatable) or set `AUTOBUILD_MCP_SERVERS` to
semicolon-separated specs. Their tools appear to the model as
`mcp__<name>__<tool>` and always require approval (live prompt, `--yes`,
`allow_tools`, or an always-this-session grant); `deny_tools` can block them.

## What it does today (v0.3 codebase)

| Capability | Behaviour |
| --- | --- |
| Interactive + TUI | Automata splash, `autobuild ›` prompt, `--tui` boxed frames & status bar |
| `/clear` | Removes the conversation from memory **and** disk — nothing uploaded |
| Read-only tools | List, bounded read, workspace `grep` (binary-safe, workspace-locked) |
| Write, append + edit tools | Refuse without approval; show a unified **diff preview**; append without rewriting the whole file; loud failure on absent patterns |
| Shell tool | Off by default; opt-in env/config only. `--sandbox-shell` / `sandbox_shell=true` / `AUTOBUILD_SANDBOX_SHELL=1` runs it under bubblewrap (Linux): workspace writable, rest of the filesystem read-only, `/tmp` ephemeral — and refuses outright when `bwrap` is missing instead of falling back unsandboxed (operator config only; repo config cannot enable or disable it) |
| Session store | Local JSONL in `.autobuild/sessions/` (your workspace, your disk) |
| Session traces | `autobuild traces` / `/traces`: export the transcript as JSONL (bounded, refused by name when blocked/oversized) |
| Verification gate | `--verify <cmd>`: finish only when the command passes after changes |
| Episodic memory | `--lessons <path>`: run outcomes injected + appended; `NOTES.md` progress notes resume across sessions |
| Plan-first output | Numbered steps, diff, then a one-line summary — audit-friendly |
| Providers | Offline deterministic mock by default; `HttpProvider` with `--features http` |
| MCP server | `autobuild mcp-serve` — stdio `initialize` / `ping` / `tools/list` / gated `tools/call` |
| MCP client | Connects operator-configured external MCP servers (`mcp_server=name=command args`); their tools are approval-gated and exposed as `mcp__<server>__<tool>` |
| Subagents | `spawn_subagent` runs a bounded nested agent (same provider, own context, <=10 turns, depth 1) on one self-contained task and returns its report; it runs unapproved internally (config policy only), is not counted in parent token accounting, and is loop-only (not exposed over MCP) |
| `doctor` / `init` | Health check (incl. progress-notes state); per-project config + `NOTES.md` scaffold |

## Architecture

```
main.rs (thin) ─► cli ─► config ─► session/--tui ─► agent ─► provider (mock|http)
                                                └─► tools ─► sandbox · diff
mcp-serve (stdio JSON-RPC) · mcp-client (external servers) · session_store (local JSONL) · theme (brand)
```

Lib+bin crate: 14 modules in `autobuild_lib`, thin binary shell.
Full map, invariants and build matrix: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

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
