# Autobuild — Frontier Audit & Build Plan

**Judged 2026-12-19 from evidence in this repo + the live deployment. No guessing:
every claim below cites a file, a command, or a measurement you can re-run.**

Companion spec (exact UI): [`UI_SPEC.md`](UI_SPEC.md) · Prototype: [`ui/frontier.html`](ui/frontier.html)

---

## 0. Verdict in one paragraph

Autobuild is a **real agent core trapped in a toy presentation**. The loop,
tools, sandbox, policy, verification gate and benchmark harness are genuine
and — on the one head-to-head measurement that exists — at **parity with
Codex using the same model** (52/160 vs 51/160 shared SWE-bench-Lite-subset
instances, Wilson CIs overlapping; 3.9× fewer reported tokens, 1.5× slower
wall-clock). But the thing a human actually sees — the ttyd web page at
`autobuild.zenkry.co.zw` — is an xterm.js terminal emulator wrapping a
hardcoded 72-column ASCII box, with no streaming, no diff view, no plan
checklist, and shell disabled by the launcher. The frontier modules that
would fix this (`events`, `contract`, `planner`, `swarm`) exist on disk but
are **unwired or prompt-only**. The gap to frontier agents is not mostly
model quality; it is (1) UI/observability, (2) wiring the cognition stack
that is already written, (3) real swarm/deep-research execution, and
(4) deployment & release discipline. All four are buildable in phases with
the benchmark harness as the judge. That is the plan in §6.

---

## 1. What exists — verified inventory

### 1.1 Live deployment (`http://autobuild.zenkry.co.zw/`)

| Fact | Evidence |
|---|---|
| Public URL returns `401`, `www-authenticate: Basic realm="ttyd"`, Cloudflare edge | `curl -sI http://autobuild.zenkry.co.zw/` |
| The "web UI" is **ttyd** serving a terminal, not a web app | `ps`: `ttyd -i 127.0.0.1 -p 7681 -W -m 2 -I ttyd-index.html … ~/.local/bin/autobuild --tui`; `Server: cloudflare` |
| Launcher: `/home/administrator/autobuild-demo/run-tui.sh` — loads `~/.config/autobuild-tui/provider.env`, **forces `AUTOBUILD_ALLOW_SHELL=0`**, `COLORTERM=truecolor`, fontSize 15, scrollback 100000 | read the script |
| Deployed binary is **not this repo's build**: `~/.local/bin/autobuild` (Dec 17, md5 `1935daca…`) vs `target/release/autobuild` (Dec 15, md5 `faff479f…`); deployed `doctor` reports `tools=19`, repo `tool_definitions()` = 8 tools with a test pinning `tools=8` (`src/session.rs` doctor test) | `md5sum`, `autobuild doctor`, `grep ToolDef src/provider.rs` |
| DNS: Cloudflare anycast (172.67.195.75 / 104.21.92.153) | `getent hosts` |

**Consequence:** every UI/UX judgement about "the website" is a judgement
about ttyd + `src/tui.rs`, and every fix must go through a deploy step that
currently does not exist (no version stamp ties the live binary to a commit).

### 1.2 Codebase (`/home/administrator/autocodes` → `github.com/Automata-codes/autobuild`)

- **Scale:** 31 files in `src/`, **71,570 lines**; tests/ adds ~4.3k.
  Largest: `agent.rs` 23,326 · `tools.rs` 11,663 · `mcp.rs` 5,318 ·
  `provider.rs` 4,936 · `session.rs` 4,820. Inline `#[test]` counts:
  agent 349, tools 154, mcp 109, provider 65, session 73. (`wc -l`, grep.)
- **GitHub today:** default branch `hardening-fixes`, 0 stars/forks/issues,
  no description/homepage/releases (API, 2026-12-19). Local `master` HEAD
  may diverge from the pushed branch — check before releasing.
- **Version:** `0.3.0` (`Cargo.toml`, `theme::VERSION`). README/ARCHITECTURE
  still describe "12 modules" / v0.3-era shape; the tree has 31 modules.
  Docs drift is itself a finding (§3).
- **Untracked/orphan work in tree:** `src/swarm.rs` (untracked, and until
  this plan **not declared in `lib.rs` — it did not compile into the crate
  at all**), plus untracked `immortality-sim*/`, extra `benchmarks/tasks/*`.
  Fixed in this change: `pub mod swarm;` + `pub mod progress_ui;` in `lib.rs`.

### 1.3 Capability surface (model-facing)

`provider::tool_definitions()` exposes **8 tools**: `list_files`, `read_file`,
`stat_file`, `write_file`, `append_file`, `edit_file`, `grep`, `run_shell`.
The `registry` adds `apply_patch` (9th) but the provider does not offer it.
Everything else below is library code the model cannot call:

| Exists in `src/` | Model-callable? | Wired into loop? |
|---|---|---|
| `web.rs` guarded fetch (SSRF allowlist, robots, size caps) | ❌ no `web_fetch` tool | library only |
| `browser.rs` headless-Chrome DOM dump | ❌ | library + dogfood test |
| `swarm.rs` contracts, worktree-trial design | ❌ no `spawn_swarm` tool (grep: only prompt text mentions it) | ❌ prompt-only |
| `events.rs` typed `EventKind` bus (27 kinds) | n/a | ❌ **zero uses** in agent/session/main (grep `events::` = 0) |
| `contract.rs` TaskContract + checkable-criteria gate (RFC 0001) | n/a | module + tests; finish-check integration partial |
| `planner.rs` stuck-classifier, critic, branch tracker | n/a | module + tests |
| `checkpoint.rs`, `budget.rs`, `policy.rs`, `vault.rs`, `verify.rs`, `git.rs`, `context.rs`, `sandbox_exec.rs`, `mcp_client.rs` | n/a | modules with tests (P0 commit `837da0f` "Engineering Plan v1.0 P0") |
| MCP server (`mcp-serve`, stdio JSON-RPC) + MCP client | server yes | yes |
| `progress_ui.rs` (**new, this change**) | n/a | wired into `--tui` post-turn panel + live `◆` lines |

**The honest one-liner:** autobuild has written most of a frontier stack
and connected roughly half of it. The competitors' lead is integration.

---

## 2. Measured performance — the only scoreboard that matters

From `docs/OFFICIAL.md` + `benchmarks/results/official.json` (no-Docker
protocol mirroring official semantics; same model `stealth/tinsel-alpha`
for both agents; gold patches never shown):

| Agent | Resolved | Wall time | Reported tokens |
|---|---|---|---|
| Autobuild | **58/176** (95% Wilson 26–40%) | 15,334.5 s | 20.33M |
| Codex (same model) | 58/175 (95% Wilson 27–40%) | 10,244.6 s | 78.84M |
| Shared 160 | **Autobuild 52/160 vs Codex 51/160** | — | — |

Judgement: **parity, not superiority, at this n** (CIs overlap heavily —
the repo's own docs say exactly this). Two real edges: token efficiency
(3.9× fewer) and cost ($0 recorded vs $0 — same free model, so cost parity
is uninformative). One real deficit: **1.5× slower wall-clock** — turns
burned in exploration loops (the official tails show repeated
`exploration budget exhausted` refusals). Fixing turn economy is worth
more than any UI sugar for the benchmark score; both are in §6.

Inner loop: `benchmarks/` SWE-style tasks (9 canonical + ~20 untracked),
`run_bench.py` with strict checker, ablation (`--max-turns 1`) and mock
baselines, CI gates on the harness. This is genuinely good practice —
keep it as the promotion gate for every phase below.

> ⚠️ `benchmarks/results/latest.json` (3/5, model `stealth/tinsel-alpha`)
> shows `agent_tail` from the **mock** provider — that run did not test
> the real loop. Regenerate it in P0 (§6) or delete it; a stale scoreboard
> that silently used the mock is how teams fool themselves.

---

## 3. Architecture judgement

**Strengths (keep, build on):**
1. **Safety seams from day one** — workspace-locked paths, approval-gated
   writes with diff preview, shell off by default (`AUTOBUILD_ALLOW_SHELL`),
   bubblewrap sandbox tier, secret redaction at persistence (`vault::redact`),
   `/clear` wipes memory *and* disk. Most frontier clones still get this wrong.
2. **Stdlib-first Rust, lib+bin, pure-function cores** (`cli::parse_args`,
   `tui::frame`, `progress_ui`) — unit-testable without a TTY; 880+ lib tests.
3. **Verification gate** (`--verify`, enforced finish) and **TaskContract**
   checkability rule (RFC 0001) — the right anti-"model says done" discipline.
4. **Benchmark harness as CI** — measure → fix interface → re-measure.

**Structural debts (fix):**
1. **Monoliths.** `agent.rs` (23k lines, 514 fns) and `tools.rs` (11.6k)
   concentrate loop, context, compaction, undo, lessons, budgets and every
   tool. Any change risks everything; onboarding/review is brutal.
   → Split by seam (§5): `loop/`, `tools/`, `context/` submodules behind
   the existing public APIs, one PR per seam, tests first.
2. **Unwired cognition stack.** `events`, `contract`, `planner`, `swarm`,
   `web`, `browser` are written but orphaned (see table §1.3). Dead code
   that *looks* like a feature is worse than absent code — it lies in docs.
   → Wire or delete, per module, in P1–P3. This plan wires `events`→UI,
   `swarm`→tool, `web`→tool.
3. **Stringly-typed progress.** The loop emits strings (`"tool: …"`,
   `"Plan: …"`); the UI clips them at 160 chars. No structured state →
   no real-time panel, no replay, no eval over traces.
   → `events::Event` becomes the spine (RFC 0002 already specifies it);
   `progress_ui::ProgressState` is the first consumer.
4. **Hardcoded presentation.** `--tui` frame width is literally `72`
   (`src/session.rs`, two call sites); no alternate screen, no raw mode,
   no resize, no streaming deltas, no mouse. On a phone ttyd tab this is a
   postage stamp; on a 4K monitor it's a narrow column.
   → Real terminal width + full-screen TUI phase (§6 P2), web app (P2).
5. **Release skew.** Live binary ≠ repo build; no SHA in `--version`;
   GitHub repo has no description/releases. → P0 release discipline.
6. **Docs drift.** README/ARCHITECTURE describe a 12-module v0.3; tree is
   31 modules. → Update in-graph with each phase; this file supersedes.

**Scorecard (current, evidence-based; 10 = frontier best-in-class):**

| Dimension | Score | Basis |
|---|---|---|
| Agent loop correctness | 6 | SWE-bench-Lite parity w/ Codex @ same model |
| Turn/token economy | 6 | 3.9× fewer tokens than Codex, but 1.5× slower |
| Safety & sandboxing | 8 | policy, approvals, bwrap, redaction, verify gate |
| Tools (model-facing breadth) | 4 | 8 tools; no web/swarm/patch/LSP/git tools |
| Swarm / deep research | 2 | prompt-only swarm; web fetch not model-callable |
| Memory & context | 6 | lessons, NOTES.md, compaction, checkpoints (partial wiring) |
| UI — terminal | 3 | ASCII box, fixed 72 cols, no stream/repaint |
| UI — web (live) | 2 | ttyd xterm wrapper, shell force-disabled, 401 Basic |
| Observability/eval | 7 | traces, dogfood, official harness — but events unwired |
| Release/ops discipline | 3 | binary skew, orphan modules, stale results |

---

## 4. Competitor judgement

Autobuild column = measured above. Competitor column = public product
surfaces (Claude Code, Codex, Cursor, OpenCode, Aider, SWE-agent/Devin
class) — **re-verify before publishing externally**; only the Codex row
is measured on this machine (`docs/OFFICIAL.md`).

| Capability | Autobuild today | Frontier agents (public surface) | Gap verdict |
|---|---|---|---|
| Plan → tools → verify loop | ✅ + enforced verify gate | ✅ all | parity |
| Streaming tokens/tool output | ❌ turn-end dumps | ✅ live stream | **biggest UI gap** |
| Diff approval UI | text diff preview | rich diff view, accept/reject hunk | big |
| Sub-agents / parallel workers | ❌ prompt-only | ✅ (Claude Code teams, Codex threads) | big |
| Deep research (web search+fetch+citations) | ❌ fetch lib only | ✅ built-in research modes | big |
| Browser/computer use | DOM dump lib only | ✅ screenshots, click/type | medium-big |
| IDE/editor integration | ❌ terminal only | ✅ Cursor/Zed/VS Code, ACP | medium |
| MCP ecosystem | ✅ server + client | ✅ | parity |
| Memory across sessions | ✅ lessons/NOTES/checkpoints | ✅ varying | parity-ish |
| Install/onboarding | cargo build | npm/brew one-liners, signed binaries | medium |
| Benchmark transparency | ✅ published protocol+Wilson CIs | mostly marketing numbers | **autobuild ahead** |
| Offline/local-first | ✅ stdlib default, mock provider | partial | autobuild ahead |

**Where autobuild can genuinely be *better*, not just catch up:**
steel-gray legibility (no rainbow noise), quantified elision everywhere
(`…(+N)` — competitors silently truncate), evidence-required finish
(no "done" without a green check), token economy, and a benchmark harness
whose numbers ship with confidence intervals. The frontier plan keeps
those as identity and closes the integration gaps.

---

## 5. Target architecture (what "frontier" means here, concretely)

```
            ┌──────────────────────── surfaces ────────────────────────┐
            │  TUI (ratatui full-screen) │ Web app (replaces ttyd)     │
            │  CLI one-shot │ MCP server/client │ traces (JSONL)       │
            └──────────────▲───────────────────────────▲───────────────┘
                           │ events::Event (RFC 0002)  │ same stream
   ┌───────────────────────┴───────────────────────────┴───────────────┐
   │  RUNTIME SPINE — events bus is the only cross-layer traffic       │
   │  contract → planner → policy → agent loop → verify → checkpoint   │
   └──────▲──────────────▲──────────────▲──────────────▲───────────────┘
          │              │              │              │
     memory/context   tools (registry)  swarm       research
     lessons·notes·   8 today → +patch, workers     web_search/fetch
     checkpoints·     +git, +lsp, +web, (contracts, browser, deep-
     compaction       +browser, +swarm  worktrees)   research synth
          │              │              │              │
          └──────────────┴── sandbox tiers + policy engine ──────────┘
                     (workspace jail · bubblewrap · approval · budgets)
```

Design rules (non-negotiable, inherited + new):
1. **Events are data.** Every layer emits `Event`; UI, traces and eval
   render the same stream. No new stringly progress.
2. **Finish = evidence.** `TaskContract` criteria + recorded verify +
   critic verdict, or it escalates. (RFC 0001, enforced in UI copy too.)
3. **Workers propose, lead applies.** Swarm implement-workers write
   patches/worktrees; the lead + tests choose. (Already the swarm.rs design.)
4. **Untrusted by default.** Worker reports, web pages, resumed history
   are labelled untrusted data, never instructions.
5. **Budgets everywhere.** Turns, tokens, cost, wall-time, workers —
   shown live in UI, enforced in policy.
6. **Every elision quantified.** `…(+N)` in terminal, "+N more" in web.

### Cybernetic control loop (the "fully autonomous general agent" claim, made precise)

Perceive (context/events) → Contract → Plan → Act (tools/swarm) →
Verify (tests/critic/browser) → Reflect (lessons/checkpoint) → repeat,
with stuck-detection + recovery (`planner::StuckClassifier`) and hard
budget/escalation exits. "Autonomy" = the operator sets goal + budget +
sandbox tier once; the loop runs to evidence or escalates with a named
blocker. That is achievable on this codebase; magic general-purpose
computer-use beyond tools above is **not** claimed until the browser/
desktop tool ships and is benchmarked.

---

## 6. Build plan — phased, each phase gated by measurement

> Rule: a phase is "done" only when its gate command passes and the
> benchmark suite does not regress (existing `run_bench.py --strict` +
> official spot-checks). No phase ships on vibes.

### P0 — Truth & release discipline (days)
- Stamp `--version` with git SHA + build date; deploy = build from a
  named commit, checksum published; live `doctor` must report that SHA.
- Regenerate or delete `benchmarks/results/latest.json` (mock-contaminated).
- GitHub: description, homepage(=live URL), topics, first tagged release
  (`v0.4.0`), branch hygiene (default branch = the one CI builds).
- Wire `pub mod swarm` (done in this change) + `progress_ui` (done).
- **Gate:** `curl` live `doctor` SHA == repo HEAD; `cargo test` green.

### P1 — Wire the spine: events → loop → UI (the keystone)
- Emit `Event` from agent loop (turn/tool/policy/verify/budget) behind
  the existing observer seam; `progress_ui::ProgressState` fed from
  events, not strings. Keep piped output byte-stable (existing pins).
- Real terminal width (ioctl/`COLUMNS` fallback) replacing hardcoded 72.
- `/events` + `/progress` slash surfaces for debugging traces.
- **Gate:** traces JSONL contains every tool call w/ policy decision;
  full test suite green; bench strict pass-rate ≥ baseline.

### P2 — UI rebuild (see UI_SPEC.md for the exact look)
- **Terminal:** full-screen ratatui TUI — live streaming, plan checklist,
  tool cards, diff viewer with hunk accept/reject, budget bar, worker
  pane, keyboard-first (`?` help, `ctrl+c` interrupt, `/` commands).
- **Web:** retire ttyd as the product surface (keep ttyd only as dev
  fallback). New app serves the *event stream* over WS/SSE: same layout,
  richer diffs, session picker, mobile-responsive. Auth = signed token,
  not shared Basic. Shell tier shown explicitly (see UI_SPEC).
- **Gate:** streaming latency <200ms event→paint (manual stopwatch +
  trace timestamps); mobile viewport usable; existing CLI pins untouched.

### P3 — Real swarm + deep research tools
- `spawn_swarm` tool: enforce `swarm.rs` contracts (≤8 workers, path
  leases, artifact files, worktree trials, host-picked winner by tests).
  UI worker pane lights up from `ProgressState.workers`.
- `web_search` + `web_fetch` tools on `web.rs` guardrails; `/deep`
  research mode: parallel fetch → FACT-lite citation check (`path:line`/
  URL grounding) → synthesized brief with sources panel.
- `apply_patch` exposed to model (registry already has it).
- **Gate:** swarm trial beats single-agent on a fixed multi-file task set;
  research briefs pass citation-grounding check; bench no-regression.

### P4 — General-task breadth (cybernetic control)
- Git tool (status/diff/log/worktree ops, policy-gated), LSP diagnostics
  tool (hover/defs/errors), browser tool (screenshot + DOM + act) behind
  sandbox tiers, scheduled/long-running tasks w/ checkpoint resume.
- Memory v2: episodic lessons retrieval-ranked into context (not dumped),
  project map (`autobuild init` → repo map), session resume picker.
- **Gate:** new task classes in `benchmarks/tasks/` (web-research,
  browser-verify, multi-service debug) pass strict; official spot-check.

### P5 — Frontier hardening & publish
- Monolith splits (§3) completed opportunistically per seam.
- Perf: turn-economy work from official tails (exploration-budget
  tuning, context ranking) targeting Codex wall-time parity at
  same-or-better resolve rate — publish Wilson CIs with the claim.
- Signed binaries, package managers, docs site from `docs/`.
- **Gate:** official-subset re-run published (n, CIs, tokens, seconds);
  zero stale results files; CHANGELOG honest.

---

## 7. What was built in this change (P0/P1 first slice, verifiable)

1. **`src/progress_ui.rs`** — structured frontier panel renderer:
   goal, plan checklist (`✓ ▶ ○ ✗ ⊘`), live tool, worker rows, diff stat,
   budget bar, verify evidence — absent state rendered honestly,
   controls stripped, elision quantified. 9 unit tests.
2. **`src/lib.rs`** — `pub mod progress_ui; pub mod swarm;` (swarm was
   orphaned/uncompiled).
3. **`src/session.rs`** — `--tui` post-turn frame now renders the panel
   (was: raw summary dump); live progress in TUI mode uses `◆ tool … · N tools`.
   Piped output unchanged (existing pins green).
4. **`docs/UI_SPEC.md` + `docs/ui/frontier.html`** — exact target UI for
   terminal + web + mobile, with a runnable prototype.

Verify: `cargo test --lib -- progress_ui` (9 passed) and the session/UI
suites (§7 in commit message / PR). Next step is P1 events wiring.

## 8. P1 addendum — events spine + real width (landed, verified)

- **`events` wired into the loop** (`src/agent.rs`): every run emits
  `turn_started → provider_started → tool_requested/tool_completed
  (call_id, outcome) → evidence_recorded (verify pass) →
  task_completed/task_failed` on an in-agent `EventBus`. Provider-error
  summaries emit `task_failed`, never a false completion. Direct-grammar
  turns emit lifecycle events; per-tool events fire in the model loop.
- **Persistence**: session drains events to `.autobuild/events.jsonl`
  (append-only, redacted via `append_jsonl_safe`); one-shot persists
  only under the existing seeded-store rule (fresh workspaces pristine).
  `EventBus::take_events` drains without seq reuse.
- **Panel from events**: `progress_ui::enrich_from_events` derives
  checklist steps/outcomes, live tool, and verify evidence from the
  typed stream (plan-string fallback retained when no tool events).
- **Real terminal width**: `tui::terminal_width()` (ioctl TIOCGWINSZ →
  `$COLUMNS` → 72) replaces both hardcoded `72`s in `session.rs`.
- **Verified**: `cargo test --lib` clean-env **893 passed, 0 failed**;
  scripted-provider test proves requested/completed pairing + panel
  enrichment (`model_loop_tool_calls_emit_requested_and_completed_events`);
  release smoke with `COLUMNS=100` frames at width 100 and writes valid
  JSONL to `.autobuild/events.jsonl`.
- **Remaining P1 polish**: PolicyDecision/Approval events at the gates,
  streaming ProviderDelta, `/events` slash surface. P2 (ratatui + web
  app) unchanged below.

## 9. P3 addendum — spawn_swarm + web tools + /deep (landed, verified)

- **`spawn_swarm` is a real model tool** (11th tool; MCP `autobuild_swarm`
  mirrors it): lead contracts parsed/capped (≤8, role-validated, path
  leases), worker sub-agents run sequentially with tiered model
  (`AUTOBUILD_SWARM_WORKER_MODEL`/`swarm_worker_model`), recursion refused.
  Explore workers run unapproved + mutations rolled back via undo journal;
  FACT-lite `path:line` verification flags bad refs (lease-aware).
  Artifacts + `manifest.jsonl` per run under `.autobuild/swarm/<run>/`.
  **Trial mode**: isolated git worktrees per implement worker; the host
  runs the verify command per worktree and applies only the winner diff
  (raw patch, git-apply stderr surfaced on failure); worktrees cleaned.
- **`web_search` / `web_fetch` tools** on the guarded `web.rs` client
  (SSRF/allowlist/robots): DDG-HTML search with defensive parsing
  (uddg unwrap, quantified degradation, nothing invented), readable-text
  fetch. Default-deny: no `web_allowlist`/`AUTOBUILD_WEB_ALLOWLIST` → refuses.
- **`/deep` + `/swarm` procedure prompts** wired at turn entry;
  `web::ungrounded_citations` implements the citation-grounding check.
- **Verified**: `cargo test --lib` clean-env **898 passed** (+ http-feature
  schema guard); scripted-provider tests prove trial winner selection
  (w0 verify-fail vs w1 verify-pass, only w1 applied), explore rollback +
  bad-ref flagging, contract caps, allowlist refusal. **Live transport
  proof via MCP**: real DDG search returned ranked rust-lang.org results;
  real fetch of rust-lang.org returned 200 readable text.
  **Blocked live-model bench**: Zenkry pool returns 503 `no_healthy_keys`
  and the OpenRouter key on this machine is expired — refresh either key
  to run `benchmarks/run_bench.py --strict` and the `/deep` model smoke.
  Harness itself verified intact (123 unittest tests OK; mock bench
  executes and correctly fails its checker).

## 10. P2 addendum — full-screen TUI + web app (landed, verified)

- **`--fullscreen`**: alternate-screen streaming TUI (`src/fullscreen.rs`).
  Pure renderer `render_full` (exact height×width frames; priority
  shrinkage keeps evidence/budget/composer/footer, elides plan/summary
  with quantified markers) + unix raw-mode runtime (libc termios/poll):
  composer input, per-tool live re-renders via the observer seam,
  inline approval prompt (`y/n/a`), `/clear`/`/help`/`/exit`, Esc exits
  and restores the terminal (Drop guard). Legacy `--tui` framed mode
  untouched (piped pins green). Refuses honestly off-TTY.
- **`autobuild web`** (`src/webui.rs`, stdlib HTTP): embedded app
  (`assets/webui.html`) polling `/api/state` every 2s — thread, plan
  checklist, evidence, budget, event tail, all from the same
  `ProgressState`/event stream as the terminal. `POST /api/prompt`
  runs one seeded turn with events persisted. Loopback bind by
  default; non-loopback requires `AUTOBUILD_WEB_TOKEN`. This is the
  ttyd replacement: point the tunnel at the web port
  (`scripts/run-webui.sh`); ttyd remains only as a dev fallback.
- **Verified**: `cargo test --lib` clean-env **906 passed**; PTY smoke
  (100×30) — alt-screen enter/exit, goal, plan steps, honest
  `verify: not run`, composer, footer all rendered live; web smoke —
  `GET /` 200 app page, `POST /api/prompt` mock turn with steps +
  `turn_started`/`task_completed` events in state JSON.
- **Still blocked on credentials**: Zenkry key pool still 503
  `no_healthy_keys` (rechecked 2026-12-21) and OpenRouter key expired,
  so `run_bench.py --strict` + live-model `/deep` smoke remain
  pending a refreshed key — harness verified intact (previous turn).

## 11. Advance addendum — parallel swarm, git/browser/patch tools, repo map (built; compile + live smoke only, suites skipped per operator instruction)

- **Parallel swarm**: workers now run concurrently in scoped threads
  (each creates/owns its provider+Agent inside its thread; worktree
  prep stays sequential). Trial test factory keys scripts by worktree
  path so best-of-N remains deterministic.
- **New model tools (14 total + MCP mirrors)**:
  `apply_patch` (atomic multi-file, registry engine, approval-gated),
  `git` (status/diff/log/branches/worktrees read-only;
  add_worktree/create_branch approval-gated), `browser`
  (headless-Chrome load → readable text, screenshot into workspace;
  URL guard + allowlist). Loop mutation classification covers all three.
- **Environment**: `autobuild init` now generates
  `.autobuild/repo-map.md` (`context::repo_map`: depth-2 layout,
  language mix, read-first manifests); `doctor` surfaces
  `repo-map: … (N bytes)` when present.
- **UI polish**: fullscreen re-renders on poll timeout (live elapsed
  tick); web event list shows tool chips (`tool · outcome`).
- **Verified this turn (no test suites run, per instruction)**:
  `cargo check --all-targets` clean; release build; live smokes —
  `init` wrote a correct repo-map for a fixture workspace, `doctor`
  shows the segment, MCP `autobuild_git status` works in this repo
  (and refuses honestly outside one), MCP `autobuild_browser load`
  fetched example.com through real headless Chrome.
  ⚠️ Full `cargo test` was **not** run this turn — run it before
  release (last full run: 906 passed, pre-advance).


## 12. Codex clone addendum — web app + full-screen TUI (landed, verified 2026-12-23)

Recovered Codex 0.179.0 UI geometry/tokens from official screenshots,
docs and local CLI PTY captures (reference only; see
`docs/CODEX_CLONE_SPEC.md` for observed/inferred/unknown ledger) and
implemented fresh in Autobuild:

- **Shared timeline** (`src/timeline.rs`): real before/after diffs from
  workspace bytes, bounded previews, aggregate per-path edits, event →
  activity reconstruction, evidence extraction, human labels.
- **Agent seams** (`src/agent.rs`): `RunObserver` tool hook + cooperative
  interrupt (cancellation at loop/tool boundaries, undo frame for partial
  mutations), `brief`/`outcome`/`edits_json` on tool events, `/deep` and
  `/swarm` prefixes handled inside `run_with_observer`.
- **Full-screen TUI** (`src/fullscreen.rs`, `autobuild --fullscreen`):
  Codex-style alternate-screen UI with braille mark, tinted prompt, live
  plan/working, tool diff cells with RGB backgrounds, evidence-only
  `✓ Verified`, `Worked for … • HH:MM` dividers, slash palette, `?`
  shortcuts, `/status` pager, approval/trust overlays, OSC title/state,
  raw-mode key handling and clean terminal restore. Verified via REA PTY
  captures (idle, mock turn, overlays, palette, approval + edit diff,
  Esc interrupt).
- **Web app** (`src/webui.rs` + `assets/webui.html`, `autobuild web`):
  Codex-style light UI (64 px rail, 300 px sidebar, 760 px thread,
  floating composer, review Summary/Changes modal with real diffs,
  status/activity/shortcuts/token modals, Work-in menu, slash palette,
  mobile drawer/chips, a11y/reduced motion, token gate). Live non-blocking
  state (`rev`, `running`, `active` with seeded/real progress), 409
  concurrent prompt guard, `/api/new`, session-store restore with
  auto-scroll. Verified with headless Chrome at desktop + mobile against
  fixture and real debug server with local HTTP mock provider; release
  deployed to `autobuild.zenkry.co.zw` (public `GET /` 200, `/api/*` 401
  without token, 200 with header; Chrome verified against live service).
- **Progress labels** (`src/progress_ui.rs`): event-enriched steps now
  use the same human tool labels/diff titles as the UIs.
- **Evidence + limits**: `cargo check --all-targets --features http`,
  release build, targeted module tests (timeline 8, fullscreen 8, webui 8,
  progress_ui 10) passed. Hosted-model turns still blocked on expired
  credentials (Zenkry 503 `no_healthy_keys`, OpenRouter 401); all clone
  verification used mock providers. Full test suite still skipped per
  operator instruction.
