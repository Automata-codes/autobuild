<p align="center">
  <img src="assets/logo.svg" width="120" alt="Autobuild gear-robot logo">
</p>

<h1 align="center">Autobuild</h1>
<p align="center"><b>Automata's professional coding agent for the terminal.</b><br>
Plan → approved tools → summary. Local-first, no telemetry, Rust throughout.</p>

<p align="center">
  <code>Rust</code> · <code>offline by default</code> · <code>Apache-2.0</code> · <code>v0.1.0</code>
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
./target/release/autobuild     # splash + interactive session
./target/release/autobuild "list files"
./target/release/autobuild "read Cargo.toml"
./target/release/autobuild "write notes.txt: ship it" --yes
AUTOBUILD_ALLOW_SHELL=1 ./target/release/autobuild "run cargo test"
cargo test                     # theme, config, path-safety, agent tests
```

Config: `~/.autocodes/config`, then `./.autobuild/config` (run `autobuild init`),
then environment (`AUTOBUILD_MODEL`, `AUTOBUILD_PROVIDER`,
`AUTOBUILD_ALLOW_SHELL`, `AUTOBUILD_API_KEY`). Keys are read from the
environment at call time and never written to disk by Autobuild.

## What it does today (v0.1 vertical slice)

| Capability | Behaviour |
| --- | --- |
| Interactive session | Automata splash, `autobuild ›` prompt, slash commands |
| `/clear` | Removes the conversation from memory — nothing uploaded, ever |
| Read-only tools | List workspace, read a file (bounded, workspace-locked) |
| Write tool | Refuses without approval; `--yes` records it in the transcript |
| Shell tool | Off by default; opt-in env/config only |
| Plan-first output | Numbered steps, then a one-line summary — audit-friendly |
| Offline provider | Deterministic local provider; demo-ready with no key |
| `doctor` / `init` | Health check and per-project config in one command |

## Architecture

```
prompt ──► agent.rs (plan) ──► tools.rs ──► summary
                 ▲                 │
            config.rs        workspace-locked, approval-gated
                 ▲
            theme.rs  (Automata gray system · src/theme.rs · branding/tokens.json)
session.rs = splash + REPL + /clear · main.rs = CLI surface
```

The `Provider` seam in `agent.rs` is where a hosted model plugs in
(v0.2): the tool, approval and transcript layers above it do not change.

## Brand

Automata steel-gray on near-black (`#0c0e10` → `#eceef1`), one red antenna
light (`#c43b3b`), and our own smiling gear-robot with a `</>` brow.
Full system: [`BRAND.md`](BRAND.md) · tokens: [`branding/tokens.json`](branding/tokens.json) ·
marks: [`assets/logo.svg`](assets/logo.svg), [`assets/icon.svg`](assets/icon.svg).

## Roadmap

- **v0.2** Hosted-model provider (HTTPS, streamed tokens), model picker
- **v0.3** Full-screen TUI (diff view, tool cards, approval prompts)
- **v0.4** Sandboxed shell + per-command approvals, session resume
- **v0.5** MCP tools, repo map, sub-agent delegation

## Rebrand skill

The method that produced this repo — licence check, functional recon,
clean-room rewrite in a fresh folder with fresh history, brand sweep — is
packaged as a reusable agent skill:
[`skills/rebrand-rewrite/SKILL.md`](skills/rebrand-rewrite/SKILL.md).
Point it at any GitHub project: it rebuilds the *function* as your own
product instead of renaming someone else's code.

## Licence

Apache-2.0 — see [`LICENSE`](LICENSE) and [`NOTICE`](NOTICE).
