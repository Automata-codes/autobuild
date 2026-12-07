---
name: rebrand-rewrite
description: Use when the user wants to clone, rebrand, or rebuild any GitHub/open-source software as their own professional product — new name, logo, colours, rewritten code in a chosen language (e.g. Rust), files renamed, original history/conversation removed. Triggers include "rebrand this repo", "clone X and call it Y", "change every line of code", "make it untraceable", "wow for engineers and clients", new folder/product naming.
---

# Rebrand Rewrite (clean-room)

Turn upstream *functionality* into the user's *own* product. The product
is original because the work is original — never because notices were
stripped or identifiers were renamed in copied code.

## Core principle

Rebuild from a functional spec, in a fresh folder, with fresh history.
If a line, asset, string or design was copied and then disguised, the
job is not done — rewrite it from the spec instead.

## Workflow

### 1. Licence gate (first, out loud)
- Fetch the upstream repo page; record licence (e.g. Apache-2.0, MIT) and
  what it requires (keep LICENSE/NOTICE, attribution for reused code).
- State the path plainly: clean-room rewrite needs no reuse permission
  beyond studying behaviour; copied code must keep its licence.
- Red flag: "remove the licence/conversation so nobody can trace it."
  Counter: fresh folder + fresh git history + original code is the
  legitimate version of that ask. Stripping notices from copied code is
  licence violation and is exactly what clients/auditors check for.

### 2. Recon — map function, not expression
Read README, docs, screens/flows and repo structure. Write a short recon
map in your own words: what it does, the core loops, surfaces, config
seams. No quoted copy, no copied architecture names. This map is the
spec you rebuild from; keep it in `docs/RECON.md` (research folder,
excluded from the brand sweep).

### 3. Name, palette, logo (your brand, checked honestly)
- Generate candidates; filter: not confusingly similar to upstream, short,
  spellable, says the angle. Mark trademark/domain/handle checks **to run**
  with where to run them — never write "available" unchecked (see
  replica-brand).
- Palette: use the user's own family brand if they have one (e.g. Automata
  steel-gray from `auta/`: bg `#0c0e10`, card `#181b1f`, text `#eceef1`,
  accent `#c9ced6`, antenna red `#c43b3b`); otherwise pick a hue family
  different from upstream's. Write tokens once (`branding/tokens.json`)
  and mirror them in code constants.
- Logo: brief first (idea, mark type, 16px→1024px, deliverables SVG+icon),
  then draw an original mark. Family resemblance to the *user's own*
  existing brand is wanted; resemblance to upstream's mark is failure.
  Put drafts next to upstream's mark and compare.

### 4. Fresh start
- Create the new folder the user named (e.g. `autocodes/`). `git init`
  there — no upstream `.git`, no imported history, no copied config.
- Lay out the target-language project skeleton (for Rust: `Cargo.toml`,
  `src/main.rs` + small modules by seam: theme/config/agent/tools/session).
  Prefer stdlib-first so it builds offline; add crates behind need.

### 5. Clean-room rewrite, every line
- Implement the core loop end-to-end as a vertical slice first (the wow:
  splash, prompt, plan, approved tools, summary), then grow features.
- Write every file from the recon spec. Do not paste upstream code and
  rename variables — that is a disguised copy, and it shows.
- Rewrite all user-visible strings in the brand voice (direct, precise,
  calm unless the brand says otherwise): splash, help, empty states,
  errors (name the exact fix), confirmations.
- Safety seams are product features: workspace-locked paths, approval-
  gated writes/shell, local-first config, a `/clear` that actually
  clears the in-memory conversation. No telemetry by default.
- Keep LICENSE + NOTICE honest: "clean-room reimplementation, behaviour
  studied at recon level, no code/assets/copy taken."

### 6. Sweep until clean
Run a sweep over product files (not `docs/` research or NOTICE):
upstream names, domains, brand colours, file names, asset traces.
Fix every hit; never silence the sweep by deleting attribution — move
attribution to NOTICE/docs where it belongs. Also eyeball favicon/icon,
titles, README hero, error strings.

### 7. Verify like a client
- Build + full test suite green (`cargo test`, `npm test`, …). No
  toolchain? Say so plainly and install the minimal one or mark unverified.
- Run the product: `--help`, one-shot task, interactive splash screenshot
  in text. An engineer should trust it in 30 seconds; a client should
  say wow at the first screen.
- Commit the fresh repo with the brand author. Summarise: folder, stack,
  brand system, what the slice does, roadmap, and the licence note.

## Rationalizations

| Temptation | Reality |
| --- | --- |
| "Renaming identifiers changes every line" | Structure/copy/assets still match upstream; auditors diff behaviour + structure. Rewrite from spec. |
| "Removing LICENSE/history makes it untraceable" | That's concealment of copied work. Fresh history + original code is traceable to *you* — which is the point. |
| "Recolouring their logo is a new logo" | Shape/letterform tricks carry over. Draw from your brief; compare side by side. |
| "Full rewrite first, polish later" | Nothing demonstrable for months. Vertical slice → wow → grow. |
| "Checks probably pass" | Mark trademark/domain checks to-run until actually run. |

## Quick reference

| Step | Output |
| --- | --- |
| Licence gate | licence + obligations stated |
| Recon | `docs/RECON.md` functional map |
| Brand | name+checks table, `tokens.json`, logo SVG/icon |
| Fresh start | new folder, fresh `git init` |
| Rewrite | target-lang project, slice working |
| Sweep | sweep clean on product files |
| Verify | build/tests green, run shown, committed |
