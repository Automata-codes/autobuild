# Codex clone spec — evidence ledger (TUI + web app)

Goal: take Autobuild's own full-screen terminal UI (`autobuild --fullscreen`,
`src/fullscreen.rs`) and web UI (`autobuild web`, `src/webui.rs` +
`assets/webui.html`) to Codex-level visual and interaction fidelity while
keeping **every pixel of state backed by Autobuild's real runtime** (typed
event stream in `.autobuild/events.jsonl`, session store, repo-map, verify
gate, undo journal). No invented tool calls, passes, diffs, timers or
threads.

All visual references below were captured on 2026-12-21. Codex source
read-only evidence (`openai/codex` tag `rust-v0.179.0`) is used for layout
semantics only; no source code, logo, icon or illustration is copied.

## Evidence ledger

| Surface | Evidence | Kind |
|---|---|---|
| Codex TUI idle (`100×34`) | Local `~/.local/bin/codex` (v0.179.0) PTY capture via REA; ANSI + OSC frames saved under `/tmp/opencode` | **Observed** |
| Codex TUI `?` shortcut overlay | Live REA capture (`Keyboard shortcuts · Tab: Keyboard`, Compose / Session columns, `Transcript (open first)`, `… resize to see all`, `/keymap customize`, `? / esc close`) | **Observed** |
| Codex TUI `/` palette | Live REA capture (`/model`, `/config`, `/permissions`, `/memories`, `/new`, `/plan`, `/goal`, `/warnings`, rules above/below the composer, `› /` input) | **Observed** |
| Codex TUI folder-trust screen | Live REA capture (`Folder access`, path, trust paragraph, `› 1. Trust and continue`, `2. Back to Agent Command Center`, `enter continue · esc back · ^c quit`) | **Observed** |
| Codex TUI colors/strings | Captured SGR codes (`>_` fg `38;5;75`, rule fg `38;5;244`, model fg `38;5;223`, path fg `38;5;151`) + source read of `history_cell`, `style.rs`, `footer.rs`, `shortcut_overlay.rs`, `diff_render.rs`, snapshots (`…`) | **Observed** (source read as reference only) |
| Codex web app conversation | Official product screenshots in `/tmp/opencode/codex-web/` (`conv-designed.png`, `conv-built.png`, `conv-chatgpt-sidebar.png`, `conv-cloud-menu.png`, `conv-ide.png`, `conv-cli.png`, `conv-mobile.png`, `conv-scale.png`) | **Observed** (screenshots) |
| Codex web docs | Official docs `codex web` / `cloud` / `cli` / `app` saved in `/tmp/opencode/codex-docs/` (`Work in > Cloud`, environments, PR review, resume, `/permissions`, `/init`, subagents, MCP) | **Observed** (docs) |
| Authenticated chatgpt.com/codex app DOM/CSS | Headless Chrome hits Cloudflare `Just a moment...`; no ChatGPT session cookies in local profile | **Unknown / blocked** — colors/geometry estimated from screenshots |
| Live model behaviour | Zenkry router returns `503 no_healthy_keys`; OpenRouter key expired during this session | **Unknown** — not needed for layout/state clone |

## Brand and assets decision

- Clone the **layout, information hierarchy, spacing, states, typography
  scale, motion and interaction model**; keep Autobuild's own name and
  original `>_` terminal mark. Codex's knot logo, screenshots and copy are
  not copied or embedded.
- All icons are original inline SVG strokes (24px grid, 1.6–1.8 stroke) in
  the Codex visual idiom; no external fonts, CDNs, trackers or telemetry.
- Structural/behavioral strings are matched where they are product-neutral
  (`Keyboard shortcuts`, `Worked for 1m 24s`, `? for shortcuts`,
  `← for agents`, `Press enter to confirm or esc to cancel`, `Work in`,
  `This computer`, `New chat`, `Pinned`, `Recents`, `Review`, `Edited N
  files`, `+824 −317`, `Plan mode` not applicable). Product name strings
  are adapted: `>_ Autobuild (v0.3.0)`, `Ask Autobuild to do anything`.

## TUI clone (`src/fullscreen.rs`)

### Geometry / regions (top → bottom)

1. **Transcript viewport** — left gutter 2 cells. Empty session shows:
   - `  >_ Autobuild (v<version>)` — `>_` fg 256-color `75`; name bold;
     `(v…)` dim.
   - `     <cwd>` — home-relativized (`~`, `~/…`), dim.
   - dim braille dot-matrix mark right-aligned on the header rows when
     `width ≥ 72`.
   - Oldest-first cells; window scrolls to newest; when lines are hidden:
     `  … (+N earlier lines)` (quantified elision).
2. **Live status** (only while a turn runs) —
   `  • Working (<elapsed> • esc to interrupt)` with accent bullet, plus a
   dim `    └ <live tool>` line when the observer reported one.
3. **Plan cell** (while running/turn has steps) —
   `  • Updated plan` with indented checklist rows (`✓` done, `▶`
   running, `○` pending, `✗` failed, `⊘` blocked).
4. **Slash palette** (typing `/…`, before the first space) — rows
   `› /cmd        description`; selected row bold+reverse; description
   dim; clipped commands counted `… (+N more commands)`.
5. **Composer** — dim rule (`─`, fg 244); `  › <input>▌` with accent `›`
   and dim placeholder `Ask Autobuild to do anything`; dim rule.
6. **Footer** — `  <model> · <cwd>` (model fg 223, path fg 151, separator
   dim); `  ← for agents · ? for shortcuts` with bold keys, dim labels.
7. **Notice line** (when present) above the composer rules.

### Transcript cells (Codex semantics, real Autobuild data)

| Codex cell | Autobuild clone |
|---|---|
| Submitted user prompt (`history_prompt_style` subtle tinted fill) | `  › <prompt>` wrapped, full-width subtle `48;5;238` fill, marker accent, continuation lines aligned |
| Assistant answer (`• …`) | `  • <text>` with provider wrapper stripped; paragraphs separated; failure/`Provider error` uses error style |
| Tool activity (`• Ran …`, `• Edited 2 files (+6 -1)`, `  └ output`, `✘ Failed to apply patch`, diff lines) | Built from `ToolRequested`/`ToolCompleted` events: `• Read path`, `• Edited path (+a -d)`, `• Ran cmd`, `• Searched web q`, `• Git status`, `• Spawned workers …`; failed calls `✘ …` red; `  └ <first line>` dim; recorded edits show per-file `  └ path (+a -d)` and diff lines with dark Codex diff fills (`+` `48;2;33;58;43`, `-` `48;2;74;34;29`), bounded with quantified markers |
| `Worked for 2m 5s • 00:25` divider | Same format, `mm:ss` or `m s` duration + local `HH:MM` completion time, dim, after the turn's cells |
| Evidence / verification | `✓ Verified <command>` green only when `EvidenceRecorded` exists (or recorded `Verified:` summary line); never shown when unrecorded |

Tool detail source: `ToolCompleted` events now carry an optional bounded
`edits_json` preview (path, adds, dels, created/deleted, diff lines) built
from the real before/after workspace files; timeline parsing lives in
`src/timeline.rs` (shared by TUI and web). All persisted strings still
pass the existing vault redaction boundary.

### Overlays / screens

- **Shortcuts (`?`, `/help`, `/keymap`)** — matches Codex hierarchy:
  heading `Keyboard shortcuts  ·  Tab: List`; `Compose` / `Session` two
  columns when width ≥ 80, stacked when narrow; exact action wording
  (`Commands`, `Mention files`, `Shell command`, `New line`, `Paste
  image`, `External editor`, `Search history`, `Edit last message`,
  `Send message` / `Queue message`, `Change mode`, `Less reasoning`,
  `More reasoning`, `Voice`, `Agents (empty prompt)`, `Subagents (empty
  prompt)`, `Inspect activity`, `Interrupt` / `Quit`); `Transcript (open
  first)` group (`Open transcript`, `Find text`, `Scroll`, `Start
  selection`, `Top / latest`); footer `? / esc close`; overflow shows
  `… resize to see all`.
- **Slash palette** — implemented commands backed by real actions:
  `/model`, `/config`, `/permissions`, `/status`, `/plan`, `/goal`,
  `/init`, `/compact`, `/resume`, `/new`, `/clear`, `/undo`, `/diff`,
  `/usage`, `/doctor`, `/tools`, `/traces`, `/keymap`, `/theme`, `/deep`,
  `/swarm`, `/exit`. Up/Down select, Tab completes, Enter runs, Esc
  dismisses. Unknown `/cmd` reports honestly instead of calling a model.
- **Status pager (`/status`)** — pager of real session facts (model,
  provider, endpoint, directory, permissions/shell tier, approvals,
  turns/limit, tools, tokens/cost, verify command, plan steps, session
  store, event store, undo depth, repo-map). Scrollable with arrows/
  PgUp/PgDn/j/k, `esc close`.
- **Approval overlay** — `Allow <summary>?` with
  `› 1. Yes, just this once (y)`, `2. Yes, always for this session (a)`,
  `3. No, tell Autobuild what to do differently (esc)`, footer
  `Press enter to confirm or esc to cancel`. Keys: Up/Down, 1/2/3,
  y/a/n/Esc, Enter. Choosing always flips only the in-memory observer
  session flag (never writes config).
- **Folder access** — shown on first `--fullscreen` run in a workspace
  that has no `.autobuild/trust.json` marker. Options `1. Trust and
  continue`, `2. Back to Agent Command Center`; Enter on 1 writes the
  marker and proceeds; Esc/quit exits. This is real fullscreen gating, not
  a fake decoration.
- **OSC titles/state** — OSC 0 terminal title (sanitized, bounded) +
  OSC 7501 live state marker, as observed from Codex; restored on exit
  alongside alt-screen/cursor restore.

### TUI runtime behavior

- Raw mode via libc termios; key decoder handles arrows, PgUp/PgDn, Home/
  End, Tab/ShiftTab, Enter, Backspace, Ctrl+C, Ctrl+U, Esc (split escape
  sequences buffered safely across reads), UTF-8 chars.
- `Esc` while running asks the observer to stop; the agent checks the
  observer at loop boundaries, emits `cancelled` and returns
  `Cancelled: interrupted by user.` (blocking provider HTTP cannot be
  aborted mid-socket; it stops at the next boundary).
- `?` shortcuts, `/` palette, `Ctrl+C` clear/quit semantics, `Ctrl+U`
  clear line, PgUp/PgDn scroll transcript, `/clear` resets conversation
  memory + deletes session store + clears transcript.
- `NO_COLOR` / `TERM=dumb` disables all SGR while keeping exact layout;
  all untrusted text strips terminal controls before styling (CWE-150).
- Non-TTY still refuses honestly and points at `--tui`.

## Web clone (`assets/webui.html`, `src/webui.rs`)

### Design tokens (from screenshots; inferred where auth-gated)

```
--rail-bg      #f1f0f7   (light lavender-gray icon rail, 64px)
--sidebar-bg   #fafafa   (300px, subtle right border #ececf0)
--main-bg      #ffffff   (with faint lavender top wash)
--accent       #6f62cd   (purple; hover #7c81e1)
--accent-soft  #ecebfb
--text         #0d0d0d
--muted        #8e8e93
--faint        #b3b3b8
--line         #ececf0
--bubble       #f2f2f5   (user bubble, 20px radius)
--card         #ffffff   (1px #ececf0, 16–24px radius, soft shadow)
--add          #18a058 / diff bg #dafbe1
--del          #e5484d / diff bg #ffebe9
--composer-shadow 0 10px 36px rgba(70, 60, 140, .14)
font: system UI stack; mono: ui-monospace/SF Mono/Menlo/Consolas
```

### Shell regions

- **Icon rail (64px)**: rounded Autobuild tile (`>_`, light gray tile);
  vertical icons: target (new task/focus composer), clock (Recents, blue
  running dot), folder (workspace info), box (tools/activity), divider,
  shapes (expand/collapse activity), git branch (latest review modal),
  second divider, dashboard grid (status modal). Bottom lock/settings
  opens token/status panel. Buttons have aria-labels and real actions.
- **Sidebar (300px)**:
  - Header `Autobuild ⌄` bold 22px + filter / search / collapse buttons.
  - `New chat` row (pencil-square icon).
  - `Pinned` section: folder row `<workspace basename>`; indented active/
    latest task rows; selected row rounded `#ececf1` with hover meta icons.
  - `Recents` section: all real turns newest-first; running active turn
    appears with spinner + blue dot; done turns show quiet clock/check;
    clicking scrolls the corresponding turn into view and marks selected.
  - Footer: `shell: off|allowed` + version + token button; honest tier
    always visible (docs/UI_SPEC).
- **Main**:
  - Topbar: current task title (truncated prompt) + `⌄`, right side live
    status pill (`Local · live`), model pill, mobile header controls.
  - Thread centered max-width 760px:
    - Empty: centered original `>_` mark, "What should we build?",
      subtitle, composer focus. No fake sample thread.
    - User message: right-aligned rounded `--bubble` bubble (max 72%),
      dark text, whitespace preserved.
    - `Worked for <duration> · <time>` collapsible summary (details) in
      muted text with chevron; expanded shows real plan steps + tool
      activity (status glyph+word) + explicit verification line: recorded
      check (`✓ <cmd> passed`) or honest `not run (no verify command
      recorded)`.
    - Assistant answer: clean light-theme markdown rendering (escaped
      first; fenced code blocks, inline code, bold, lists, paragraphs).
    - Review card when recorded edits exist: white rounded card, icon
      tile, `Edited N files`, green `+adds` red `−dels`, outlined
      `Review` pill, file rows (`path +a −d` + chevron), `+N more`;
      click opens full Review modal with `Summary` / `Changes +a −d`
      tabs, file list and per-file diff (light Codex diff fills/colors),
      summary text, verify state, and a `Review with Autobuild` action
      that composes a review prompt (real turn).
    - Streamed/active turn: user bubble + `Working (Xs)` spinner + live
      tool line from observer progress + stop? (no fake stop; send is
      disabled while busy and a 409 race is surfaced honestly).
  - Floating composer: white rounded 28px card, shadow, auto-growing
    textarea (`Ask Autobuild to do anything`), bottom row: `+` action
    (opens slash palette), `Work in` chip opening the Codex-style menu
    (`Work in` heading; `Cloud` disabled/"not configured"; `This
    computer` checked), model/status subtle text, black circular send
    button with white up-arrow (disabled when empty/running). Slash
    palette popup above composer for real commands (`/deep`, `/swarm`,
    `/status`, `/model`, `/new`, `/help`).
- **Modals/popovers**: Work in menu, Status (real config/usage facts),
  Review changes, Keyboard shortcuts (`?`), token/auth overlay.
- **Auth**: `GET /` is ungated and renders the app; any `/api/*` call
  without/with wrong `X-Autobuild-Token` gets `401`; page shows centered
  token card, stores token in localStorage, retries. No token in URL.
- **Mobile (`≤ 820px`)**: rail/sidebar become slide-over drawer opened by
  hamburger; top bar shows hamburger, centered `Autobuild ⌄`, search;
  chips `All` / `● This machine`; thread full width; composer pinned;
  review/diff scroll horizontally rather than clipping; modals fill width.
- **A11y/motion**: focus-visible rings, aria labels/live regions, status
  uses glyph + word (never color only), `prefers-reduced-motion` turns
  off spinners/transitions, no external requests.

### Web state/API contract (backwards compatible + additive)

`GET /api/state` keeps existing keys (`provider`, `model`, `workspace`,
`shell_allowed`, `turns_total`, `state`, `turns`, `events`) and adds:

- `rev` (monotonic), `running`, `active_prompt`, `active_elapsed_ms`,
  `active: {prompt, elapsed_ms, live_tool, progress[]} | null`,
  `version`, `verify_command`, `auto_approve`.
- each `turns[i]` keeps `prompt` + `summary` and adds `elapsed_ms`,
  `tool_calls`, `prompt_tokens`, `completion_tokens`, `cost_usd`,
  `timestamp_ms`, `activity[]` (call id, tool, brief, state, detail,
  edits), `edits[]` (recorded file diffs), `verify` (`{label,passed}` or
  `""`), `plan[]` (recorded loop plan lines), `restored` (loaded from
  `.autobuild/sessions/session.jsonl` on server start).

`POST /api/prompt` stays synchronous for the requesting client (returns
the updated state JSON) but the **server mutex is released while the agent
runs**: concurrent `/api/state` polls see live `running`, observer
progress, live tool, and elapsed time. A second concurrent prompt returns
`409 {"error":"turn already running"}`. Turns persist to the session
store and events to `.autobuild/events.jsonl` exactly as before; events
`ToolCompleted` may include `edits_json` for review cards/diffs.

Client polls `/api/state` every 500 ms while a turn is running (2 s when
idle), skips DOM work when `rev` is unchanged, and renders incrementally
from the typed state — no optimistic fake assistant text, no invented
file stats. Errors surface in an aria-live toast; loading state is
explicit.

## Explicit deviations / not cloned

- **OpenAI Codex branding/logo**: intentionally replaced with Autobuild
  name and original `>_` mark.
- **Cloud execution (`Work in > Cloud`)**: Autobuild runs locally on this
  machine; the menu shows `This computer` checked and `Cloud` disabled as
  not configured instead of faking remote runs.
- **Threads/workspaces list**: the local Autobuild server has one active
  session per workspace; sidebar project/task rows are real turns (and
  restored session-store turns), not fake multi-thread storage.
- **Live web DOM extraction**: auth-gated, so exact CSS values/geometry
  are inferred from official screenshots; documented above.
- **Interrupt**: cooperative at agent loop boundaries (provider HTTP call
  cannot be cancelled mid-flight); UI wording still matches Codex.


## Implementation status and verification (2026-12-23)

Implemented in this repo (all still uncommitted except where already
tracked; no Codex source copied):

- `src/timeline.rs` — bounded before/after line diffs, `FileEdit` JSON,
  per-path aggregation, event → `ToolActivity` reconstruction, friendly
  `tool_action_label` labels (`activity.label` added to JSON), verify
  evidence extraction.
- `src/agent.rs` — `RunObserver::tool_hook`/`interrupted` seams, `brief` /
  `outcome` / `edits_json` on tool events, cooperative interrupt checks
  (including inside the tool loop, undo frame on partial mutations),
  `/deep ` and `/swarm ` prompt expansion.
- `src/fullscreen.rs` — Codex-style dark TUI: exact w×h frames, braille
  mark, prompt tint, tool diff cells, `✘` errors, `Worked for … • HH:MM`,
  evidence-only `✓ Verified`, live plan/working, slash palette, `?`
  shortcuts, `/status` pager, approval + folder-trust overlays, OSC
  title/state, raw-mode key reader/term guard.
- `src/webui.rs` + `assets/webui.html` — Codex-style light web app with
  64 px rail, 300 px sidebar, 760 px thread, floating composer, review
  modal (Summary/Changes with real diffs), status/activity/shortcuts/
  token modals, `Work in` menu, slash palette, mobile drawer/chips,
  reduced-motion/focus/a11y, auth gate. `/api/state` adds `rev`,
  `running`, `active` (progress now seeded with the prompt step), turn
  metadata; `POST /api/prompt` runs the agent without holding the state
  lock, concurrent calls get 409; `POST /api/new` clears memory/store.
  UI auto-scrolls to the newest turn and strips repeated provider
  prefixes on restored historical turns.
- `src/progress_ui.rs` — `enrich_from_events` now uses real tool
  briefs/edits for human labels instead of raw event summaries.

### Evidence gathered this round

- `cargo check --all-targets --features http` and
  `cargo build --release --features http` succeeded cleanly (pre-existing
  warnings only).
- Unit tests (clean env, per-module): `timeline::` 8 passed,
  `fullscreen::` 8 passed, `webui::` 8 passed, `progress_ui::` 10 passed.
- REA PTY (`tools.rea.capture_process_scenario`) against the built
  `autobuild --fullscreen`:
  - idle 104×30 header/braille/composer/footer rendered, `read a.txt`
    mock turn completed with `Worked for 0s • HH:MM` and updated plan;
  - `?` shortcuts overlay opened/closed with Esc, `/sta` palette + Tab
    completion, `/status` pager displayed all real config/usage facts;
  - HTTP mock provider turn with edits: live `• Working (… • esc to
    interrupt)`, `Allow write_file b.txt (21 bytes…)?` approval overlay,
    Enter approved, final transcript showed `• Edited b.txt (+2 -1)` with
    `-old line / +new line / +second line` diff colors; Esc interrupt
    returned `✘ Cancelled: interrupted by user.` with partial transcript
    and left the file untouched.
- Headless Chrome (CDP, 1440×900 + 390×844 mobile, fixture + real debug
  server):
  - desktop geometry rail 64 / sidebar 300 / thread 760 / composer 760,
    no horizontal overflow (`scrollWidth == innerWidth`); review card +
    Summary/Changes tabs + per-file diffs; status/shortcuts/activity/
    token/confirm modals; Work in menu (`Cloud` disabled); slash palette
    filter/Tab/Enter; new-chat flow and send; auth gate (wrong token
    error, right token stored + app shown);
  - mobile 390×844: rail hidden, hamburger drawer opens/closes, chips
    visible, modals fit, diff scrolls inside grid (no page overflow);
    reduced-motion disables spinner animation; requests stay same-origin;
  - real `autobuild web` + HTTP mock provider: live 500 ms polling shows
    `Working (…)`, provider thinking line, seeded `Understand: …` step
    and `Tool: Edited b.txt`; completion renders review card + diff;
    concurrent POST returned `409 {"error":"turn already running"}`;
  - session-restore fixture with 50 historical turns auto-scrolls to the
    newest turn and strips duplicate provider prefixes.
- Screenshots saved in `/tmp/opencode/ui-shots/` (`desktop-idle.png`,
  `review-summary.png`, `review-changes.png`, `status.png`,
  `shortcuts.png`, `workin.png`, `palette.png`, `confirm-new.png`,
  `empty.png`, `after-send.png`, `running.png`, `auth.png`,
  `mobile-main.png`, `mobile-drawer.png`, `mobile-status.png`,
  `mobile-review.png`, `real-live-progress.png`, `real-http-done.png`,
  `real-http-review.png`, `restore-bottom.png`, `deployed-final.png`).

Deployed: release binary with `--features http` installed at
`~/.local/bin/autobuild` (previous backup
`~/.local/bin/autobuild.bak-pre-codexclone`), `autobuild-web.service`
restarted on loopback `127.0.0.1:7681`; public
`https://autobuild.zenkry.co.zw/` returns 200 with the new app, `/api/*`
without token is 401, with header is 200. The deployed browser UI was
checked via headless Chrome against the live service.

Still blocked: live hosted-model verification (Zenkry pool returns 503
`no_healthy_keys`, OpenRouter key expired). All end-to-end turns above
used the deterministic mock provider or a local OpenAI-compatible mock
HTTP provider; no live-model or `/deep` model smoke was claimed.
