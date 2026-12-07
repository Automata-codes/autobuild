# Autobuild — design (short doc, approved by the /goal brief)

## Intent
A pro-feel terminal coding agent under the client's own Automata brand:
engineers see a trustworthy tool, clients see a product, not a rename.

## Approaches considered
1. **Fork + find-replace rename.** Fast, but every line, asset and string
   stays upstream's; a rename is traceable in minutes and any client who
   checks finds it. Rejected — it also fails the brief's real goal
   ("say wow"), because polish cannot cover borrowed bones.
2. **Clean-room Rust rebuild, vertical slice first (chosen).** Study the
   upstream product's *behaviour* (docs, screens, flows), then write fresh
   Rust in a fresh folder (`autocodes/`) with fresh history, original
   Automata branding, and stdlib-only v0.1 so it builds anywhere. Ship the
   core loop end-to-end (prompt → plan → approved tools → summary), then
   grow provider/TUI/sandbox behind the same seams.
3. **Rewrite every upstream feature at once.** The upstream repo is huge
   (Rust core + TS CLI + SDKs, ~14k commits). Rebuilding all of it before
   anything runs means months with nothing demonstrable. Rejected as the
   *first* step; it becomes the roadmap.

## Decisions (builder's calls, stated plainly)
- Language: Rust, stdlib-only for v0.1 (no crates.io fetch to build/CI).
- Brand: Automata gray system from `auta` (`#0c0e10/#181b1f/#eceef1/#c9ced6`,
  antenna red `#c43b3b`); original 10-tooth gear-robot with `</>` brow.
- Safety seams from day one: workspace-locked paths, approval-gated writes,
  shell off by default, local-first config, `/clear` wipes memory.
- Provenance: keep Apache-2.0 LICENSE + honest NOTICE. Originality comes
  from actually writing new code/copy/art — never from stripping notices.

## Non-goals for v0.1
Hosted-model streaming, full-screen TUI, IDE/app surfaces, cloud sessions.
Each lands as a slice behind the `Provider`/session seams.
