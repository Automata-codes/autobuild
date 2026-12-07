# Recon — upstream terminal agent (behaviour only, no copy)

Studied from the public repo page/README/structure of
`github.com/openai/codex` (Apache-2.0, "lightweight coding agent that runs
in your terminal"). Nothing below is quoted code or copy; it is a
functional map written for a clean-room rebuild.

## What it is
- A local terminal coding agent: install a binary, run it in a repo,
  describe a task in natural language.
- Core in Rust (`codex-rs`), with a TS CLI wrapper and SDKs around it;
  Bazel/pnpm tooling. Scale: 14k+ commits, many crates (TUI, app-server,
  exec/sandbox, MCP, model providers, login).

## Flows worth rebuilding (in our own shape)
1. **First run:** splash → auth/provider choice → trust/approval setup →
   first prompt in the workspace.
2. **Task loop:** prompt → visible plan → tool calls (read/edit/shell)
   with approval gates → diff/summary the user can audit.
3. **Session:** multi-turn conversation, slash commands for model/theme/
   status, resume/clear, local config file + env overrides.
4. **Surfaces:** terminal TUI first; IDE/desktop/cloud are separate
   products on the same core — our roadmap mirrors that staging.

## What we deliberately do not mirror
Upstream names, splash art, copy, config keys, or crate layout. Autobuild
uses its own: binary `autobuild`, folder `autocodes`, `~/.autocodes/config`,
`.autobuild/config`, `AUTOBUILD_*` env vars, Automata palette and mark.

## Lesson for the slice
The wow is not feature count. It is the loop feeling instant, legible and
safe: plan shown before action, writes approved, shell opt-in, summary
auditable. v0.1 proves exactly that loop.
