# Autobuild UI — exact rebuild spec

Prototype you can open: [`ui/frontier.html`](ui/frontier.html) (single file, no deps).
Renderer being built to match: `src/progress_ui.rs` (terminal) — same data, same states.

## Design principles (judged, not decorative)

1. **Evidence before claims.** A green ✓ always means a recorded check
   (test run, verify gate, citation ground-check). Unrun checks say
   "not run" — the UI never invents a pass.
2. **One stream, every surface.** Terminal, web and traces render the
   same `events::Event` stream (RFC 0002). What you see live is what
   `/traces` exports.
3. **Quantified elision.** Nothing silently truncates: `…(+N)`, "+N more".
4. **Steel-gray restraint.** Automata tokens (`branding/tokens.json`):
   bg `#0c0e10`, card `#181b1f`, border `#262a30`, text `#eceef1`,
   dim `#9ba1ab`, ok `#46a866`, warn `#d0a92b`, err `#cf4a43`,
   antenna-red `#c43b3b` reserved for alerts/attention only.
   Colour = meaning (state), never decoration.
5. **Keyboard-first, mouse-optional.** Every action reachable by keys;
   web adds click/touch equivalents. `?` opens the shortcut sheet anywhere.

## Layout — terminal (full-screen target, ≥80 cols)

```
┌ AUTOBUILD ────────────────────────────────────── http · zenkry/default ─┐
│ ⚙ goal: fix login token expiry        turn 3/50 · wall 3m05s · $0.0000  │
├──────────────────────────────────────────────────────────────────────────┤
│ PLAN                                        │ LIVE                        │
│  ✓ read src/auth.rs                         │  ▶ edit_file src/auth.rs    │
│  ▶ edit token check            (running)    │    ┌ diff ────────────────┐ │
│  ○ run cargo test                           │    │ -exp = now()           │ │
│  ○ /deep-cite any changed refs              │    │ +exp = now() + 3600    │ │
│                                             │    └────────────────────────┘ │
│ WORKERS (swarm)                             │  budget █░░░░░ 3/50         │
│  ✓ w1 explore  auth refs (2)                │  tok 504.3k↑ 3.6k↓        │
│  ▶ w2 implement trial auth-fix             │                             │
├──────────────────────────────────────────────────────────────────────────┤
│ verify: ○ not run yet — finish is blocked until `cargo test` is green   │
│ › type a task…  [/] commands  [?] help  [ctrl+c] interrupt  [enter] run │
└ turns 8 · tok 150+15 $0.3500 · shell: sandboxed · workspace: autocodes ┘
```

States must exist for: idle / contracting (criteria checklist) /
thinking (streamed model text, collapsible) / tool-running (spinner +
elapsed per tool) / awaiting-approval (diff + `y/n/a`) / verifying /
escalated (named blocker + options) / done (summary + evidence list).
Narrow (<80): single column — goal, live, plan, composer (workers fold).

## Layout — web (replaces ttyd at autobuild.zenkry.co.zw)

```
┌────────────────────────────────────────────────────────────────────────┐
│ ⚙ AUTOBUILD   session: fix-login ▾    ● live   model ▾   ⌘K  [?]      │
├──────────────────────────────┬─────────────────────────────────────────┤
│ THREAD (streaming)           │ INSPECTOR                               │
│  you: fix login…             │  Plan ✓✓▶○○  (checklist, live)          │
│  agent: ▶ edit_file auth.rs  │  Evidence: verify ○ · critic ○ · diff 2f │
│  [diff card: auth.rs +14/-3] │  Workers: w1 ✓ · w2 ▶ (open artifact)   │
│  agent: running cargo test…  │  Budget: turns bar · tok · cost · wall  │
│ composer ─────────────────── │  Sources (research): [1]… [2]… grounded │
└──────────────────────────────┴─────────────────────────────────────────┘
 status: shell tier • sandbox • workspace • SHA • /traces export button
```

- **Mobile:** inspector becomes bottom tabs (Thread / Plan / Evidence /
  Workers); composer pinned; diffs horizontally scrollable, never clipped silently.
- **Approval cards** inline in thread: diff, risk class, `Accept / Reject / Always`.
- **Sessions:** picker + resume; `/clear` button semantics = wipe memory+disk (label says so).
- **Auth:** per-user signed token (replaces shared Basic). Public demo
  mode (if ever) = read-only replay of a recorded trace, shell tier = none.
- **Shell tier is always visible** in the status bar: `off | sandboxed | full`.
  The current launcher force-disables shell — the UI must say so, not fail silently.

## Component inventory (build once, render everywhere)

| Component | Data source | Key states |
|---|---|---|
| GoalBar | TaskContract subject | drafting / confirmed / amended |
| CriteriaList | contract criteria | checkable ✓ / escalate |
| PlanChecklist | planner steps + events | ✓ ▶ ○ ✗ ⊘ |
| LiveToolCard | tool_started/completed | running+elapsed / ok / error+retry |
| DiffCard | diff preview | hunk accept/reject, risk badge |
| WorkerPane | swarm contracts/artifacts | queued/running/done/failed, artifact link |
| BudgetBar | budget events | turns/tokens/cost/wall, warn at 80% |
| EvidencePanel | verify/critic/citations | green ○→✓, stale-on-edit badge |
| SourceList | /deep citations | grounded ✓ / ungrounded ⚠ |
| Composer | user input | slash-command palette, attach |
| StatusBar | session/config/git SHA | provider·model·tier·workspace |

## Interaction spec

- Keys: `Enter` run · `Ctrl+C` interrupt (turn→cancelled, resumable) ·
  `?` shortcuts · `/` command palette · `y/n/a` approval · `Tab` pane focus (TUI).
- Streaming: model deltas + tool output append live; tool cards collapse
  to one line on completion (expandable). No turn-end dumps.
- Interrupt/resume: checkpoint after every turn; Esc/Ctrl+C never loses state.
- A11y: `NO_COLOR` respected (existing), reduced-motion disables spinner,
  focus rings visible, status text never colour-only (glyph + word).

## Migration (no big-bang)

1. Terminal: `progress_ui` panel in today's frame (landed) → events-fed
   panel (P1) → full-screen ratatui (P2).
2. Web: ship `docs/ui/frontier.html` look as the ttyd index skin (P2a,
   cosmetic) → real app on event stream (P2b) → ttyd demoted to dev-only.
3. Every step: existing piped-output pins must stay green; UI changes are
   TTY/web-surface only.


## Codex-clone update (2026-12-23)

The frontier sketch above was realized as a Codex-inspired clone with
Autobuild branding. Authoritative implementation contract (observed
tokens/geometry, web API, deviations, and verification evidence):
[`CODEX_CLONE_SPEC.md`](CODEX_CLONE_SPEC.md).

- Runtime TUI: `autobuild --fullscreen` (`src/fullscreen.rs`); web:
  `autobuild web` (`src/webui.rs` + `assets/webui.html`); shared diff/
  activity/evidence spine: `src/timeline.rs` fed by `src/events.rs`.
- Web palette uses light lavender rail/sidebar + white thread with
  `#6f62cd` accent, Codex-like green/red diff fills and review cards;
  terminal uses sampled 256-color palette (`75/244/223/151`, prompt bg
  `238`, RGB diff backgrounds `33;58;43` / `74;34;29`).
- Both surfaces are live: terminal streams via the observer seam; web
  polls `/api/state` every 500 ms while running and renders real tools/
  diffs/verify evidence only. No fake assistant text or invented stats.
- Branding intentionally differs from OpenAI Codex (original `>_` /
  braille mark, Autobuild copy, `Cloud` disabled because local-only).
