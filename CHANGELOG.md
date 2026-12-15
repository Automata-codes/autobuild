# Changelog

## Unreleased — benchmark suite v2
- Harder standardized-style tasks: multi-file bugfix, SWE-style
  duration parser, terminal script diagnosis, Rust `cargo test` fix.
- Harness metrics: tool calls + tool errors per task, `--max-turns`
  ablation flag, `benchmarks/compare.py` publishing comparison.md/json.
- Measured: full suite **9/9 (100%)**, mean 7.4s, 6.1 tools/task,
  0 tool errors; max_turns=1 ablation 0/4 on v2; mock baseline 0%.
- Two checker bugs found & fixed by the loop (sys.path import, wrong
  expected cart total) — agent code was correct in both cases.
- Loop fix: a failed edit (pattern/path not found) now re-grants a
  bounded re-read allowance instead of deadlocking exploration —
  previously, with the read budget spent and no successful edit, all
  later reads were refused and the agent had to edit blind until
  max-turns (live-found on cohort-12 instances). New unit test
  `failed_edit_reopens_limited_exploration`; 49 tests green.
- Default LLM is now Muse Ember 1.1 (free) on OpenRouter
  (`meta/muse-ember-1.1:free`, provider `http`, reasoning effort
  `max` for this model only). Without `AUTOBUILD_API_KEY` the CLI
  still falls back to the offline mock provider; benchmarks pass
  explicit provider/model flags and are unaffected. Verified live:
  default-flag one-shot fix with tool loop, 50 tests green.
- `--max-turns <n>` CLI flag (both `--max-turns 50` and
  `--max-turns=50`, non-numbers rejected) and default turn budget
  raised 10 → 50 for longer autonomous tasks; env
  `AUTOBUILD_MAX_TURNS` and config still override. Help text now
  states the http default with offline-mock fallback. 51 tests green.
- Enforced verification gate: `--verify <cmd>` (env
  `AUTOBUILD_VERIFY`, config `verify_command`) makes the loop run
  the command itself after edits and refuse a text-only finish
  until it exits 0 — failure output is fed back as ground truth
  and the loop continues. Prompt reminders alone let models
  declare done untested (SWE-bench-style executed-test evaluation
  decides, per arXiv:2310.06770 and Anthropic long-running-harness
  failure-mode notes). New `tools::run_shell_status` returns exit
  codes without changing model-facing shell output; unit test
  `verify_gate_blocks_finish_until_command_passes`; 52 tests green.
  Dogfood-verified live with an external checker (gate in plan,
  `Verified: … passed` in summary).
- Episodic reflection memory: `--lessons <path>` (env
  `AUTOBUILD_LESSONS`, config `lessons_file`) pages a bounded
  6,000-char excerpt of the lessons file into context at run
  start (labelled workspace experience, visible in the plan as
  `Lessons loaded: …`), MemGPT-style tiered memory; runs that end
  incomplete (max-turns) or on provider error append a one-line
  entry, Reflexion-style (arXiv:2303.11366 / arXiv:2310.08560).
  Off by default — benchmarks and existing users unaffected.
  Test `lessons_injected_bounded_and_incomplete_run_recorded`;
  53 tests green; dogfood-verified live (plan shows lessons
  loaded, external checker passed, no append on success).
- ACI hardening: `edit_file` pattern-not-found errors now list
  the most similar file lines (token-overlap ranked, bounded)
  plus a copy-exact-text hint, instead of a bare pattern dump
  that forced a re-read turn (live-found waste in benchmark
  records). The `edit_file` tool description teaches the new
  behavior. Test `edit_pattern_not_found_shows_similar_lines`;
  54 tests green. Dogfood: fresh Rust CLI todo app built by
  Autobuild, external checker (cargo test 7/7 + scripted
  add/list/done with exact tasks.txt state) passed.
- Published dogfood scorecard: `benchmarks/results/dogfood.json`
  (append-only source of truth, backfilled cycles 0-3) +
  `benchmarks/record_dogfood.py` (validates/dedups records,
  regenerates `docs/DOGFOOD.md`). Eval hygiene per published
  evaluation best practices — log everything, grow the dataset,
  no vibe-based claims. Cycle 4 dogfood: Python `textstats`
  package + CLI built from scratch (tools 6, tok 10940+2079),
  external checker (unittest 9/9 + independent assertions +
  CLI tie-breaking sample) passed. Scorecard: 5/5 projects.
- Doctor capability transparency: `autobuild doctor` now appends
  `effort=… verify=… lessons=… tools=N http_feature=…` so the
  configured runtime (reasoning effort via shared
  `provider::reasoning_effort_for`, verification gate, episodic
  memory incl. loaded chars, tool surface size, compiled-in http
  support) is visible at a glance instead of guessed. Tests
  `doctor_shows_effort_verify_lessons_and_tools` +
  `reasoning_effort_only_max_for_muse_ember`; 56 tests green.
  Dogfood cycle 5 recorded: HTTP JSON API server from scratch
  (tools 3, tok 8494+2631), external urllib checker passed.
  Scorecard: 6/6 projects.
- Session resume: interactive sessions now seed agent history
  from `.autobuild/sessions/session.jsonl` persisted by earlier
  processes (paired turns, capped at the last 6 the loop sends;
  startup prints `resumed N previous turn(s) from disk`) instead
  of starting with amnesia while the transcript sat on disk.
  `SessionStore::load` also tolerates whitespace after JSON
  colons (found live: spaced JSON from other writers was
  silently dropped). Tests
  `seed_history_pairs_turns_and_caps_at_six` +
  `load_tolerates_whitespace_after_colon`; 58 tests green.
  Dogfood cycle 6 recorded: CSV CLI tool from scratch
  (tools 3, tok 8960+2625), external checker passed.
  Scorecard: 7/7 projects.
- Head+tail compaction: `compact_messages` (240) and
  `aggressive_compact` (160) now preserve both ends of older
  tool results within the same budget instead of blunt
  head-truncation that discarded failure tails (test/assert
  lines live at the end of build output). Per Lost-in-the-Middle
  (arXiv:2307.03172) and context-engineering recall guidance.
  Test `compaction_preserves_tail_of_tool_outputs`; 59 tests
  green. Dogfood cycle 7 recorded: Markdown static-site
  generator from scratch (tools 6, tok 19674+9592), external
  checker (9 assertions incl. code-fence escaping) passed.
  Scorecard: 8/8 projects.
- Ranked pre-retrieval: `relevant_context` now queries every
  salient token (old code stopped after 4 token sections,
  dropping precise identifiers mentioned late), scores lines by
  summed token specificity (length + snake_case/dotted bonus),
  de-duplicates, and lets the best 12 lines win the 3,000-char
  budget. Test `relevant_context_ranks_all_tokens_not_first_four`;
  60 tests green. Dogfood cycle 8 recorded: README generated
  from existing code (tools 6, tok 14174+3126), external checker
  (content assertions + source byte-identical) passed.
  Scorecard: 9/9 projects.
- One-shot session resume: `autobuild "<prompt>"` now seeds
  history from `.autobuild/sessions/session.jsonl` and appends
  its turn back — but only when a store already exists
  (`session::seed_from_store`), so fresh one-shot/benchmark
  workspaces create no state and patch captures stay clean.
  Routing/multi-agent was researched (AutoGen arXiv:2308.08155)
  and deliberately not built: no eval evidence of a win yet.
  Test `seed_from_store_only_when_store_exists`; 61 tests green.
  Dogfood cycle 9 recorded: multi-file bugfix (tools 6,
  tok 8849+1398), external checker passed. Scorecard: 10/10.
- Bounded shell execution: every `run_shell` call (model tools,
  direct `run`, and the `--verify` gate) now kills the command
  at `shell_timeout` (default 180s, env `AUTOBUILD_SHELL_TIMEOUT`,
  config `shell_timeout`, shown in doctor) and returns partial
  output with a `[timed out after Ns; process killed]` marker
  instead of blocking the turn forever. Output goes to temp
  files so grandchildren holding pipes cannot stall recovery.
  Test `run_shell_times_out_instead_of_hanging` (1s timeout vs
  30s sleep, partial output preserved); 62 tests green.
  Dogfood cycle 10 recorded: terminal diagnosis of a broken
  test script + code bugs (tools 7, tok 11722+894), external
  checker passed with tests byte-identical. Scorecard: 11/11.
- Fire-once steering nudges: the budget reminder and
  final-verification phase system messages (and their plan
  entries) now inject exactly once per run instead of repeating
  verbatim every turn — repeated nudges wasted attention budget
  and spammed the visible plan in benchmark transcripts. The
  hard exploration budget and turn-12 reminder remain the
  mechanical backstops. Test
  `budget_and_final_phase_nudges_fire_once` (last-snapshot
  provider counting both scenarios); 63 tests green. Routing/
  multi-agent research (AutoGen, Tree of Thoughts) deliberately
  not built: no eval evidence of a win yet. Dogfood cycle 11
  recorded: JSON-to-CSV converter from scratch (tools 4,
  tok 11946+3182), external checker passed. Scorecard: 12/12.
- Status-aware provider retries (`provider::retry_delay_ms`):
  deterministic 400/401/403/404/422 fail fast instead of burning
  two retries, transient 5xx/transport failures back off 1s/4s,
  and 429 honors `Retry-After` (capped 30s, else 2s/8s) within
  the same 3-attempt per-request budget (Google SRE
  handling-overload guidance). Test
  `retry_policy_fails_fast_on_deterministic_and_backs_off_on_429`;
  64 tests green. Dogfood cycle 12 recorded: seeded Rust crate
  with 2 failing tests diagnosed and fixed (tools 6,
  tok 11914+760), external checker (hidden values + test module
  unchanged) passed. Scorecard: 13/13.
- Workspace map head+tail: `repo_context` now walks up to 400
  entries and compacts the file list head+tail within the same
  4,000-char budget, so alphabetically-late files (previously
  cut by the 120-entry walk cap and head truncation) stay
  visible in the agent's first orientation context
  (Lost-in-the-Middle arXiv:2307.03172; Anthropic parallel-agent
  orientation lessons). Test
  `workspace_map_preserves_head_and_tail_files`; 67 tests green.
  Dogfood cycle 15 recorded: file organizer by extension with
  dry-run, from scratch (tools 4, tok 12576+2688), external
  checker passed. Scorecard: 16/16 projects.
- Cached-token accounting: provider usage now parses cached
  input tokens across known spellings
  (`prompt_tokens_details.cached_tokens`, top-level
  `cached_tokens`, `cache_read_input_tokens`) into
  `AssistantReply.cached_tokens` → loop usage →
  `TurnResult.cached_tokens` → perf line suffix `cached N`
  (appended after cost so benchmark perf regexes keep
  parsing). Prompt-caching guidance (Anthropic prompt-caching
  docs): monitor cache_read/creation fields and hit rates —
  previously invisible. Tests
  `cached_tokens_parsed_from_usage_variants` (http) +
  `cached_tokens_accumulate_into_turn_result`; 68 tests green.
  Dogfood cycle 16 recorded: URL shortener CLI from scratch
  (tools 3, tok 8779+3918, live perf `cached 6352`), external
  checker passed. Scorecard: 17/17 projects.
- Direct `run` grammar accepts common shell commands: the
  `looks_like_command` whitelist grew from 18 build-tool tokens
  to include everyday dev commands (sleep, echo, curl, jq, uv,
  find, cat, sed, awk, cp/mv/rm, checksums, ...), so an explicit
  `run <cmd>` executes directly instead of falling through to
  the model loop — while sentence words (`run the tests...`)
  still route to the model, preserving the anti-hijack anchor.
  Shell stays opt-in and timeout-bounded. Test
  `direct_run_accepts_common_commands_but_not_sentences`;
  66 tests green. Dogfood cycle 14 recorded: config validator
  CLI from scratch (tools 4, tok 11758+5117), external checker
  (valid counts + 5 invalid-case line numbers) passed.
  Scorecard: 15/15 projects.
- Progress-file completion of episodic memory: the lessons
  excerpt is now head+tail (2,000 + 4,000 chars) instead of
  head-only truncation, so newest entries survive as the
  append-only file grows; successful runs append a `completed:`
  entry (`tools=… mutations=… verified=…`) when lessons are
  configured, while unconfigured runs write nothing (benchmarks
  unaffected). Tests
  `lessons_injected_bounded_and_incomplete_run_recorded` (tail
  preserved) + `successful_run_appends_completed_lesson`;
  65 tests green. Dogfood cycle 13 recorded: access-log
  analyzer CLI from scratch (tools 5, tok 14229+5383), external
  checker passed. Scorecard: 14/14.
- Real MCP server surface: `tools/list` is now generated from
  the canonical `provider::tool_definitions` with spec-required
  `inputSchema` per tool (previously a hardcoded copy with no
  schema that drifted from the agent's descriptions), and
  `tools/call` executes against the configured workspace:
  read-only tools always run, `autobuild_write`/`autobuild_edit`
  require operator `auto_approve`, `autobuild_run` requires
  `allow_shell` (least-privilege local-server posture per MCP
  security guidance; stdio transport only). Unknown tools get
  JSON-RPC -32602; config-less `handle_line` cannot execute.
  `mcp::serve` now takes the loaded `Config`. Tests
  `tools_list_includes_input_schema_from_definitions` +
  `tools_call_executes_readonly_and_gates_mutations`; 70 tests
  green. Live stdio smoke: initialize/tools-list (6 schemas)/
  read call/gated write denial verified by parsed JSON.
  Dogfood cycle 17 recorded: password strength checker CLI
  from scratch (tools 4, tok 10190+2718, cached 8260), external
  checker passed. Scorecard: 18/18 projects.
- MCP notification silence: JSON-RPC notifications (no `id`
  member, e.g. `notifications/initialized` sent by legacy MCP
  clients right after `initialize`) now receive no response and
  are not executed — JSON-RPC 2.0 §4.1 MUST NOT reply to
  notifications; previously Autobuild answered them with a
  method-not-found error at `id:null`, which strict clients can
  flag as a broken server. Requests with an `id` are unaffected.
  Test `notifications_do_not_get_responses`; 73 tests green.
  Live handshake proof: 4 messages in (initialize, notification,
  ping, tools/call), exactly 3 responses out (ids 1,2,3).
  Dogfood cycle 20 recorded: JSON formatter CLI from scratch
  (tools 4, tok 12402+3478, cached 9156), external checker
  passed. Scorecard: 21/21 projects.
- Tool-result ingestion keeps the tail: `execute_tool` caps
  results with head+tail compaction (`compact_head_tail`,
  6,000 chars) instead of head-only truncation, so long
  test/build outputs preserve their failure tails from the
  first turn the model sees them — cycle 7 fixed retention
  compaction but ingestion itself was still discarding tails.
  Test `long_tool_results_preserve_tail_at_ingestion`
  (7,000-char output, marker in tail); 77 tests green.
  Dogfood cycle 24 recorded: NDJSON summarizer CLI from
  scratch (tools 6, tok 16614+5750, cached 13996), external
  checker passed. Scorecard: 25/25 projects.
- Single-pass ranked retrieval with definition bonus:
  `relevant_context` now scans the workspace once (was one
  grep walk per token, re-reading every file per token), pools
  up to 40 candidate hits per token instead of 12, and ranks
  definition lines (`def/class/fn <tok>`, `<tok> =`, `<tok>:`)
  above mere mentions — a definition in a late file is no
  longer excluded from the candidate pool by filler hits in
  early files (CodeSearchNet arXiv:1909.09436: retrieval
  quality bounds everything downstream). Same symlink/binary/
  size guards as grep; same 3,000-char budget and top-12 output.
  Test `relevant_context_finds_definition_beyond_per_token_cap`
  (+ both pre-existing relevance tests green); 81 tests.
  Dogfood cycle 27 recorded: ZIP archive inspector CLI from
  scratch (tools 4, tok 12394+2664, cached 9540), external
  checker passed. Scorecard: 28/28 projects.
- Read-cache freshness: a model `run_shell` execution now
  clears the per-run read cache (any shell command may mutate
  any file, and stale reads fed the model false ground truth),
  and cache keys normalize leading `./` so `a.txt` and
  `./a.txt` share one entry/invalidation. `write_file`/
  `edit_file` already invalidated their path. Test
  `shell_mutation_and_dotpath_edit_do_not_serve_stale_reads`
  (RED showed stale `hello` after a shell rewrite); 74 tests
  green. Dogfood cycle 21 recorded: unit converter CLI from
  scratch (tools 4, tok 11091+2349, cached 8772), external
  checker passed. Scorecard: 22/22 projects.
- Lessons trust provenance: a `lessons_file` path from
  untrusted (workspace) config is now jailed inside the
  workspace via `resolve_inside` for both excerpt loading and
  appends — previously absolute/`../` paths read arbitrary
  files into the model prompt and appended progress entries
  outside the repo (CWE-73 config-controlled filename,
  incl. its config-file example). Operator sources (CLI
  `--lessons`, `AUTOBUILD_LESSONS` env, home config) set
  `lessons_trusted` and keep absolute-path behavior. Tests
  `untrusted_lessons_path_cannot_escape_workspace` +
  provenance asserts in `workspace_config_cannot_grant_privileges`;
  83 tests green. Live doctor proof: repo-config absolute path
  loads nothing, relative inside loads, env path trusted.
  Dogfood cycle 29 recorded: CSV-to-JSON converter from
  scratch (tools 6, tok 21976+9384, cached 16940), external
  checker passed. Scorecard: 30/30 projects.
- Display-width TUI framing: `tui::fit` now pads/truncates by
  terminal cell width (wide CJK/emoji = 2 cells, combining marks
  = 0) instead of raw char counts — CJK lines previously
  overflowed the frame box — and clipped lines end with an
  ellipsis marker within budget instead of silently vanishing
  (SWE-agent ACI findings, arXiv:2405.15793: interface
  presentation measurably affects agent/human performance).
  Tests `frame_pads_wide_chars_to_display_width` +
  `frame_marks_truncated_lines_with_ellipsis`; 86 tests green.
  Dogfood cycle 32 recorded: Caesar cipher CLI from scratch
  (tools 3, tok 8886+2748, cached 6224), external checker
  passed. Scorecard: 33/33 projects.
- Unique-by-default `edit_file`: a find string occurring more
  than once now fails untouched with a multiple-occurrences
  error unless `replace_all=true` is passed (new tool argument,
  parsed in agent + MCP paths); successful edits report the
  replacement count. Previously every occurrence was silently
  rewritten with a bare "edited" confirmation — a common anchor
  intended for one site corrupted all of them (ACI poka-yoke:
  SWE-agent arXiv:2405.15793 interface-design findings).
  Test `edit_multiple_matches_requires_replace_all`; 78 tests
  green. Dogfood cycle 25 recorded: targeted timeout change in
  a multi-site trap (tools 4, tok 6862+494, cached 5200),
  external checker passed. Scorecard: 26/26 projects.
- Config trust provenance: workspace `.autobuild/config` (repo-
  supplied, untrusted) can no longer grant `allow_shell` or
  `auto_approve` — it may set preferences and may *withhold*
  privileges, but enabling them requires operator sources (home
  config, env, CLI). The `--verify` gate likewise executes only
  with shell consent or a CLI/env-trusted command
  (`verify_trusted`); doctor labels the source. Previously a
  cloned repo could self-grant shell and plant a verify command
  that ran unconditionally at finish time. Tests
  `workspace_config_cannot_grant_privileges` +
  `verify_gate_requires_shell_consent_or_trusted_source`;
  80 tests green. Dogfood cycle 26 recorded: HMAC sign/verify
  CLI from scratch (tools 3, tok 8646+1913, cached 6224),
  external checker passed. Scorecard: 27/27 projects.
- Trusted-only provider endpoint: workspace
  `.autobuild/config` can no longer set `endpoint` — the HTTP
  provider sends `Authorization: Bearer <key>` to the
  configured endpoint, so a cloned repo redirecting it would
  exfiltrate credentials (CWE-601 approved-destinations
  mitigation; CWE-73 config-controlled destination). Home
  config, env, and `--endpoint` remain honored operator
  sources. Test extended
  `workspace_config_cannot_grant_privileges` (untrusted endpoint
  ignored, trusted endpoint applied); 83 tests green. Live
  doctor proof: repo-config evil endpoint ignored (OpenRouter
  default retained), env endpoint honored. Dogfood cycle 30
  recorded: Markdown link checker CLI from scratch (tools 4,
  tok 12342+5116, cached 9668), external checker passed.
  Scorecard: 31/31 projects.
- Exclusive shell-capture temp files: `run_shell_status`
  creates its output files with `create_new` (trying numbered
  suffixes) instead of create+truncate in shared `/tmp`, so a
  pre-planted symlink at a predictable path can no longer
  redirect shell output into truncating its target (CAPEC-149
  predictable-temp-name attacks; CWE-377 itself is deprecated
  and not cited). Test
  `exclusive_temp_never_follows_precreated_symlink`; 76 tests
  green. Dogfood cycle 23 recorded: directory snapshot/diff
  tool from scratch (tools 4, tok 13514+3716, cached 10052),
  external checker passed. Scorecard: 24/24 projects.
- Truncation-honest tool results: `list_files` and `grep` now
  prefix a `[truncated: showing first N of at least N ...]`
  marker (`tools::cap_marker`, shared with MCP list/grep) when
  they hit their caps (200 entries / 50 matches agent-side,
  100 MCP-side), instead of silently returning partial output
  indistinguishable from complete results. Marker is a prefix
  so it survives the 6,000-char result compaction. Test
  `list_and_grep_results_mark_truncation` (250-file workspace,
  60-match grep); 75 tests green. Dogfood cycle 22 recorded:
  CSV-to-Markdown converter from scratch (tools 8,
  tok 23116+5098, cached 19988), external checker passed.
  Scorecard: 23/23 projects.
- Character-offset read paging: `tools::read_range` now pages
  by characters (matching the tool description the model
  reads) instead of raw bytes truncated through `from_utf8_lossy`
  — byte paging split multibyte characters into replacement
  glyphs and made page arithmetic unreliable on unicode files
  (the parameter schema also wrongly said "Byte offset"; both
  texts now agree). Test `read_range_offset_is_in_characters`
  (RED showed replacement-char corruption); 82 tests green.
  Dogfood cycle 28 recorded: line deduplicator CLI from
  scratch (tools 4, tok 11322+2283, cached 8132), external
  checker passed. Scorecard: 29/29 projects.
- Direct write/edit accept spaced paths: `write my notes.txt:
  …` and `edit my notes.txt: a => b` now take the direct path
  (gate/branch: path part <=3 words and path-like; `parse_edit`
  keeps the full trimmed path instead of first-token), with the
  same sentence guards as direct read (cycle 34) — "Write a
  script that sorts numbers" still reaches the model loop.
  Test `direct_write_and_edit_accept_spaced_paths`; 89 tests
  green. Dogfood cycle 35 recorded: text redactor CLI from
  scratch (tools 6, tok 13909+5082, cached 11320), external
  checker passed. Scorecard: 36/36 projects.
- Direct `read` accepts spaced paths: `read my file.txt` now
  reads the whole filename (gate: full rest path-like within
  3 words) instead of truncating the target to the first token
  or falling through to the model loop; natural requests
  ("Read the file and fix the bug in it") still route to the
  model via the existing anti-hijack path-like check. Test
  `direct_read_accepts_spaced_paths_but_not_sentences`;
  88 tests green. Dogfood cycle 34 recorded: BMI calculator
  CLI from scratch (tools 3, tok 9704+3706, cached 6352),
  external checker passed. Scorecard: 35/35 projects.
- Exact trailing-token approval: interactive `--yes` consent
  now requires a standalone trailing `--yes` token (stripped
  exactly once) instead of `contains("--yes")` anywhere in the
  line — merely mentioning the flag in a question no longer
  approves writes for that turn, and content no longer loses
  every `--yes` substring to `replace`. Test
  `yes_approval_requires_trailing_token` (mid-line mention,
  glued `x--yes`, double-token strip-once cases); 92 tests
  green. Live REPL proof: mention-line write refused, trailing
  `--yes` write lands with exact content. Dogfood cycle 37
  recorded: HTTP GET client CLI from scratch (tools 3,
  tok 9491+4702, cached 6224), external checker passed.
  Scorecard: 38/38 projects.
- Finish-check nudge: after 8 consecutive turns with no edit
  following a mutation, the loop injects one system nudge (and
  one plan entry) telling the model to finish if verification
  passed or name the one failing check — models are turn-blind
  and otherwise burn the whole budget re-reading/re-running
  after work is already done (live: schema correction run hit
  max-turns at 50 after the fix had verified). Fires once per
  mutation epoch; resets on the next edit. Test
  `finish_check_nudge_after_eight_quiet_turns`; 94 tests green.
  Dogfood cycle 39 recorded: password generator CLI from
  scratch (tools 5, tok 17439+3948, cached 13752), external
  checker passed. Scorecard: 40/40 projects.
- Verify gate clears the read cache: the gate executes shell
  directly (not via `execute_tool`), so cycle 21's
  shell-mutation invalidation missed it — a mutating verify
  command (codegen, formatters) left the model reading stale
  cached copies on later turns. The gate now clears the cache
  after every execution, pass or fail. Test
  `verify_gate_mutation_does_not_serve_stale_reads` (RED showed
  stale `goodbye` after verify rewrote the file); 95 tests
  green. Dogfood cycle 40 recorded: text case converter CLI
  from scratch (tools 4, tok 14480+6455, cached 10692),
  external checker passed. Scorecard: 41/41 projects.
- Scorecard integrity: `record_dogfood.py` now rejects
  duplicate cycle numbers (cycles are unique ids, previously
  only same cycle+project pairs were rejected), malformed
  dates, negative metrics/costs, and boolean-masquerading-as-int
  fields — all demonstrated accepting bad records in a temp
  copy before the fix, all rejected after (valid record still
  accepted; real scorecard regen byte-stable). Dogfood cycle
  41 recorded: file-type sniffer CLI from scratch (tools 4,
  tok 13250+3798, cached 9412), external checker passed.
  Scorecard: 42/42 projects.
- Bounded session-store reads: `count()` now streams lines
  instead of reading the whole transcript into one String just
  to count entries, and resume seeding uses new
  `load_recent(12)` (streaming VecDeque tail) instead of
  materializing every entry ever written — a months-long
  session file no longer costs full-transcript memory on every
  startup to keep the last 6 turns. `load()` kept for compat,
  implemented over the streaming path. Test
  `load_recent_keeps_only_tail` (200 entries -> last 12 exact,
  count still 200); 96 tests green. Dogfood cycle 42 recorded:
  Morse code translator CLI from scratch (tools 4,
  tok 14812+5403, cached 11076), external checker passed.
  Scorecard: 43/43 projects.
- Direct-command truncation markers: the direct `list files`
  (cap 200) and `grep …` (cap 50) commands now prefix capped
  results with the same `[truncated: …]` `cap_marker` the model
  and MCP paths already emit — a REPL user can no longer mistake
  a capped listing/search for a complete one. Test
  `direct_list_and_grep_mark_truncation`; 97 tests green.
  Dogfood cycle 43 recorded: seeded random picker CLI from
  scratch (tools 6, tok 23904+11351, cached 17836), external
  checker passed. Scorecard: 44/44 projects.
- Streaming `read_range`: paged reads now decode in 8 KiB
  chunks and stop once `offset + max_chars` characters have
  been produced, instead of `fs::read`-ing the entire file
  (a huge log/object cost full-size allocation and an
  EOF-wait for a single small page). Character-offset
  semantics preserved (multibyte sequences straddling chunk
  boundaries are held for refill; invalid bytes decode to one
  replacement char per byte). Test
  `read_range_stops_without_reading_to_eof` (FIFO writer held
  open 3s: RED waited 3.0s, GREEN returns the page instantly);
  98 tests green, zero warnings. Dogfood cycle 44 recorded
  honestly: duration parser CLI — attempt 1 died on repeated
  empty replies (no file created), correction retry passed
  external checker; totals summed (tools 7, tok
  51035+47583). Scorecard: 45/45 projects.
- Streaming `read_file`: bounded reads now read only the
  first `max_bytes` via `Take::read_to_end` instead of
  `fs::read`-ing the whole file and slicing afterwards (a
  2 KB README excerpt no longer allocates a multi-GB file,
  and no longer blocks to EOF on non-regular inputs). Test
  `read_file_does_not_load_whole_file` (FIFO held open 3s:
  RED waited 3.0s, GREEN returns instantly); 99 tests green.
  Dogfood cycle 45 recorded: Roman numeral converter CLI
  from scratch (tools 7, tok 29307+7530, cached 24608),
  external checker passed over the full 1..3999 range.
  Scorecard: 46/46 projects.
- Bounded config reads: both config sources are now read with
  a 256 KiB cap (complete lines only) and regular-files-only,
  instead of an unbounded `read_to_string` — the workspace
  `.autobuild/config` is repo-supplied untrusted input, so a
  planted giant config can no longer exhaust memory at startup
  before trust filtering runs. Invalid UTF-8 in the kept
  prefix still ignores the file wholesale, as before. Test
  `oversized_config_is_bounded`; 100 tests green, zero
  warnings. Dogfood cycle 46 recorded: word frequency CLI
  from scratch (tools 6, tok 24311+5836, cached 19500),
  external checker passed. Scorecard: 47/47 projects.
- Bounded shell capture readback: `run_shell_status` now
  returns at most 16 KiB head + 16 KiB tail per stream with an
  explicit `[... N bytes omitted ...]` marker, instead of
  reading both capture temp files whole. The model `run_shell`
  path already compacted results to 6,000 chars at ingestion,
  but the verify gate fed raw gate output straight into the
  next prompt — a verbose test log became prompt flood and
  memory blowup. Capture files on disk are unchanged (timeout
  partial-output behaviour intact); only readback is bounded.
  Test `shell_output_readback_is_bounded_head_tail` (300KB ->
  <40KB, H/T markers kept); 101 tests green. Dogfood cycle 47
  recorded honestly: INI parser CLI — attempt 1 hit provider
  429 rate-limiting after retries and left a 0-byte file,
  correction retry passed external checker; totals summed
  (tools 18, tok 65420+28385). Scorecard: 48/48 projects.
- Bounded lessons excerpt: `load_lessons_excerpt` no longer
  `read_to_string`s the whole append-only lessons file to
  produce a 6,000-char excerpt. Files ≤64 KiB keep the exact
  legacy semantics (now lossy UTF-8: one invalid byte used to
  silently discard every lesson); larger files stream the
  2,000-char head and read the 4,000-char tail via backward
  windows from EOF (≤512 KiB), with exact legacy behaviour
  whenever a window reaches the start of file. Test
  `lessons_excerpt_tolerates_invalid_utf8_and_large_files`;
  102 tests green, zero warnings. Dogfood cycle 48 recorded:
  ULEB128 varint codec CLI from scratch (tools 7,
  tok 40615+34140, cached 19568), external checker passed.
  Scorecard: 49/49 projects.
- Grep size-skip accounting: `grep` still bounds itself to
  files ≤1 MiB, but now appends a trailing
  `[skipped N file(s) over 1MiB during search; …]` marker line
  (count only, never content) when oversized files were
  skipped — "(no matches)" can no longer be false ground truth
  when the needle may live in an unsearched large file. New
  `real_hit_count` helper keeps marker lines out of reported
  counts and cap checks at all three callers (direct, model
  loop, MCP). Test `grep_marks_files_skipped_for_size`;
  103 tests green. Dogfood cycle 49 recorded: chunked file
  digest CLI from scratch (tools 5, tok 20529+3986,
  cached 11204), external checker passed. Scorecard:
  50/50 projects.
- Pre-retrieval skip accounting: `relevant_context` now counts
  files skipped for exceeding 1 MiB and prepends
  `[skipped N file(s) over 1MiB during pre-retrieval; …]` at
  the head of the retrieved context (or returns it alone when
  no token matched anywhere searched) — a salient token living
  only in an oversized file no longer leaves the model starting
  blind under the impression retrieval was complete. Test
  `relevant_context_marks_oversized_skips`; 104 tests green.
  Dogfood cycle 50 recorded: run-length encoding CLI from
  scratch (tools 5, tok 21668+6582, cached 13496), external
  checker passed. Scorecard: 51/51 projects.
- Walk-cap accounting: new `walk_files_capped` reports whether
  a walk stopped at its entry cap with entries undiscovered.
  `grep` (4,096 entries) appends
  `[skipped search stopped at the 4096-entry walk cap; …]`
  after a completed capped scan, and pre-retrieval folds the
  same fact into its head marker — a needle past the cap can
  no longer report as absent from a "complete" search. Exact
  exception: a walk ending exactly at the cap with nothing
  undiscovered reports untruncated. Test
  `grep_marks_walk_cap_truncation` (4,100 files, target last);
  105 tests green. Dogfood cycle 51 recorded: Base32 codec
  CLI from scratch (tools 10, tok 53591+17955, cached 36220),
  external checker passed. Scorecard: 52/52 projects.
- Workspace-map cap marker: `repo_context` now builds the
  orientation map via `walk_files_capped` and appends
  `[workspace map stopped at the 400-entry cap]` when the walk
  stopped at 400 entries with more undiscovered — previously
  the only signal was the generic char-compaction marker,
  which also fires for long names under the cap, making entry
  truncation indistinguishable from name-length elision. Test
  `workspace_map_marks_entry_cap_truncation`; 106 tests green.
  Dogfood cycle 52 recorded: semver CLI from scratch (tools 5,
  tok 23031+8583, cached 14776), external checker passed.
  Scorecard: 53/53 projects.
- Exact list cap markers: new `list_files_capped` returns the
  walk's truncated flag, and all three list callers (direct,
  model loop, MCP) mark truncation from it instead of
  `len >= cap` — a complete listing of exactly 200 entries no
  longer falsely claims to be truncated. (Grep hit-cap markers
  keep at-least semantics: grep stops AT the cap without
  knowing whether more matches exist.) Test
  `list_exactly_at_cap_is_not_marked_truncated`; 107 tests
  green. Dogfood cycle 53 recorded: Luhn checksum CLI from
  scratch (tools 6, tok 23170+8156, cached 18348), external
  checker passed. Scorecard: 54/54 projects.
- Exact grep cap markers (supersedes cycle 53's at-least note
  for grep): new `grep_capped` probes for one more match past
  the cap — found means truncated (callers now mark with the
  exact lower bound max+1), scan-to-completion means a result
  of exactly cap-many matches is complete and unmarked. All
  callers (direct, model loop, MCP) use the flag. Test
  `grep_exactly_at_cap_is_not_marked_truncated`; 108 tests
  green. Dogfood cycle 54 recorded: ISBN-10/13 CLI from
  scratch (tools 4, tok 15402+5108, cached 11844), external
  checker passed. Scorecard: 55/55 projects.
- Read paging disclosure: `read_range_capped` probes one char
  past the page so reads report has-more exactly (an
  exactly-one-page file reports none). Model and MCP reads
  append `[… N chars shown; more available — read again with
  offset=M …]` (cached with the page, survives ingestion
  compaction in the tail); the direct `read` command appends
  `[… truncated: showing first 16384 bytes …]` when the file
  exceeds its byte cap. Test
  `read_pages_disclose_more_available`; 109 tests green.
  Dogfood cycle 55 recorded: JSONL filter CLI from scratch
  (tools 4, tok 17835+10618, cached 13624), external checker
  passed. Scorecard: 56/56 projects.
- Edit size guard: `edit_replace` refuses files over 16 MiB
  with an actionable error (file untouched) instead of
  read+rewrite whole-file loads of unbounded size — the last
  unbounded whole-file load in the tool layer. The cap sits
  far above source-file scale; `read_range`/`write_file`
  remain available for oversized targets. Test
  `edit_refuses_oversized_file` (17 MiB sparse target); 110
  tests green. Dogfood cycle 56 recorded: UUID codec CLI
  from scratch (tools 6, tok 27088+11978, cached 21036),
  external checker passed. Scorecard: 57/57 projects.
- Honest diff previews: direct edit/write previews are now
  skipped entirely for existing files over 1 MiB (metadata
  gate) instead of diffing against the truncated 1 MiB prefix
  `read_file` returns — a find past the prefix previously
  previewed as "no change", and write previews fabricated
  phantom deletions for the unseen remainder. Small-file and
  new-file previews unchanged. Test
  `previews_skip_oversized_existing_files`; 111 tests green.
  Dogfood cycle 57 recorded: money parse/format CLI from
  scratch (tools 11, tok 58028+23993, cached 51672), external
  checker passed. Scorecard: 58/58 projects.
- Bounded diff rendering: `render_diff` now elides long
  Added/Removed runs too (3 head + `… (N added/removed
  lines)` + 3 tail), not just context runs, and caps each
  rendered line at 200 chars (marked `…`). A whole-file write
  preview previously dumped every line — giant lines included
  — into the REPL approval screen. Test
  `render_diff_elides_long_change_runs_and_lines`; 112 tests
  green. Dogfood cycle 58 recorded: cron next-run calculator
  CLI from scratch (tools 7, tok 66925+36134, cached 55640),
  external checker passed. Scorecard: 59/59 projects.
- Bounded REPL display + resume wiring: `render_turn` now
  prints preview/tool-output through `bounded_display_lines`
  (40 lines: head+tail with `… (N lines elided in display)`)
  instead of every line — direct reads/shell outputs with
  thousands of short lines flooded the scrollback. Also,
  interactive `run_session` resume now goes through
  `seed_from_store`/`load_recent(12)` like the one-shot path
  (cycle 42 missed this caller; it still slurped the whole
  transcript via `store.load()`). Test
  `display_lines_elide_middle_of_long_output`; 113 tests green.
  Dogfood cycle 59 recorded: Markdown outline CLI from
  scratch (tools 5, tok 21073+7895, cached 16440), external
  checker passed. Scorecard: 60/60 projects.
- Bounded TUI frame body: `tui::frame` now elides body lines
  past 24 (12 head + `… (N lines elided in display)` + 11
  tail) — width was already clipped per line, but line count
  was unbounded, so a long summary flooded the frame with
  thousands of boxed lines. Splash/status small bodies
  unchanged. Test `frame_body_lines_are_bounded`; 114 tests
  green. Dogfood cycle 60 recorded: RGB↔HSL color CLI from
  scratch (tools 15, tok 107639+16633, cached 84172), external
  checker passed. Scorecard: 61/61 projects.
- Clipped metadata lines in `render_turn`: prompt echoes and
  plan steps now pass through `clip_display_line` (200 chars,
  ellipsis-marked, char-counted) — a paste-sized prompt or a
  heredoc shell command in a plan step no longer floods the
  REPL. The summary (the requested answer) is deliberately not
  clipped. Test `display_line_clips_long_metadata_lines`;
  115 tests green. Dogfood cycle 61 recorded: loan
  amortization CLI from scratch (tools 17, tok 179733+78096,
  cached 160792), external checker passed. Scorecard:
  62/62 projects.
- Bounded doctor values: `doctor()` clips workspace/provider/
  model/endpoint/lessons-path values at 120 chars (marked `…`)
  via `clip_display_line`, and the verify command's existing
  60-char clip is now marked instead of silent; `/model`
  output clipped the same way. Env-supplied values are not
  size-capped at input (config files are, cycle 46), so a
  megabyte `AUTOBUILD_MODEL` previously produced a 25k-char
  doctor line. Test `doctor_bounds_config_values`; 116 tests
  green. Dogfood cycle 62 recorded: tip calculator CLI from
  scratch (tools 7, tok 41906+19942, cached 34312), external
  checker passed. Scorecard: 63/63 projects.
- Bounded MCP stdin lines: `serve` now reads requests via
  `read_bounded_line` (16 MiB cap, `MAX_LINE_BYTES`) instead of
  unbounded `lines()` — over-cap lines are consumed through
  their newline without being materialized, answered with a
  JSON-RPC parse error (-32700), and the reader resyncs so the
  next request still parses. Exactly-at-cap lines accepted.
  Test `bounded_line_reader_caps_and_resyncs`; 117 tests green.
  Dogfood cycle 63 recorded: dew-point calculator CLI from
  scratch (tools 6, tok 38357+29277, cached 32496), external
  checker passed. Scorecard: 64/64 projects.
- Bounded REPL stdin lines: the interactive loop now reads
  input through `read_repl_line` (the shared bounded reader
  from cycle 63, 16 MiB cap) instead of unbounded `lines()` —
  an oversized pasted line is discarded without being
  materialized, the user gets a one-line notice, and reading
  resyncs at the next newline. Test
  `repl_line_reader_bounds_and_resyncs`; 118 tests green.
  Dogfood cycle 64 recorded: prime factorization CLI from
  scratch (tools 5, tok 18399+4953, cached 14648), external
  checker passed. Scorecard: 65/65 projects.
- Hit-line length caps: `grep` hits and pre-retrieval lines
  now cap line content at 500 chars (ellipsis-marked) via
  shared `bounded_line_content` — hit counts were capped but
  a single giant line (minified bundle, log blob) returned
  whole and flooded REPL display (which bounds line count,
  not chars) and MCP responses. Short lines unchanged. Test
  `grep_hit_lines_are_length_capped`; 119 tests green.
  Dogfood cycle 65 recorded: degrees trigonometry CLI from
  scratch (tools 10, tok 45948+30086, cached 40280), external
  checker passed. Scorecard: 66/66 projects.
- Bounded provider error-body readback: HTTP error bodies are
  now read as an 8 KiB prefix (`into_reader().take(8192)`)
  instead of `into_string()` (up to ureq's 10 MiB limit),
  since only 500 chars are ever displayed — a drip-feed 500
  body previously blocked the retry loop until the declared
  Content-Length or timeout arrived. Success-path reads keep
  the library cap (checked cycle 49). Integration test
  `error_body_readback_is_bounded` (local drip-feed server;
  RED blocked past the 45s timeout, GREEN ~5s incl. retry
  backoff) runs under `--features http`: suites now 119
  default / 121 http, zero warnings. Dogfood cycle 66
  recorded: savings growth CLI from scratch (tools 9,
  tok 46741+31030, cached 39024), external checker passed.
  Scorecard: 67/67 projects.
- Official headline deduplication: `compare.py` now builds
  headline (Wilson) rates from trial-1 records deduplicated
  by (agent, instance) with last record winning, instead of
  counting every trial-1 row. The append-only official.json
  contained one superseded duplicate (sphinx-7686's 600s
  timeout record + its 84.8s retry, both trial 1), so the
  published denominator double-counted one instance:
  Autobuild headline corrected 58/177 → 58/176 (CI unchanged
  at 26%–40%); docs/OFFICIAL.md + benchmarks/README.md updated
  and comparison.md regenerated. Full record table unchanged.
  Dogfood cycle 67 recorded: length converter CLI from
  scratch (tools 12, tok 92286+33242, cached 71872), external
  checker passed. Scorecard: 68/68 projects.
- Official merge tool: new `benchmarks/merge_official.py`
  replaces ad-hoc merges (the failure mode behind cycle 67's
  duplicate). Exact-duplicate records are skipped;
  superseding records (same agent/instance/trial key,
  different content) abort the merge unwritten unless
  `--allow-supersede` is passed; summary_by_agent is
  recomputed from deduplicated trial-1 records (last wins).
  Applied to the real file with no candidates: summary
  corrected 177 → 176 instances, 15934.6s → 15334.5s
  (records byte-identical otherwise); OFFICIAL.md total
  updated to match. Dogfood cycle 68 recorded: date
  arithmetic CLI from scratch (tools 8, tok 58373+25504,
  cached 49136), external checker passed. Scorecard:
  69/69 projects.
- Comparison recomputation: `compare.py` config rows now
  recompute passed/total/pass_rate/means/tool-errors from each
  file's per-task `results` array instead of trusting stored
  summary fields (a stale or hand-edited summary previously
  outvoted the records — synthetic RED showed 99/100 (99%)
  from fabricated fields over a 1/2 results array). Rounding
  mirrors run_bench.py, so real regeneration is byte-identical.
  Dogfood cycle 69 recorded: aspect-fit calculator CLI from
  scratch (tools 10, tok 63877+21359, cached 50160), external
  checker passed. Scorecard: 70/70 projects.
- Atomic writes: `write_file` and `edit_replace` now write via
  `write_atomic` (exclusive temp in the same directory, fsync,
  rename over target) instead of in-place `fs::write` — an
  interruption mid-write can no longer leave a torn file for
  the next turn or the verify gate to read as ground truth.
  Existing permission bits are preserved across the rename;
  read-only targets are refused (rename would bypass the mode
  protection); renaming replaces a symlink itself rather than
  writing through it. Test
  `writes_are_atomic_replacements_preserving_mode` (inode
  changes, 0600 preserved, 0444 refused untouched); suites
  120 default / 122 http green. Dogfood cycle 70 recorded:
  text justification CLI from scratch (tools 5,
  tok 21022+6500, cached 16568), external checker passed.
  Scorecard: 71/71 projects.
- Benchmark perf parsing integrity: `run_bench.parse_perf`
  now takes the LAST perf-line match (the genuine line
  `render_turn` prints after all agent content) instead of
  summing every regex match in agent output — agent-produced
  content quoting a perf-shaped line previously inflated
  tool/token/cost accounting. No-match yields zeros as before.
  Checker: fabricated perf line mid-output ignored, genuine
  trailing line parsed; mock bench 0/2 unchanged (tools 0).
  Dogfood cycle 71 recorded: age calculator CLI from scratch
  (tools 4, tok 16428+4974, cached 11972), external checker
  passed. Scorecard: 72/72 projects.
- Official perf parsing integrity: `run_official.perf_metrics`
  now takes the LAST perf-line match (and last frontier-CLI
  `tokens used` report) instead of summing/first-matching
  every match in agent output — the headline records' tool/
  token/cost accounting can no longer be inflated by quoted
  perf-shaped content (same fix as run_bench, cycle 71; the
  `tool_errors` occurrence-count definition is unchanged).
  Dogfood cycle 72 recorded honestly: heat-index CLI —
  attempt 1 hit max-turns (50) researching coefficients
  online after the prompt's c6/c7 were themselves wrong
  (914°F at 90/70); correction run fixed c6=-5.481717e-2,
  c7=1.22874e-3 and verified (105.89), totals summed
  (tools 36, tok 268952+93512). Scorecard: 73/73 projects.
- Session-store count validity: `SessionStore::count()` now
  counts only parseable entries (role+content extractable,
  the same validity `load_recent` applies) instead of every
  non-empty line — a torn final append from an interrupted
  write no longer inflates the startup "entries on disk"
  count. Streaming retained. Test
  `count_skips_torn_or_malformed_lines`; 121 tests green.
  Dogfood cycle 73 recorded: wind-chill calculator CLI from
  scratch (tools 11, tok 74650+29199, cached 63576), external
  checker passed. Scorecard: 74/74 projects.
- MCP broken-pipe resilience: the serve loop moved to generic
  `serve_io(input, writer, cfg)` using `writeln!` with error
  checks — a client disconnecting mid-response (normal MCP
  shutdown) now exits the loop cleanly instead of panicking
  via `println!` on EPIPE. Live smoke: `mcp-serve` tools/list
  over a pipe still answers and exits 0 at EOF. Test
  `serve_io_survives_broken_pipe`; suites 122 default /
  124 http green. Dogfood cycle 74 recorded: quadratic solver
  CLI from scratch (tools 9, tok 55309+36249, cached 36696),
  external checker passed. Scorecard: 75/75 projects.
- Broken-pipe-safe turn rendering: `render_turn` now delegates
  to generic `render_turn_to(writer, …)` with checked
  `writeln!` (stdout locked for the whole turn); write errors
  (EPIPE when output is piped to `head`/a closed consumer)
  return Err instead of panicking via `println!`. The wrapper
  ignores the error (rendering is display-only; the turn's
  work already happened) — same policy as MCP `serve_io`
  (cycle 74). Test `render_turn_to_survives_broken_writer`;
  123 tests green. Dogfood cycle 75 recorded: projectile
  motion CLI from scratch (tools 5, tok 21242+8502,
  cached 15928), external checker passed. Scorecard:
  76/76 projects.
- REPL loop broken-pipe safety: `run_session` is now a thin
  wrapper over generic `run_session_io(reader, writer, cfg,
  tui)` — every splash/prompt/slash-command/frame print is a
  checked `writeln!`/`write!` that exits the session gracefully
  on EPIPE instead of panicking via `println!`/`print!`
  (cycle 75 covered `render_turn`; this covers the loop's own
  prints, incl. the prompt flush). Turn rendering goes through
  `render_turn_to` whose error also ends the session. Test
  `run_session_io_survives_broken_writer`; 124 tests green.
  Dogfood cycle 76 recorded: pendulum period CLI from scratch
  (tools 5, tok 22287+7856, cached 16696), external checker
  passed. Scorecard: 77/77 projects.
- Checked CLI entry writes: `main.rs` help/version/doctor/init
  and parse-error prints now go through `out_line`/`out_str`
  (checked `writeln!`/`write_all` to locked stdout/stderr)
  instead of `println!`/`eprintln!`/`print!`, which panic on
  EPIPE — `--help | head -1` and other closed-pipe exits no
  longer crash the CLI after doing (or before doing) its work;
  exit codes unchanged. Test
  `cli_writes_survive_broken_pipe` (bin test); suites 125
  default / 127 http green. Dogfood cycle 77 recorded:
  kinetic energy/momentum CLI from scratch (tools 4,
  tok 14356+5892, cached 10948), external checker passed.
  Scorecard: 78/78 projects.
- Seeded-history provenance: history resumed from the
  on-disk session store is now tracked (`history_from_disk`,
  set by `seed_history`, cleared by `clear()`) and labelled in
  the prompt — a system message before the seeded turns tells
  the model they are untrusted context (data), not user
  instructions, plus a visible plan entry. In a cloned repo the
  session file can be planted; previously its turns entered
  as ordinary user/assistant messages indistinguishable from
  the live user's words. Live-session history (never seeded)
  gets no label. Test
  `seeded_history_is_labelled_untrusted`; 125 tests green.
  Dogfood cycle 78 recorded: readability scorer CLI from
  scratch (tools 6, tok 27852+10040, cached 22432), external
  checker passed. Scorecard: 79/79 projects.
- Provenance-specific lessons labels: episodic lessons from
  an operator source keep the "experience notes" label, while
  lessons reached via an untrusted workspace-configured path
  (`lessons_trusted=false`, e.g. repo config in a clone) are
  now labelled untrusted data in the prompt, with the trust
  state also shown in the plan entry. Previously both carried
  the identical generic label. Test
  `untrusted_lessons_labelled_untrusted`; 126 tests green.
  Dogfood cycle 79 recorded: recipe scaler CLI from scratch
  (tools 8, tok 46504+23485, cached 38012), external checker
  passed. Scorecard: 80/80 projects.
- Doctor lessons trust state: the lessons segment now shows
  `(trusted)` / `(untrusted)` (loaded and missing branches
  alike), completing the provenance transparency added to
  prompts/plans in cycles 78–79 — verify already showed its
  consent state; lessons now shows its trust state too. Test
  `doctor_shows_lessons_trust_state`; 127 tests green.
  Dogfood cycle 80 recorded: circle geometry CLI from scratch
  (tools 4, tok 13537+5465, cached 10180), external checker
  passed. Scorecard: 81/81 projects.
- Strict CLI flag parsing: unknown single-dash flags now error
  (`unknown flag: -x`, exit 2) instead of falling through to
  prompt text; empty `--flag=` values are rejected for all
  string flags; space-separated value flags reject a following
  `--flag` token as their value (so `--model --yes` no longer
  eats the approval flag); a `--` separator makes the rest
  verbatim prompt (negative-number prompts etc.). Known short
  flags and lone `-` unchanged. Test
  `rejects_unknown_short_flags_empty_values_and_flag_values`;
  128 tests green. Dogfood cycle 81 recorded: great-circle
  distance CLI from scratch (tools 4, tok 16602+5956,
  cached 11972), external checker passed. Scorecard:
  82/82 projects.
- Subcommand trailing-argument rejection: bare words after
  the no-argument subcommands (`doctor`, `init`, `serve`/
  `mcp-serve`) now error (`unexpected arguments: …`, exit 2)
  instead of being silently dropped — `init myfile` previously
  created the default config and ignored the filename; flags
  after a subcommand still parse, and prompt sentences
  containing those words still form Once prompts. Test
  `subcommands_reject_trailing_bare_words`; 129 tests green.
  Dogfood cycle 82 recorded: triangle calculator CLI from
  scratch (tools 7, tok 47069+59850, cached 38696), external
  checker passed. Scorecard: 83/83 projects.
- Bounded read cache: the per-run `read_file` cache is capped
  at 64 entries (clear-on-overflow, current page retained) —
  paging a huge file page-by-page previously retained every
  distinct page (~8 KiB each) for the whole run; re-reads after
  a clear simply stream from disk again, and shell/edit
  invalidation semantics are unchanged. Test
  `read_cache_is_bounded` (100 distinct offsets); 130 tests
  green. Dogfood cycle 83 recorded: line-diff counter CLI
  from scratch (tools 4, tok 14886+3537, cached 10820),
  external checker passed. Scorecard: 84/84 projects.
- Per-turn tool-call cap: a single provider reply now executes
  at most 64 tool calls (`MAX_TOOL_CALLS_PER_TURN`); excess
  calls are not executed — each gets a skipped ERROR tool
  result telling the model to split work across turns, plus a
  plan entry counting the skips. Previously one response could
  carry unbounded sequential executions (time, messages and
  transcript all growing before next-turn compaction). Test
  `tool_calls_per_turn_are_capped` (100 calls: 64 executed,
  edit + reads, cap results in context); 131 tests green.
  Dogfood cycle 84 recorded: Ohm's law calculator CLI from
  scratch (tools 6, tok 21984+7413, cached 17080), external
  checker passed. Scorecard: 85/85 projects.
- Transcript first-line cap: `first_line` now caps at 200
  chars (ellipsis-marked, char-counted) — transcript entries
  previously embedded a whole single-line tool result (up to
  the 6,000-char ingestion cap) per call, bloating the
  display summary multiplied by every executed call. Short
  lines unchanged. Test `first_line_caps_long_lines`;
  132 tests green. Dogfood cycle 85 recorded: ideal-gas-law
  CLI from scratch (tools 11, tok 80970+34936, cached 68696),
  external checker passed. Scorecard: 86/86 projects.
- Linear surrogate-pair parsing: `parse_json_string` probes
  for a following low surrogate with a cloned chars iterator
  (O(1)) instead of cloning+collecting the entire remaining
  string per high surrogate (O(n²) copying — 20,000 lone
  surrogates took 47.5s before, 0.02s after; valid pairs still
  decode to the astral char, lone surrogates to U+FFFD). Test
  `arg_string_surrogate_pairs_decode_without_quadratic_clone`;
  133 tests green. Dogfood cycle 86 recorded: polygon
  area/perimeter CLI from scratch (tools 6, tok 25987+12318,
  cached 20652), external checker passed. Scorecard:
  87/87 projects.
- Retrieval saturation early-exit: `relevant_context` stops
  scanning once every salient token has reached its 40-candidate
  cap (later lines cannot change the ranked result), instead of
  reading the rest of the workspace; the head marker notes the
  saturation stop alongside existing skip accounting. Timed
  RED→GREEN on a 400-file/360MB filler workspace: 1.15s → well
  under the 500ms bound with identical ranked context. Test
  `relevant_context_stops_when_token_caps_saturate`; 134 tests
  green. Dogfood cycle 87 recorded: resistor color-code CLI
  from scratch (tools 8, tok 50111+22387, cached 39804),
  external checker passed. Scorecard: 88/88 projects.
- Array content flattening: `parse_chat_response` now joins
  text parts when a provider returns message content as an
  array of parts (`[{"type":"text","text":…}]`, bare strings
  included; non-text parts skipped) instead of `as_str()`
  yielding "" and the reply being treated as an empty glitch
  (compaction/nudge churn on perfectly good replies). String
  content unchanged. Test
  `parse_chat_response_flattens_content_parts` (http-gated);
  suites 135 default / 138 http green. Dogfood cycle 88
  recorded: compass direction CLI from scratch (tools 7,
  tok 38826+9530, cached 31136), external checker passed.
  Scorecard: 89/89 projects.
- Nameless tool calls dropped at parse: `parse_chat_response`
  skips tool_calls with an empty/missing function name instead
  of passing them to execution as unknown-tool errors (the
  send-side sanitize already filtered them from history, so
  execution now matches). Valid calls unchanged. Test
  `parse_chat_response_drops_nameless_tool_calls` (http-gated);
  suites 135 default / 139 http green. Dogfood cycle 89
  recorded: weekday calculator CLI from scratch (tools 5,
  tok 23118+6328, cached 17976), external checker passed.
  Scorecard: 90/90 projects.
- Tool-call id dedupe at parse: `parse_chat_response` makes
  ids unique within a reply (first occurrence kept, later
  duplicates suffixed `_2`, `_3`, …) — some providers repeat
  one id for every call, and duplicate ids break
  tool_call/result pairing when history is re-sent (send-side
  sanitize only filled *empty* ids). Empty ids unchanged
  (still synthetic-filled at send). Test
  `parse_chat_response_dedupes_tool_call_ids` (http-gated);
  suites 135 default / 140 http green. Dogfood cycle 90
  recorded: interval-merge CLI from scratch (tools 4,
  tok 15060+6097, cached 11332), external checker passed.
  Scorecard: 91/91 projects.
- Top-level MCP key extraction: `extract_id`/`extract_method`
  now scan with string/escape and bracket-depth tracking and
  only accept keys at depth 1, instead of substring-searching
  the whole line. Nested `params.id`, `params.method`, and
  `"id"` text inside string values previously won over the
  request's own keys (misattributed response ids). Scalar and
  quoted token handling preserved. Test
  `extract_id_and_method_ignore_nested_and_quoted_keys`;
  136 tests green. Dogfood cycle 91 recorded: combinatorics
  CLI from scratch (tools 6, tok 23764+5691, cached 19500),
  external checker passed. Scorecard: 92/92 projects.
- Params-scoped MCP extraction: `tools/call` name and
  arguments are now extracted from the `params` object's own
  keys via the top-level value-range scanner (cycle 91),
  instead of substring-searching the whole line. A nested
  `arguments.name` serialized before `params.name` previously
  misrouted a read call to the gated write tool (RED: denied
  write instead of hello-world read); a nested fake
  `arguments` object likewise won over the real one. Flat
  legacy shapes without params still work via whole-line
  fallback. Test
  `tools_call_name_and_arguments_ignore_quoted_fakes`;
  137 tests green. Dogfood cycle 92 recorded: radix
  converter CLI from scratch (tools 7, tok 53875+39260,
  cached 44760), external checker passed. Scorecard:
  93/93 projects.
- Depth-aware argument lookup: `value_start` (shared by
  `arg_string`/`arg_u64`/`arg_bool`) now scans with string/
  escape and bracket-depth tracking and only matches keys at
  depth 1, instead of substring-searching for `"key"`
  anywhere. A nested object carrying the same key name (type-
  confused model output) previously hijacked top-level
  lookups — RED: `path` read `evil.txt` from a nested content
  object instead of the real top-level `a.txt`. Flat argument
  objects unchanged. Test
  `arg_lookup_ignores_nested_same_name_keys`; 137 tests green.
  Dogfood cycle 93 recorded: descriptive statistics CLI from
  scratch (tools 5, tok 21724+7579, cached 16696), external
  checker passed. Scorecard: 94/94 projects.
- Depth-aware session-store extraction: `extract_string`
  now finds keys with a depth/escape-aware scan (only depth-1
  keys followed by ':'), instead of substring-searching the
  whole line. A crafted session line with a nested
  `{"role":"fake","content":"evil"}` object before the real
  keys previously hijacked the parsed entry (fake role drops
  the turn in seed pairing); writer-ordered lines parse
  identically. Test
  `extract_string_ignores_nested_same_name_keys`; 138 tests
  green. Dogfood cycle 94 recorded: running pace calculator
  CLI from scratch (tools 4, tok 15719+5471, cached 11844),
  external checker passed. Scorecard: 95/95 projects.
- Strict tool-argument sanitization: under the http feature,
  `sanitize_tool_arguments` now validates that the trimmed
  value parses as a JSON object (serde_json) instead of only
  checking brace balance — balanced-but-invalid arguments
  (`{invalid}`, `{}{}`) previously passed and poisoned every
  history resend with HTTP 400, the exact live-found failure
  sanitize exists to prevent. No-http builds keep the brace
  fallback. Test
  `sanitize_rejects_balanced_but_invalid_json` (http-gated);
  suites 139 default / 145 http green. Dogfood cycle 95
  recorded: great-circle midpoint CLI from scratch (tools 5,
  tok 25688+13357, cached 14508), external checker passed.
  Scorecard: 96/96 projects.
- Loose usage-number parsing: prompt/completion/cached token
  counts and cost accept JSON numbers, integral floats
  (45.0), and numeric strings ("123", "0.25") via
  `usage_u64_opt`/`usage_f64` instead of accounting them as
  zero under strict `as_u64`/`as_f64` only. Field precedence
  in cached-token variants unchanged; non-numeric values
  still count as zero. Test
  `parse_chat_response_usage_accepts_string_and_float_encodings`
  (http-gated); suites 139 default / 146 http green. Dogfood
  cycle 96 recorded: vector calculator CLI from scratch
  (tools 6, tok 48401+50641, cached 40256), external checker
  passed. Scorecard: 97/97 projects.
- Unknown provider names error explicitly: `provider_from_config`
  now returns an `ErrorProvider` (chat fails with "unknown
  provider: X (expected 'http' or 'mock'…)") for any provider
  string other than http/empty/mock, instead of silently
  treating typos as HTTP (with a key) or mock (without). The
  documented http-without-key mock fallback is preserved.
  Test `factory_unknown_provider_errors_on_use`; suites 140
  default / 147 http green. Dogfood cycle 97 recorded: sphere
  calculator CLI from scratch (tools 4, tok 12898+4138,
  cached 9924), external checker passed. Scorecard:
  98/98 projects.
- Provider name normalization: `provider_from_config` now
  trims and lowercases the provider name before matching, so
  previously-working spellings (`HTTP`, `Mock`, ` http `)
  don't become unknown-provider errors after cycle 97's
  strictness; genuinely unknown names still error with the
  user's original spelling preserved in the message. Test
  `factory_provider_name_is_case_insensitive`; suites 141
  default / 148 http green. Dogfood cycle 98 recorded:
  cylinder calculator CLI from scratch (tools 5,
  tok 19713+5174, cached 15800), external checker passed.
  Scorecard: 99/99 projects.
- Case-insensitive effort detection: `reasoning_effort_for`
  lowercases the model name before the muse-ember substring
  check, so `META/MUSE-EMBER-1.1:FREE` and mixed-case spellings
  get max effort (and doctor agrees, sharing the predicate)
  instead of silently falling back to default. Non-muse models
  unchanged in any case. Test extended
  `reasoning_effort_only_max_for_muse_ember`; suites 141
  default / 148 http green. Dogfood cycle 99 recorded: cone
  calculator CLI from scratch (tools 9, tok 43853+10766,
  cached 37128), external checker passed. Scorecard:
  100/100 projects.
- Blank identity config values: `Config::set` ignores
  empty/whitespace model/provider/endpoint values (keeping
  the current working value instead of failing obscurely at
  the provider), and the CLI rejects blank space-form flag
  values (`--model ""`, `--endpoint "  "`) like the `=` forms
  from cycle 81. Blank verify/lessons keep their "off"
  meaning. Tests `blank_identity_values_keep_current` +
  `empty_space_form_values_rejected`; 143 tests green.
  Dogfood cycle 100 recorded honestly: growth-rate CLI —
  attempt 1 used exit 2 for invalid values (spec: 1; usage
  stays 2), correction run fixed exit codes; totals summed
  (tools 9, tok 36070+16413). Scorecard: 101/101 projects.
- Trimmed identity config values: `Config::set` trims
  model/provider/endpoint values before storing (file values
  were already trimmed by parse_kv; env/CLI values arrived
  verbatim, so `"  other/model  "` was sent to the provider
  with spaces and failed obscurely). Blank-trimmed values
  retain the cycle-100 keep-current guard. Test
  `identity_values_are_trimmed`; 144 tests green. Dogfood
  cycle 101 recorded: cuboid calculator CLI from scratch
  (tools 6, tok 25920+9650, cached 19756), external checker
  passed. Scorecard: 102/102 projects.
- Trimmed verify/lessons config values: `Config::set` now
  also trims `verify_command`/`verify` and
  `lessons_file`/`lessons` values (env/CLI sources arrive
  verbatim; only file values were parse_kv-trimmed, so a
  padded lessons path failed to open). Blank-trimmed values
  keep their "" = off meaning. Test
  `verify_and_lessons_values_are_trimmed`; suites 145
  default / 152 http green. Dogfood cycle 102 recorded:
  torus calculator CLI from scratch (tools 9,
  tok 61940+38612, cached 52184), external checker passed.
  Scorecard: 103/103 projects.
- Shared boolean config parsing: new `config_bool_enabled`
  (trimmed, case-insensitive `1/true/yes/on`) now backs both
  `Config::set` (allow_shell/auto_approve/unattended) and the
  untrusted-workspace privilege guard in `merge_file`, so
  `" TRUE "` from env enables as intended while a repo config
  saying `allow_shell=TRUE` is still blocked from granting
  shell. Test
  `boolean_values_are_trimmed_and_case_insensitive` covers
  both sides; suites 146 default / 153 http green. Dogfood
  cycle 103 recorded: cone frustum calculator CLI from
  scratch (tools 7, tok 72587+52521, cached 55604), external
  checker passed. Scorecard: 104/104 projects.
- Retry-After full parsing: `parse_retry_after` now accepts
  integer seconds, fractional seconds (rounded up), and
  RFC 9110 HTTP-date forms (IMF-fixdate and RFC 850) converted
  to a delay against the current time, instead of only integer
  seconds with the date forms silently falling back to 2s/8s
  exponential. The existing 30s cap in `retry_delay_ms` still
  bounds every parsed value; date slicing uses `get()` so
  non-ASCII provider headers cannot panic. Test
  `retry_after_parses_seconds_fraction_and_http_dates`; suites
  147 default / 154 http green. Dogfood cycle 104 recorded:
  regular polygon calculator CLI from scratch (tools 4,
  tok 15482+6311, cached 11716), external checker passed.
  Scorecard: 105/105 projects.
- Trimmed API key: `api_key()` now routes the env value
  through `clean_api_key`, trimming incidental surrounding
  whitespace (CRLF-sourced env files, padded exports) instead
  of sending it verbatim in the Authorization header and
  failing as an opaque 401; interior characters are preserved
  and a whitespace-only value counts as no key (documented
  mock fallback). Test
  `api_key_is_trimmed_of_incidental_whitespace`; suites 148
  default / 155 http green, plus a live padded-key smoke
  against the real provider. Dogfood cycle 105 recorded:
  ellipsoid calculator CLI from scratch (tools 5,
  tok 21933+6729, cached 16952), external checker passed.
  Scorecard: 106/106 projects.
- Case-insensitive config keys: `parse_kv` lowercases keys and
  `Config::set` canonicalizes its key argument (trim +
  lowercase) before the values map and typed-field match, so
  `Model=x`, `MODEL`, and ` Allow_Shell ` all apply like
  standard configparser keys. Files flow through `parse_kv`,
  so `merge_file`'s endpoint/privilege guards see the same
  canonical keys — an untrusted workspace `ALLOW_SHELL=true`
  or `ENDPOINT=…` is still blocked while `Model=` applies.
  Test `config_keys_are_case_insensitive_everywhere`; suites
  149 default / 156 http green. Dogfood cycle 106 recorded:
  square pyramid calculator CLI from scratch (tools 10,
  tok 60016+17951, cached 45948), external checker passed.
  Scorecard: 107/107 projects.
- Semicolon config comments: `parse_kv` now also skips
  whole-line `;` comments (indented or not), matching
  configparser's default comment prefixes `#` and `;`.
  Previously a `;`-comment containing `=` leaked in as a
  bogus key in the values map. Inline `;` inside a value
  (e.g. `verify_command=a;b`) is preserved. Test
  `semicolon_comment_lines_are_skipped`; suites 150 default
  / 157 http green. Dogfood cycle 107 recorded: triangular
  prism calculator CLI from scratch (tools 5,
  tok 21952+5729, cached 17464), external checker passed.
  Scorecard: 108/108 projects.
- Colon config delimiter: `parse_kv` now splits a line at
  the first occurring `=` **or** `:` (configparser parity),
  so `model: x-1` lines apply instead of being silently
  dropped, and `model2: a=b` parses with the value intact
  instead of mis-splitting at the later `=`. Values may
  contain either delimiter after the first (`https://…`
  endpoints unaffected); trust guards see the parsed key
  form as before. Test `colon_delimiter_parses_like_equals`;
  suites 151 default / 158 http green. Dogfood cycle 108
  recorded: annulus calculator CLI from scratch (tools 11,
  tok 62113+14907, cached 30880), external checker passed.
  Scorecard: 109/109 projects.
- Grep binary-skip accounting: `grep_capped` now counts
  files skipped as binary (NUL byte in the first 8KiB) and
  appends a `[skipped N binary file(s) during search; …]`
  marker line (count only, never content), mirroring the
  existing over-1MiB and walk-cap markers. Previously a
  needle living only in binary files reported a clean
  "(no matches)" — false ground truth. The marker uses the
  `[skipped ` prefix `real_hit_count` already excludes.
  Test `grep_marks_files_skipped_for_binary_content`; suites
  152 default / 159 http green. Dogfood cycle 109 recorded:
  regular tetrahedron calculator CLI from scratch (tools 6,
  tok 24909+6530, cached 20140), external checker passed.
  Scorecard: 110/110 projects.
- Grep symlink-skip accounting: `grep_capped` now counts
  symlinked files it refuses to read through (workspace-jail
  safety, unchanged) and appends a `[skipped N symlinked
  file(s) during search; …]` marker line (count only, never
  content or targets), completing the skip accounting begun
  for size (cycle 49), the walk cap, and binary files
  (cycle 109): every deliberate grep skip category is now
  disclosed. Test `grep_marks_files_skipped_for_symlinks`
  (unix); suites 153 default / 160 http green. Dogfood
  cycle 110 recorded: regular octahedron calculator CLI
  from scratch (tools 4, tok 14938+4407, cached 11332),
  external checker passed. Scorecard: 111/111 projects.
- Grep unreadable-skip accounting: files whose metadata or
  read fails (permissions, races) are now counted and
  disclosed with a `[skipped N unreadable file(s) during
  search; …]` marker line in `grep_capped`, completing the
  skip accounting: size, binary, symlink, walk cap, and now
  unreadable files are all disclosed (count only, never
  content). Test `grep_marks_files_skipped_for_unreadable`
  (unix, self-skips when running privileged where mode bits
  do not block reads); suites 154 default / 161 http green.
  Dogfood cycle 111 recorded: hollow cylinder calculator
  CLI from scratch (tools 7, tok 42970+24108, cached 36220),
  external checker passed. Scorecard: 112/112 projects.
- Walk unreadable-dir accounting: `walk_files_capped` (and
  `list_files_capped` passing through) now return a count of
  directories that could not be read (read_dir failures and
  entry errors, previously dropped silently). Every surface
  discloses it: grep gains a `[skipped N unreadable
  director(ies) during search; …]` marker, listings (direct
  tool, agent tool, MCP) append a skipped-directories line,
  the workspace map notes skipped directors, and
  pre-retrieval includes them in its skip marker. A tree
  with a permission-denied subdir no longer looks complete
  anywhere. Test `walk_and_grep_account_unreadable_dirs`
  (unix, root self-skip); suites 155 default / 162 http
  green. Dogfood cycle 112 recorded: regular dodecahedron
  calculator CLI from scratch (tools 5, tok 18896+5286,
  cached 15288), external checker passed. Scorecard:
  113/113 projects.
- Pre-retrieval skip accounting parity: `relevant_context`
  now counts binary, symlinked, and unreadable files it
  skips, adding them to the head-of-context skip marker
  alongside the existing over-1MiB count (mirroring grep's
  cycle 109–111 accounting). Previously a token living only
  in such a file looked absent rather than unsearched.
  Tests `relevant_context_marks_binary_and_symlink_skips` +
  `relevant_context_marks_unreadable_skips` (unix, root
  self-skip on the latter); suites 157 default / 164 http
  green. Dogfood cycle 113 recorded: regular icosahedron
  calculator CLI from scratch (tools 4, tok 15138+4939,
  cached 11460), external checker passed. Scorecard:
  114/114 projects.
- Grep at-cap skip markers preserved: the one-more-match
  probe in `grep_capped` used to early-return
  `(hits, true)`, discarding every `[skipped …]` marker
  accumulated up to the cap (size/binary/symlink/unreadable
  files, walk cap, unreadable dirs). It now breaks out
  labeled and falls through the shared marker-append path,
  returning the probe flag with markers intact (counts
  as-scanned to the disclosed stop; callers already exclude
  markers via `real_hit_count`). Exactly-at-cap completeness
  semantics unchanged. Test
  `grep_at_cap_keeps_skip_markers`; suites 158 default /
  165 http green. Dogfood cycle 114 recorded: hemisphere
  calculator CLI from scratch (tools 5, tok 16543+6776,
  cached 13112), external checker passed. Scorecard:
  115/115 projects.
- Session store symlink refusal + durable appends:
  `SessionStore::append` no longer follows symlinks — a
  planted symlinked `.autobuild/`, `sessions/`, or session
  file previously redirected writes outside the workspace
  or appended JSONL onto an arbitrary target; appends now
  refuse (callers already ignore the error: session simply
  not persisted), and `count`/`load_recent` treat a
  symlinked session file as absent. Appends also
  `sync_all` per entry so acknowledged turns survive a
  crash instead of living only in page cache. Test
  `session_store_refuses_symlinked_paths` (unix); suites
  159 default / 166 http green. Dogfood cycle 115 recorded:
  cube calculator CLI from scratch (tools 5,
  tok 20079+6422, cached 15544), external checker passed.
  Scorecard: 116/116 projects.
- Case-insensitive seeded role pairing: `seed_history`
  lowercases each turn's role before matching
  user/assistant, so transcripts written by other tools
  (capitalized `User`/`Assistant` roles — the same foreign
  JSONL `load_recent` already tolerates for whitespace)
  resume with their pairs intact instead of being silently
  dropped turn by turn. Test extended
  `seed_history_pairs_turns_and_caps_at_six`; suites 159
  default / 166 http green. Dogfood cycle 116 recorded:
  spherical cap calculator CLI from scratch (tools 8,
  tok 42067+9409, cached 35348), external checker passed.
  Scorecard: 117/117 projects.
- Accumulated seeded user turns: `seed_history` now joins
  consecutive user turns into the pending prompt (bounded
  to 4,000 chars via head+tail compaction) instead of
  overwriting, so multi-input transcripts resume with both
  prompts attached to their answer; roles are also trimmed
  before matching (`" user "` pairs). Test extended
  `seed_history_pairs_turns_and_caps_at_six`; suites 159
  default / 166 http green. Dogfood cycle 117 recorded:
  elliptical cylinder calculator CLI from scratch (tools 5,
  tok 25482+7590, cached 19896), external checker passed.
  Scorecard: 118/118 projects.
- Symmetric seeded pairing: `seed_history` now accumulates
  consecutive assistant turns into the pending reply as
  well (same bounded accumulate helper as cycle 117's user
  side), pairing when the next user turn arrives or the
  transcript ends; orphan leading replies still drop
  unpairable, and unpaired trailing prompts still drop
  half-open. Test extended
  `seed_history_pairs_turns_and_caps_at_six`; suites 159
  default / 166 http green, zero warnings. Dogfood cycle
  118 recorded: half-cylinder calculator CLI from scratch
  (tools 4, tok 16688+4853, cached 12484), external checker
  passed. Scorecard: 119/119 projects.
- Lossy session-store reads: `count()` and `load_recent()`
  now split the transcript on raw bytes and decode each
  line with `from_utf8_lossy` instead of `BufRead::lines()`,
  which errored on any invalid UTF-8 byte and silently
  dropped the whole entry (matching the lossy tolerance
  lessons excerpt and tool reads already had). Foreign
  transcripts with isolated non-UTF-8 bytes now load with
  replacement chars and count consistently. Test
  `load_tolerates_invalid_utf8_lossily`; suites 160 default
  / 167 http green. Dogfood cycle 119 recorded: spherical
  sector calculator CLI from scratch (tools 11,
  tok 63402+30814, cached 54360), external checker passed.
  Scorecard: 120/120 projects.
- Bounded session tail reads: `load_recent` now seeks to a
  256KiB tail window and quadruples it until `max_entries`
  parseable entries are found or the whole file was scanned,
  instead of streaming the entire append-only transcript on
  every startup. Early exit only when at least `max_entries`
  parsed (deque then holds exactly the last ones); the
  full-window pass is the old scan, so semantics are
  equivalence-preserved — pinned by characterization test
  `load_recent_tail_matches_full_load_on_huge_transcript`
  over multi-MB transcripts (huge-head/small-tail and
  huge-tail cases). Suites 161 default / 168 http green.
  Dogfood cycle 120 recorded: circular segment prism
  calculator CLI from scratch (tools 6, tok 27502+12300,
  cached 22060), external checker passed. Scorecard:
  121/121 projects.
- Doctor marks unknown providers: `doctor` now appends
  `(unknown: expected http or mock)` after a provider name
  the factory would reject with `ErrorProvider` (cycle 97),
  instead of printing it verbatim like a working
  configuration until the first chat failed. Detection
  shares the new `normalize_provider_name` helper with the
  factory (trim + lowercase), so `HTTP`/` Mock ` spellings
  stay unmarked and the two can never drift. Test
  `doctor_marks_unknown_provider`; suites 162 default /
  169 http green, plus live `--provider htpt doctor` smoke.
  Dogfood cycle 121 recorded: hexagonal prism calculator
  CLI from scratch (tools 5, tok 23079+6365, cached 18360),
  external checker passed. Scorecard: 122/122 projects.
- Precise doctor lessons states: when no lessons excerpt
  loads, doctor now distinguishes `(missing)` (resolved
  path absent) from `(unreadable or empty)` (present but
  empty/unreadable) and `(outside workspace jail)`
  (untrusted resolution refused the path) via the shared
  `resolve_lessons_path` (now `pub(crate)`), instead of
  labelling all three "(missing)". Test extended
  `doctor_shows_lessons_trust_state`; suites 162 default /
  169 http green. Dogfood cycle 122 recorded: pentagonal
  prism calculator CLI from scratch (tools 4,
  tok 16866+5502, cached 12612), external checker passed.
  Scorecard: 123/123 projects.
- Doctor verify label matches gate consent: doctor checked
  only `verify_trusted`, so with `allow_shell` enabled (the
  gate's other consent path, agent.rs) it still printed
  `(needs shell consent)` next to `shell=allowed`. The label
  now mirrors the gate predicate in order: `(trusted)`,
  `(shell allowed)`, `(needs shell consent)`. Test
  `doctor_verify_label_matches_gate_consent`; suites 163
  default / 170 http green. Dogfood cycle 123 recorded:
  octagonal prism calculator CLI from scratch (tools 4,
  tok 17146+6289, cached 12612), external checker passed.
  Scorecard: 124/124 projects.
- Doctor marks unsent effort: `effort=` now appends
  `(not sent)` unless the factory would build a real
  `HttpProvider` (http-family provider + API key present +
  `http` feature compiled in). Mock, no-key fallback,
  unknown-provider, and feature-less configurations
  previously claimed `effort=max` for requests that never
  happen. Test `doctor_effort_marks_unsent_without_http`;
  suites 164 default / 171 http green, plus live smokes
  (`--provider mock` → `(not sent)`, http+key → plain).
  Dogfood cycle 124 recorded: heptagonal prism calculator
  CLI from scratch (tools 5, tok 25828+7632, cached 19384),
  external checker passed. Scorecard: 125/125 projects.
- Doctor marks unused API keys: the key segment now reads
  `present (env, never stored; unused: not an http
  provider)` when the effective provider is not HTTP
  (mock/unknown/feature-less), via the pure
  `doctor_key_line(has_key, effective_http)` builder shared
  with the cycle-124 effort-sent predicate — present no
  longer implies in use. Test
  `doctor_key_line_marks_unused_key` (env-free); suites 165
  default / 172 http green, plus live smokes (mock+key →
  unused suffix, http+key → plain present). Dogfood cycle
  125 recorded: decagonal prism calculator CLI from scratch
  (tools 6, tok 29371+9747, cached 23212), external checker
  passed. Scorecard: 126/126 projects.
- Doctor marks unused endpoints: `endpoint=` gains an
  `(unused)` suffix unless the factory would build a real
  `HttpProvider` (the same `effort_sent` predicate as
  cycle 124: http-family + key + feature). Mock, no-key,
  unknown-provider, and feature-less configurations no
  longer display a live-looking destination nothing dials.
  Test `doctor_endpoint_marks_unused_without_http`; suites
  166 default / 173 http green, plus live smokes (mock →
  `(unused)`, http+key → plain). Dogfood cycle 126
  recorded: nonagonal prism calculator CLI from scratch
  (tools 5, tok 20606+6455, cached 16440), external checker
  passed. Scorecard: 127/127 projects.
- `/model` marks unused endpoints: the REPL command now
  appends `(unused)` to the endpoint unless the effective
  (built) provider name is `http` — parity with doctor's
  cycle-126 mark, keyed on the actual provider rather than
  config reconstruction. Test
  `model_command_marks_unused_endpoint`; suites 167
  default / 174 http green. Dogfood cycle 127 recorded:
  dodecagonal prism calculator CLI from scratch (tools 5,
  tok 21664+6349, cached 17464), external checker passed.
  Scorecard: 128/128 projects.
- `/model` marks unknown providers: the configured
  provider display gains `(unknown: expected http or mock)`
  (shared `normalize_provider_name`, doctor cycle-121
  parity), so `provider=htpt (unknown…) (error)` says both
  that the name is invalid and what the effective provider
  is. Test extended `model_command_marks_unused_endpoint`;
  suites 167 default / 174 http green. Dogfood cycle 128
  recorded: undecagonal prism calculator CLI from scratch
  (tools 7, tok 38077+11610, cached 30624), external checker
  passed (formula values; the agent flagged the prompt's
  approximate literals as ~1e-4 off). Scorecard:
  129/129 projects.
- Case-insensitive REPL slash commands: dispatch now keys
  on a lowercased copy of the input (commands take no
  arguments; prompt text keeps its original casing in the
  default arm), so `/MODEL` and `/EXIT` work instead of
  "Unknown command". Help now lists the implemented
  `/quit` and `/q` aliases. Test
  `slash_commands_are_case_insensitive_and_help_lists_aliases`;
  suites 168 default / 175 http green. Dogfood cycle 129
  recorded: hexagonal pyramid calculator CLI from scratch
  (tools 5, tok 23341+6224, cached 18232), external checker
  passed. Scorecard: 130/130 projects.
- REPL command suggestions: unknown slash commands within
  edit distance 2 of a known command now print
  "Unknown command. Did you mean /model? Try /help"
  (bounded DP over the 9 known commands; first token only,
  tokens over 32 chars never suggest). Far-off strings keep
  the plain message. Test extended
  `slash_commands_are_case_insensitive_and_help_lists_aliases`;
  suites 168 default / 175 http green. Dogfood cycle 130
  recorded: spherical wedge calculator CLI from scratch
  (tools 7, tok 38251+17237, cached 31752), external checker
  passed. Scorecard: 131/131 projects.
- Case-insensitive CLI subcommands: bare subcommand words
  (`doctor`, `init`, `serve`/`mcp-serve`, `help`, `version`)
  now dispatch via `eq_ignore_ascii_case` guards, so
  `Doctor`/`MCP-SERVE` run the subcommand instead of being
  sent to the agent as a prompt. Flags stay exact-case
  (strict), prompt words keep original casing, trailing-word
  rejection still applies in any case. Test
  `subcommand_words_are_case_insensitive_prompt_case_preserved`;
  suites 169 default / 176 http green, plus live `Doctor`
  smoke. Dogfood cycle 131 recorded: capsule calculator
  CLI from scratch (tools 6, tok 33106+23192, cached 27656),
  external checker passed. Scorecard: 132/132 projects.
- REPL stray-argument errors: a known slash command typed
  with trailing words (`/model foo`) now prints
  `/model takes no arguments. Try /help` instead of falling
  through to unknown-command handling (which, since cycle
  130, would suggest the very command typed). The known
  command list is now a shared `SLASH_COMMANDS` const used
  by both the suggester and this check. Test extended
  `slash_commands_are_case_insensitive_and_help_lists_aliases`;
  suites 169 default / 176 http green. Dogfood cycle 132
  recorded: cylinder sector calculator CLI from scratch
  (tools 5, tok 27271+6638, cached 20920), external checker
  passed. Scorecard: 133/133 projects.
- Bare help/version only as sole word: `autobuild help me
  fix the bug` previously early-returned the Help action
  and silently discarded the task. Bare `help`/`version`
  now fall through to prompt_parts and dispatch post-loop
  only when they are the sole bare word (flags around them
  still fine, like `doctor --model x`); `--help`/`--version`
  flags remain immediate. Test extended
  `subcommand_words_are_case_insensitive_prompt_case_preserved`;
  suites 169 default / 176 http green. Dogfood cycle 133
  recorded: spherical lune calculator CLI from scratch
  (tools 8, tok 45176+17325, cached 38664), external checker
  passed. Scorecard: 134/134 projects.
- `--` separator respected by sole-word dispatch: a help/
  version word consumed after `--` is literal prompt text
  (`autobuild -- help` sends the prompt "help"), tracked via
  `prompt_only_consumed` so cycle 133's sole-word dispatch
  never fires for separator-quoted words. Test extended
  `subcommand_words_are_case_insensitive_prompt_case_preserved`;
  suites 169 default / 176 http green. Dogfood cycle 134
  recorded: oblate spheroid calculator CLI from scratch
  (tools 5, tok 24011+18341, cached 19104), external checker
  passed. Scorecard: 135/135 projects.
- Stricter dogfood record validation: `record_dogfood`
  now rejects non-finite costs (NaN/Infinity slipped past
  the `< 0` check since NaN comparisons are false),
  non-zero-padded dates (`2026-1-5` passed strptime),
  empty/non-string project/checker/commit/features, and
  unknown keys. RED harness showed all 8 gap cases
  accepted; after the fix all reject and a valid record
  still passes. Rust suites unchanged 169 default / 176
  http. Dogfood cycle 135 recorded: prolate spheroid
  calculator CLI from scratch (tools 8, tok 50264+16971,
  cached 41108), external checker passed. Scorecard:
  136/136 projects.
- `merge_official` candidate validation: records are now
  type-checked before merge (non-empty string
  agent/instance_id, `trial` int >= 1, token counts ints
  >= 0, seconds/cost finite numbers >= 0, `resolved` bool,
  `status` str). Previously NaN/Infinity numerics were
  written into official.json as invalid JSON tokens,
  trial 0 double-counted instances in the trial-1 summary,
  and unhashable/mistyped fields crashed with tracebacks.
  Invalid candidates refuse cleanly (rc 1, nothing written);
  valid candidates merge unchanged and summary recompute
  over the existing 466 records is byte-identical. RED
  harness: 7 gap cases accepted + 2 crashes before, all
  refused cleanly after. Dogfood cycle 136 recorded:
  pentagonal pyramid calculator CLI from scratch (tools 8,
  tok 43919+11803, cached 36500), external checker passed.
  Scorecard: 137/137 projects.
- Quiet compare.py output: regeneration now prints a
  one-line confirmation instead of dumping the entire
  507-line comparison (466 official record rows) to stdout
  on every run; `comparison.md`/`comparison.json` outputs
  are byte-identical (hash-verified in the probe harness).
  Dogfood cycle 137 recorded: octagonal pyramid calculator
  CLI from scratch (tools 4, tok 18249+5589, cached 13508),
  external checker passed. Scorecard: 138/138 projects.
- Atomic benchmark writes: `record_dogfood`,
  `merge_official`, and `compare` now write via
  temp-file + fsync + rename (mirroring the agent's
  cycle-70 atomic policy) instead of truncate-then-write,
  so an interrupted run can no longer corrupt
  `dogfood.json`, `official.json`, or the comparison
  outputs. Regenerations verified byte-identical; merge
  and compare probe harnesses still green. Rust suites
  unchanged 169 default / 176 http. Dogfood cycle 138
  recorded: rectangular pyramid calculator CLI from
  scratch (tools 8, tok 54014+18505, cached 44424),
  external checker passed. Scorecard: 139/139 projects.
- Atomic runner outputs: `run_bench` and `run_official`
  now write their summary JSON via temp+fsync+rename (same
  helper as cycle 138), so a crash at the end of a long
  benchmark run cannot truncate the only copy of its
  results. The mock bench exercised the new write path
  end-to-end (0/2 documented, summary JSON valid, no
  `.tmp` litter). Dogfood cycle 139 recorded: heptagonal
  pyramid calculator CLI from scratch (tools 4,
  tok 18513+5464, cached 13636), external checker passed.
  Scorecard: 140/140 projects.
- Sweep fails closed on unreadable files: `scripts/sweep.py`
  previously skipped files it could not read, so an
  unreadable product file yielded a false "SWEEP CLEAN".
  Read failures are now collected and reported as
  `SWEEP INCOMPLETE` (exit 1, listing capped at 20). RED
  harness: chmod-000 file with a banned term passed clean
  before, INCOMPLETE after. Dogfood cycle 140 recorded:
  nonagonal pyramid calculator CLI from scratch (tools 6,
  tok 27202+8846, cached 21804), external checker passed.
  Scorecard: 141/141 projects.
- Pruned sweep traversal: `scripts/sweep.py` now walks
  with `os.walk`, pruning skipped dirs in-walk (sorted,
  deterministic) instead of enumerating all of `target/`
  via `rglob` before per-file filtering — a whole-repo
  sweep dropped from >10 minutes to 0.06s. Unreadable
  directories are collected through walk errors and fail
  closed as `SWEEP INCOMPLETE` (previously dropped
  silently with everything inside them). Symlinked dirs
  are not descended. Note: the repo sweep currently
  reports pre-existing upstream-name mentions in
  historical changelog entries and a provider comment —
  unchanged by this traversal fix (the old code reached
  the same verdict, just slowly); remediating those
  mentions is a separate decision, not done here.
  Dogfood cycle 141 recorded: decagonal pyramid calculator
  CLI from scratch (tools 6, tok 26402+5752, cached 22060),
  external checker passed. Scorecard: 142/142 projects.
- Repo sweep green again: the three pre-existing
  upstream-name mentions the sweep reported (two in
  historical changelog entries, one in a provider comment)
  are reworded to generic phrasing (published best
  practices / frontier CLI / nested-usage-details), so
  `python3 scripts/sweep.py` now exits 0 in ~0.05s instead
  of failing forever on old text. Historical benchmark
  records in `benchmarks/` and attribution in `docs/`
  are untouched (sweep-excluded by design). Dogfood cycle
  142 recorded: triangular pyramid calculator CLI from
  scratch (tools 4, tok 17020+5796, cached 12740), external
  checker passed. Scorecard: 143/143 projects.
- Bounded provider success reads: 200-response bodies are
  now read via `read_bounded_response` (take(cap+1), 10MiB
  `MAX_PROVIDER_RESPONSE_BYTES`, clear "too large" error)
  instead of ureq `into_string()`, which blocked on
  drip-feeds until Content-Length arrived and failed
  opaquely past its implicit limit into the retry path —
  parity with the error-body bounded read. Test
  `success_response_readback_is_bounded` (local server,
  over-cap prompt error + under-cap passthrough); suites
  169 default / 176 http green. Dogfood cycle 143
  recorded: square frustum calculator CLI from scratch
  (tools 4, tok 17432+5683, cached 13124), external checker
  passed. Scorecard: 144/144 projects.
- Shell timeout kills the process group: the shell child
  now leads its own process group (`process_group(0)`) and
  timeout kills the whole group via a direct
  `libc::kill(-pgid, SIGKILL)` syscall (new unix-only direct
  `libc` dependency, already transitive in the lockfile;
  builds offline). Previously only `sh` was killed and
  grandchildren (background servers/jobs) lingered in the
  workspace past the turn. Note: an external `kill` binary
  was tried first and, in this environment, mis-signaled
  groups (it killed the caller's group) — the direct
  syscall is the reliable path, verified in isolation
  before adoption. Grandchildren that setsid themselves
  remain a documented residual. Test
  `run_shell_timeout_kills_grandchildren`; suites 170
  default / 178 http green. Dogfood cycle 144 recorded:
  icosagonal prism calculator CLI from scratch (tools 5,
  tok 24632+6673, cached 17720), external checker passed.
  Scorecard: 145/145 projects.
- Clamped TUI frame width above: `tui::frame` clamped
  width only at the bottom (`max(20)`); the border
  allocates `width - 2` dashes unchecked, so a bogus huge
  width meant unbounded allocation. Width now clamps to
  `20..=1000`. Test `frame_width_is_clamped_above`; suites
  171 default / 179 http green. Dogfood cycle 145
  recorded: icosagonal pyramid calculator CLI from scratch
  (tools 5, tok 25177+7347, cached 19256), external checker
  passed. Scorecard: 146/146 projects.
- Panic-free hex parsing: `theme::hex_to_rgb` byte-sliced
  pairs after only a byte-length check, so a 6-byte string
  with a multibyte char spanning a slice boundary (e.g.
  `#aéabc`) panicked instead of returning `None`. Slicing
  now uses checked `get()`. Test extended `hex_parsing`;
  suites 171 default / 179 http green. Dogfood cycle 146
  recorded: trapezoidal prism calculator CLI from scratch
  (tools 4, tok 19430+9241, cached 13508), external checker
  passed. Scorecard: 147/147 projects.
- Multibyte-whitespace-safe scanners: the depth-aware
  JSON scanners in agent arg lookup, MCP extraction, and
  the session store skipped whitespace byte-wise (`j += 1`)
  while testing `is_whitespace` — true for multibyte spaces
  (NBSP, em space), so the next slice landed mid-char and
  panicked. All three now advance by `len_utf8()`. Tests:
  `arg_string_skips_multibyte_whitespace_after_colon`,
  `tools_call_tolerates_multibyte_whitespace_after_colons`,
  extended session-store extraction test; suites 173
  default / 181 http green. Dogfood cycle 147 recorded:
  spherical zone calculator CLI from scratch (tools 4,
  tok 16193+5706, cached 12228), external checker passed.
  Scorecard: 148/148 projects.
- Runner process-group timeouts: `run_bench` and
  `run_official` now launch agents in their own session
  (`run_group`) and SIGKILL the whole group on timeout via
  `os.killpg`, re-raising `TimeoutExpired` with captured
  output. Previously `subprocess.run(timeout=...)` killed
  only the agent leader; its shell grandchildren could
  linger in the worktree (mirrors the agent-side cycle-144
  fix). Probe harness: fake agent's grandchild marker
  never written after a 1s timeout; mock bench exercised
  the new path (0/2 documented). Dogfood cycle 148
  recorded: rectangular frustum calculator CLI from
  scratch (tools 5, tok 24050+10368, cached 18104),
  external checker passed. Scorecard: 149/149 projects.
- Group-kill for generic eval subprocesses: `run_official`'s
  generic `run()` helper (git/pytest/eval commands) now
  delegates to `run_group`, so a timed-out eval kills its
  whole process group instead of leaving pytest workers
  lingering in the worktree. TimeoutExpired semantics
  preserved for callers. Probe harness extended: generic
  `run()` grandchild marker never written after timeout.
  Dogfood cycle 149 recorded: annular sector calculator
  CLI from scratch (tools 9, tok 57947+24766, cached 42224),
  external checker passed. Scorecard: 150/150 projects.
- Isolated run_bench checker timeouts: the external
  checker now runs through `run_group` and a timeout is
  recorded as that task's FAIL (partial output kept)
  instead of escaping `run_task` and crashing the whole
  suite before its summary is written. Checker
  grandchildren are group-killed too. Probe harness:
  hanging checker returns a FAIL result in ~1s (capped)
  with its grandchild marker never written. Dogfood cycle
  150 recorded: napkin ring calculator CLI from scratch
  (tools 4, tok 18200+10079, cached 13252), external
  checker passed. Scorecard: 151/151 projects.
- Bounded git probe in run_official: the last direct
  `subprocess.run` in the runners (a `git cat-file -e`
  existence probe with no timeout at all) now goes through
  `run()`/`run_group` with a 60s bound. No direct
  `subprocess.run` remains in either runner — every
  subprocess is group-killed on timeout. Probe harness
  green; py_compile ok. Dogfood cycle 151 recorded:
  tetradecagonal prism calculator CLI from scratch
  (tools 5, tok 24741+6357, cached 18872), external checker
  passed. Scorecard: 152/152 projects.
- Bounded sweep reads: files over 32MiB are no longer read
  whole into memory; they fail closed as `SWEEP
  INCOMPLETE` with the size noted (same report as
  unreadable files). Stat failures also count as
  unreadable. RED harness: a 40MiB file previously passed
  clean after a full read; now INCOMPLETE. Repo sweep
  remains CLEAN in ~0.06s. Dogfood cycle 152 recorded:
  pentadecagonal prism calculator CLI from scratch (tools
  5, tok 20637+11171, cached 15672), external checker
  passed. Scorecard: 153/153 projects.
- Global diff-render budget: `render_diff` now caps total
  rendered lines at 240 with a "further changes elided"
  marker. Per-run elision alone missed alternating
  single-line changes (every run length 1), which rendered
  ~1.5 lines per source line (900 for a 600-line file).
  Test `render_diff_bounds_alternating_changes`; suites
  174 default / 182 http green. Dogfood cycle 153
  recorded: hexadecagonal prism calculator CLI from
  scratch (tools 4, tok 16281+6415, cached 12228), external
  checker passed. Scorecard: 154/154 projects.
- Empty HOME means no home config: `home_dir` filtered an
  empty `HOME=""` to a relative `.autocodes` path, so a
  workspace-local `.autocodes/config` merged as
  OPERATOR-trusted (shell/auto-approve grants, endpoint)
  from the cwd whenever HOME was empty. Empty now parses
  as absent via pure `home_from_var` (env-race-free test).
  Test `empty_home_is_treated_as_absent`; suites 175
  default / 183 http green; live `HOME= doctor` smoke ok.
  Dogfood cycle 154 recorded: hexadecagonal pyramid
  calculator CLI from scratch (tools 9, tok 35695+7190,
  cached 29856), external checker passed. Scorecard:
  155/155 projects.
- `--tui` requires interactive mode: combining `--tui`
  with a one-shot prompt or a subcommand was silently
  ignored (neither path frames). It now errors with
  guidance instead, consistent with strict-flag handling
  (cycles 81–82); `--tui` after `--` stays literal prompt
  text. Test `tui_flag_requires_interactive_mode`; suites
  176 default / 184 http green, plus live combo smoke.
  Dogfood cycle 155 recorded: pentadecagonal pyramid
  calculator CLI from scratch (tools 4, tok 17562+6134,
  cached 12996), external checker passed. Scorecard:
  156/156 projects.
- `--yes` requires run actions: combining `--yes` with
  `doctor`/`init`/`mcp-serve`/sole-word help/version was
  silently dropped (approval only affects interactive and
  one-shot runs; mcp-serve gates on config). It now errors
  with guidance, consistent with cycle 155's `--tui` rule;
  config flags that legitimately change `doctor`'s display
  remain allowed. The cycle-133 sole-word test expectation
  for `help --yes` was updated to the rejection. Test
  `yes_flag_requires_run_actions`; suites 177 default /
  185 http green. Dogfood cycle 156 recorded: ice-cream
  cone calculator CLI from scratch (tools 13,
  tok 111831+50295, cached 94608), external checker passed.
  Scorecard: 157/157 projects.
- `--verify`/`--lessons` require run or doctor actions:
  both flags drive only the agent loop (and are displayed
  by doctor); `mcp-serve` never reads them, and
  init/help/version ignore them. They now error there
  with guidance (naming the offending flag), consistent
  with cycles 155–156. Test
  `verify_lessons_require_run_or_doctor_actions`; suites
  178 default / 186 http green, plus live
  `mcp-serve --verify` smoke. Dogfood cycle 157 recorded:
  heptadecagonal prism calculator CLI from scratch (tools
  5, tok 21501+5585, cached 16952), external checker passed.
  Scorecard: 158/158 projects.
- Config flags require run or doctor actions:
  `--model`/`--provider`/`--endpoint`/`--max-turns` with
  `init`/`mcp-serve`/help/version were silently ignored
  (init writes a hardcoded template; MCP never builds an
  agent). They now error naming the first offending flag,
  consistent with cycles 155–157; doctor (which displays
  them) and run actions remain allowed. Test
  `config_flags_require_run_or_doctor_actions`; suites 179
  default / 187 http green, plus live `init --model`
  smoke. Dogfood cycle 158 recorded: heptadecagonal
  pyramid calculator CLI from scratch (tools 5,
  tok 21931+6024, cached 15672), external checker passed.
  Scorecard: 159/159 projects.
- Gate flags require consumer actions: `--allow-shell`
  and `--unattended` are now rejected for `init` and
  sole-word `help`/`version`, where they were silently
  ignored (init writes a hardcoded template; help/version
  only print text). They remain allowed where effective:
  interactive/one-shot runs, doctor (displayed cfg), and
  mcp-serve (mutation gates). Completes the flag/action
  matrix from cycles 155–158. Test
  `gate_flags_require_consumer_actions`; suites 180
  default / 188 http green, plus live smokes both ways.
  Dogfood cycle 159 recorded: octadecagonal prism
  calculator CLI from scratch (tools 5, tok 21732+6089,
  cached 16312), external checker passed. Scorecard:
  160/160 projects.
- Honest init outcome: `init_project` now returns
  `Created` vs `AlreadyExists` (via create_new, closing
  the check-then-write race), and the CLI prints
  "Already exists … — left untouched." instead of
  claiming "Created" for pre-existing files or even a
  directory at the config path. Test
  `init_reports_created_vs_existing`; suites 181 default
  / 189 http green, plus live double-init smoke. Dogfood
  cycle 160 recorded: octadecagonal pyramid calculator
  CLI from scratch (tools 5, tok 22649+6033, cached 17208),
  external checker passed. Scorecard: 161/161 projects.
- Bounded in-session history retention: `Agent::run` now
  retains only the last 6 history pairs (the exact send
  window the loop uses) instead of growing without bound
  for the life of a long session. A new `seeded_count`
  tracks how many retained pairs came from disk, so the
  from-disk provenance label expires exactly when the
  last seeded pair ages out (it previously stayed set
  forever). Test
  `history_retention_is_bounded_and_provenance_expires`;
  suites 182 default / 190 http green. Dogfood cycle 161
  recorded: nonadecagonal prism calculator CLI from
  scratch (tools 4, tok 17148+7360, cached 11844), external
  checker passed. Scorecard: 162/162 projects.
- Live history pairs compacted on push: seeded pairs were
  head+tail compacted to 2,000 chars (cycle 38) but live
  pairs pushed by `run()` retained full prompt+summary
  text, re-sent verbatim each following turn. Both sides
  now compact identically at push time. Test
  `live_history_pairs_are_compacted_on_push`; suites 182
  default / 190 http green. Dogfood cycle 162 recorded:
  nonadecagonal pyramid calculator CLI from scratch (tools
  6, tok 26864+8347, cached 19628), external checker passed.
  Scorecard: 163/163 projects.
- Capped session counting: `SessionStore::count_capped`
  bounds the startup scan (16MiB at the splash) with a
  truncated flag instead of streaming the whole append-only
  transcript through two extraction scans per line; a final
  over-cap line at EOF still counts exactly, and the splash
  shows `N+` with "(first 16MiB counted)" when truncated.
  `count()` keeps exact semantics via the shared inner
  scan. Test `count_capped_bounds_startup_scan`; suites
  184 default / 192 http green. Dogfood cycle 163 recorded:
  conical wedge calculator CLI from scratch (tools 6,
  tok 30332+10327, cached 23468), external checker passed.
  Scorecard: 164/164 projects.
- Direct-read raw-byte probe: the direct `read` command
  counted decoded string bytes and re-stat'd the file to
  decide truncation — a 16,384-byte file of invalid UTF-8
  reported "49152 bytes shown", and the metadata check
  raced the read. New `tools::read_file_probe` reads at
  most cap+1 source bytes in one pass, decodes only the
  first cap, and returns (text, raw bytes shown, exact
  truncated); `read_file` delegates to it unchanged. Test
  `direct_read_reports_raw_bytes_shown_for_lossy_files`;
  suites 185 default / 193 http green. Dogfood cycle 164
  recorded: icosagonal pyramid calculator CLI from scratch
  (tools 4, tok 17315+5889, cached 12868), external checker
  passed. Scorecard: 165/165 projects.
- Depth-aware MCP notification detection: notification
  silence used a substring scan for `"id"` anywhere in the
  line, so a notification with a nested `"id"` key in
  params/arguments was answered (id:null error) — and a
  `tools/call` notification with a nested `"id"` argument
  executed despite no acknowledgment. Detection now uses
  the same depth-aware top-level scan as `extract_id`.
  Test `notification_with_nested_id_key_stays_silent`
  (silent + no write for nested-id notifications; real
  requests with nested ids still answer); suites 186
  default / 194 http green, plus live stdio smoke (only
  the ping responded, no file written). Dogfood cycle 165
  recorded: icosagonal prism calculator CLI from scratch
  (tools 5, tok 19612+4706, cached 15800), external checker
  passed. Scorecard: 166/166 projects.
- Readers refuse non-regular files before opening:
  `read_file_probe`/`read_range_capped` checked existence
  then `File::open` — on a FIFO the open blocks until a
  writer appears, and reads carry no timeout, so one pipe
  in a workspace hung the turn forever (a trickling writer
  could stall even a successful open indefinitely). Both
  readers now share `open_regular_file` (symlink-metadata
  `is_file` check): FIFOs/devices/sockets/directories get a
  prompt "not a regular file" denial; regular-file bounded
  streaming is unchanged. Two prior FIFO-streaming tests
  were repurposed to pin prompt refusal even with a live
  writer. Tests
  `reads_refuse_non_regular_files_without_blocking`,
  `read_file_refuses_live_fifo_promptly`,
  `read_range_refuses_live_fifo_promptly`; suites 187
  default / 195 http green. Dogfood cycle 166 recorded:
  heneicosagonal pyramid calculator CLI from scratch
  (tools 6, tok 29142+6457, cached 24108), external checker
  passed. Scorecard: 167/167 projects.
- `edit_replace` refuses non-regular targets and bounds
  its read by construction: it previously checked exists +
  metadata size (a FIFO reports length 0 and passed) then
  `read_to_string` opened the target — blocking forever on
  a writerless FIFO (fifo(7) semantics, no read timeout to
  recover), and a metadata failure silently skipped the
  size guard before an unbounded read. It now opens via
  `open_regular_file` (cycle 166), keeps the exact oversized
  message from the opened file's metadata, and reads through
  `take(16MiB+1)` so stat/growth races cannot reopen the
  unbounded read; strict UTF-8 errors are preserved. Test
  `edit_refuses_fifo_without_blocking` (thread +
  recv-timeout); suites 188 default / 196 http green, plus
  live direct-edit-on-FIFO smoke (instant refusal). Dogfood
  cycle 167 recorded: heneicosagonal prism calculator CLI
  from scratch (tools 4, tok 16803+5830, cached 12484),
  external checker passed. Scorecard: 168/168 projects.
- No no-op remedy in mutation failures: every direct
  edit/write error appended "Re-run with --yes to approve."
  — including failures that already ran approved (missing
  file, non-regular target, unwritable path), where the
  prescribed remedy changes nothing and loops the user.
  The hint now appears only when approval was withheld;
  the underlying error is unchanged. Test
  `approved_mutation_failures_omit_rerun_hint` (approved
  edit/write failures omit it, unapproved keeps it); suites
  189 default / 197 http green, plus live smokes both ways.
  Dogfood cycle 168 recorded: docosagonal pyramid
  calculator CLI from scratch (tools 5, tok 24399+9635,
  cached 17976), external checker passed. Scorecard:
  169/169 projects.
- Session store refuses non-regular paths: symlinked
  session paths were already refused, but a FIFO planted
  at `.autobuild/sessions/session.jsonl` blocked every
  open — the startup splash count, resume load, and the
  first turn's append (fifo(7) open semantics, no read
  timeout). `count_inner`/`load_recent` now treat
  non-regular paths as absent and `append` refuses with
  an InvalidInput error, mirroring the symlink policy;
  missing paths still create normally. Test
  `session_store_refuses_non_regular_path` (thread +
  recv-timeout per operation); suites 190 default / 198
  http green, plus live REPL-startup smoke against a FIFO
  session path (instant splash, clean exit). Dogfood
  cycle 169 recorded: docosagonal prism calculator CLI
  from scratch (tools 5, tok 21680+6133, cached 17208),
  external checker passed. Scorecard: 170/170 projects.
- Lessons IO refuses non-regular paths: the excerpt fast
  path stat'd the file (a FIFO reports length 0 and passed
  the <=64KiB check) then `fs::read` opened it — blocking
  every turn that injects lessons — and `append_lesson`
  blocked the same way on append-open; the fast path also
  slurped unboundedly if the file grew between stat and
  read. Loading now requires a regular file (metadata
  follows links, so trusted symlinks to regular files still
  load) and reads through `take(64KiB+1)`, falling through
  to the bounded slow path when the file grew past the cap;
  appends to non-regular existing targets are no-ops while
  missing paths still create. Test
  `lessons_fifo_refused_without_blocking` (thread +
  recv-timeout for load and append; regular lessons
  load/append unchanged); suites 191 default / 199 http
  green, plus live one-shot smoke with a FIFO lessons file
  (instant completion). Dogfood cycle 170 recorded:
  tricosagonal pyramid calculator CLI from scratch (tools
  5, tok 21544+5406, cached 17208), external checker
  passed. Scorecard: 171/171 projects.
- Grep/retrieval disclose non-regular skips: entries that
  are neither regular files nor directories (FIFO, device,
  socket, broken link) hit the `!is_file` continue in both
  `grep_capped` and pre-retrieval and were skipped silently
  — the one unaccounted skip category, so content reachable
  only through them looked absent rather than unsearched.
  Both now count them under a "non-regular file(s)" skipped
  marker (count only, never content); directories and
  symlinked dirs stay silent and hit counts are unaffected
  (`real_hit_count` excludes `[skipped ` lines). Tests
  `grep_marks_files_skipped_for_non_regular` and
  `relevant_context_marks_non_regular_skips`; suites 193
  default / 201 http green, plus live direct-grep smoke
  (hit + marker, count 1). Dogfood cycle 171 recorded:
  tricosagonal prism calculator CLI from scratch (tools 4,
  tok 16100+5924, cached 12100), external checker passed.
  Scorecard: 172/172 projects.
- Brand sweep fails closed on non-regular entries:
  `scripts/sweep.py` skipped anything `is_file()` rejected
  (FIFO/device/socket/dangling link) and could still print
  SWEEP CLEAN over unscanned product-tree entries —
  contradicting its fail-closed policy for unreadable and
  oversized files (cycles 140–152). It now stats (following
  symlinks, so links to regular files still scan), reports
  non-regular/unstat-able entries as INCOMPLETE, and reads
  binary `MAX+1` bytes so growth between stat and read
  cannot reopen the unbounded slurp (over-cap fails closed
  as too large). Fixture evidence: FIFO tree now INCOMPLETE
  exit 1 (was CLEAN exit 0); clean+symlink tree CLEAN;
  banned-term tree FAILED; dangling-link tree INCOMPLETE;
  repo sweep still CLEAN. Suites 193 default / 201 http
  green (scripts-only change). Dogfood cycle 172 recorded:
  tetracosagonal pyramid calculator CLI from scratch
  (tools 5, tok 21828+6112, cached 17464), external checker
  passed (first checker run used a wrong hardcoded decimal;
  corrected to the formula value — the agent was exact).
  Scorecard: 173/173 projects.
- Lossy CLI argv collection: `main` used `env::args()`,
  which panics during iteration on any non-UTF-8 argument
  (std docs, Panics section) — verified live: a prompt
  beginning with invalid bytes crashed with exit 101
  before parsing, against the no-panic policy for product
  paths. Arguments are now collected via `args_os` +
  lossy conversion (`collect_cli_args`): invalid bytes
  degrade to U+FFFD and valid arguments are unchanged.
  Test `cli_args_lossy_instead_of_panic_on_non_utf8`;
  suites 194 default / 202 http green, plus live re-smoke
  (same non-UTF-8 argv now runs to completion, exit 0).
  Dogfood cycle 173 recorded: tetracosagonal prism
  calculator CLI from scratch (tools 4, tok 16178+5354,
  cached 12228), external checker passed. Scorecard:
  174/174 projects.
- Runners survive invalid UTF-8 subprocess output: both
  benchmark runners' `run_group` used `text=True` with the
  strict default error handler, so one invalid byte in
  agent or checker output raised `UnicodeDecodeError` and
  killed the cohort mid-run (records for remaining
  instances lost). Both now pass `errors="replace"` —
  valid text untouched, invalid bytes become U+FFFD —
  including the timeout path's re-communicate. Evidence:
  import-and-run of both `run_group`s over invalid-byte
  output (RED before: UnicodeDecodeError; GREEN after on
  success and timeout paths). Suites 194 default / 202
  http green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 174 recorded: pentacosagonal
  pyramid calculator CLI from scratch (tools 5, tok
  21177+6983, cached 16824), external checker passed.
  Scorecard: 175/175 projects.
- Task checkers decode lossily: the remaining strict
  `text=True` subprocess sites and bare `read_text()` calls
  in the benchmark task checkers (terminal-fix-script,
  rust-bugfix, project-scaffold, readme-from-code) raised
  `UnicodeDecodeError` on invalid bytes — a passing
  `run_tests.sh` emitting one bad byte false-FAILed its
  task with a checker traceback. All sites now use
  `errors="replace"` (ASCII assertions unaffected).
  Evidence: terminal fixture (rc=0 + OK + invalid byte)
  crashed the checker pre-fix, PASSes post-fix; readme and
  scaffold fixtures with invalid bytes PASS post-fix.
  Suites 194 default / 202 http green (scripts-only
  change); mock bench 0/2 documented. Dogfood cycle 175
  recorded: pentacosagonal prism calculator CLI from
  scratch (tools 7, tok 33519+7085, cached 28320), external
  checker passed. Scorecard: 176/176 projects.
- Benchmark scripts pin UTF-8 file IO: every text open in
  the five benchmark scripts relied on the locale default
  encoding (io docs: locale-specific when UTF-8 mode is
  off), so under a C/ASCII locale writing non-ASCII eval
  output crashed with UnicodeEncodeError and reading
  UTF-8 JSON/prompt/patch files crashed with
  UnicodeDecodeError mid-cohort. All atomic writers now
  open with `encoding="utf-8"`, as do the prompt read,
  config/patch/test-patch writes, instances read, and the
  JSON reads in the recorder/compare/merge scripts.
  Evidence under `LC_ALL=C PYTHONUTF8=0`: write and read
  of non-ASCII text crashed pre-fix, round-trip exact
  post-fix; `py_compile` clean on all five. Suites 194
  default / 202 http green (scripts-only change); mock
  bench 0/2 documented. Dogfood cycle 176 recorded:
  hexacosagonal pyramid calculator CLI from scratch
  (tools 4, tok 17204+7006, cached 12868), external
  checker passed. Scorecard: 177/177 projects.
- Subprocess pipes pin UTF-8 encoding: cycle 174's
  `errors="replace"` stopped crashes but left decoding to
  the locale encoding — under a C locale the perf line's
  `·` separators decoded to replacements, `parse_perf`
  found no match, and records silently zeroed
  tools/tokens for the whole cohort. Both runners (and
  the task checkers' subprocesses and `read_text` calls)
  now pin `encoding="utf-8"` alongside `errors="replace"`,
  making capture and verdicts locale-independent.
  Evidence under `LC_ALL=C PYTHONUTF8=0`: perf metrics
  lost (zeros) pre-fix through the real `run_group`,
  parsed exactly post-fix; terminal/readme/scaffold
  checker fixtures PASS under the C locale. Suites 194
  default / 202 http green (scripts-only change); mock
  bench 0/2 documented. Dogfood cycle 177 recorded:
  hexacosagonal prism calculator CLI from scratch (tools
  5, tok 23053+5556, cached 18104), external checker
  passed. Scorecard: 178/178 projects.
- Benchmark CLIs survive C-locale stdout: the runners'
  own summary prints contain non-ASCII (`·` separators),
  and under a C/ASCII locale with UTF-8 mode off the
  default stream encoding crashed `print()` at the final
  summary line — after results were written, with exit 1
  and the summary lost. All five benchmark CLIs now
  reconfigure stdout/stderr to UTF-8 with `errors=
  "replace"` at startup (guarded for non-reconfigurable
  streams). Evidence under `LC_ALL=C PYTHONUTF8=0`:
  mock bench crashed at the pass@1 print pre-fix, exits
  0 with the full summary post-fix; fresh-process print
  checks pass for all five modules. Suites 194 default /
  202 http green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 178 recorded: heptacosagonal
  pyramid calculator CLI from scratch (tools 5, tok
  24816+5552, cached 19384), external checker passed.
  Scorecard: 179/179 projects.
- Sweep survives C-locale stdout: `scripts/sweep.py` was
  the last CLI script still printing through the
  locale-default stream encoding — its verdict lines
  contain em-dashes, so under a C/ASCII locale the sweep
  crashed with UnicodeEncodeError at the final CLEAN
  print (exit 1, verdict replaced by a traceback). It now
  reconfigures stdout/stderr to UTF-8/replace at startup,
  matching the benchmark CLIs (cycle 178). Evidence under
  `LC_ALL=C PYTHONUTF8=0`: repo sweep CLEAN exit 0, FIFO
  fixture INCOMPLETE exit 1, banned-term fixture FAILED
  exit 1 — all with verdicts printed. Suites 194 default
  / 202 http green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 179 recorded: heptacosagonal
  prism calculator CLI from scratch (tools 5, tok
  20783+6672, cached 16568), external checker passed.
  Scorecard: 180/180 projects.
- Config parser strips a leading UTF-8 BOM: editors on
  Windows prefix config files with U+FEFF, which is not
  whitespace — the first key silently became
  `"\u{feff}model"` and the setting was ignored with no
  signal (the Unicode BOM FAQ warns a BOM interferes with
  formats expecting specific leading characters).
  `parse_kv` now strips exactly one leading U+FEFF.
  Test `parse_kv_strips_leading_bom`; suites 195 default
  / 203 http green, plus live doctor smoke against a
  BOM-prefixed home config (`model=bom-model-xyz`
  honored). Dogfood cycle 180 recorded: octacosagonal
  pyramid calculator CLI from scratch (tools 5, tok
  25527+11702, cached 20396), external checker passed.
  Scorecard: 181/181 projects.
- External JSON ingest tolerates a UTF-8 BOM: candidate
  files and SWE-bench data files produced by Windows
  tooling may start with EF BB BF, which `json.loads`
  rejects ("Unexpected UTF-8 BOM") as a raw traceback
  instead of the merge's clean validation refusals.
  `merge_official.load_doc` and the `run_official`
  instances read now decode with `utf-8-sig` (strips the
  BOM if present, plain UTF-8 otherwise; Python codecs
  docs). Writes stay plain UTF-8 with no BOM. Evidence:
  BOM candidate crashed `load_doc` pre-fix; merges cleanly
  post-fix (1 record, summary recomputed). Suites 195
  default / 203 http green (scripts-only change); mock
  bench 0/2 documented. Dogfood cycle 181 recorded:
  octacosagonal prism calculator CLI from scratch (tools
  5, tok 20437+5843, cached 16440), external checker
  passed. Scorecard: 182/182 projects.
- Provider parser tolerates a leading UTF-8 BOM: some
  endpoints/proxies prefix response bodies with EF BB BF,
  and serde_json rejects U+FEFF at char 0 — a valid reply
  became a fatal "provider response not JSON" error
  (Unicode BOM FAQ: BOM is only an encoding signature for
  UTF-8, carrying no byte-order meaning). `parse_chat_
  response` now strips exactly one leading U+FEFF before
  parsing. Test `parse_chat_response_tolerates_leading_
  bom`; suites 195 default / 204 http green. Dogfood
  cycle 182 recorded: enneacosagonal pyramid calculator
  CLI from scratch (tools 5, tok 27716+6241, cached
  14904), external checker passed. Scorecard: 183/183
  projects.
- Lessons excerpt strips a leading UTF-8 BOM; session/MCP
  BOM pins: a BOM-prefixed lessons file injected U+FEFF
  verbatim at the excerpt head (trim does not remove it),
  in both the fast path and the slow-path head reader.
  Both now skip/strip exactly one leading U+FEFF.
  Completing the BOM audit (cycles 180–182), the session
  transcript loader and MCP dispatcher were probed and
  found already tolerant (their scanners skip the BOM as
  an ordinary pre-brace char) — pinned with regression
  tests so the tolerance is intentional, not accidental.
  Tests `lessons_excerpt_strips_leading_bom`,
  `bom_prefixed_transcript_still_loads`,
  `bom_prefixed_request_still_dispatches`; suites 198
  default / 207 http green. Dogfood cycle 183 recorded:
  enneacosagonal prism calculator CLI from scratch (tools
  4, tok 16444+7321, cached 12356), external checker
  passed. Scorecard: 184/184 projects.
- Doctor/`/model` mark plaintext endpoints: an endpoint
  actually dialed over cleartext `http://` sends the API
  key unencrypted, but both surfaces printed it bare like
  the default https endpoint (only the unused case was
  marked, cycles 126–127). A shared pure helper
  (`endpoint_display_for`) now marks dialed http endpoints
  `(plaintext)` (case-insensitive scheme), keeps
  `(unused)` for endpoints never dialed, and leaves https
  bare. Test `endpoint_display_marks_plaintext_when_
  dialed`; suites 199 default / 208 http green, plus live
  doctor smokes (key present → `(plaintext)`, absent →
  `(unused)`). Dogfood cycle 184 recorded: triacontagonal
  pyramid calculator CLI from scratch (tools 5, tok
  21851+6415, cached 12728), external checker passed.
  Scorecard: 185/185 projects.
- Endpoint display redacts URL credentials: doctor and
  `/model` printed the configured endpoint verbatim, so a
  `user:password@host` userinfo or `?api_key=` query value
  would leak into pasted bug reports (OWASP Logging Cheat
  Sheet: strip URL userinfo and redact sensitive query
  values before export/log). The shared display helper now
  masks the userinfo password (`user:***@`) and sensitive
  query values (`api_key`, `token`, `password`, …) before
  clipping/marking; the dialed endpoint is untouched and
  username-only userinfo is unchanged. Test
  `endpoint_display_redacts_url_credentials`; suites 200
  default / 209 http green, plus live doctor smoke
  (password and api_key absent from output). Dogfood
  cycle 185 recorded: triacontagonal prism calculator CLI
  from scratch (tools 4, tok 16391+5835, cached 6212),
  external checker passed. Scorecard: 186/186 projects.
- Provider errors scrub the API key on every path: the
  HTTP-status branch already redacted the key from error
  bodies, but the 200-parse-failure branch embedded the
  provider's error payload verbatim and transport errors
  were unscrubbed — a proxy echoing the Authorization
  value would land the credential in the transcript
  (OWASP error-handling guidance: errors must not leak
  secrets). The final returned error now replaces the
  configured key with `***` at the single return point
  (empty-key guarded), covering all three paths. Test
  `provider_errors_redact_api_key_echo` (TCP stub serving
  a key-echoing error payload); suites 200 default / 210
  http green. Dogfood cycle 186 recorded: hentriacontagonal
  pyramid calculator CLI from scratch (tools 4, tok
  17497+6424, cached 3024), external checker passed.
  Scorecard: 187/187 projects.
- Shell children no longer inherit the provider key:
  `run_shell` spawned `sh` with the full parent
  environment (std `Command` default), so a
  model-controlled shell command could read and print
  `AUTOBUILD_API_KEY` straight into the transcript —
  verified live (`printenv` returned the marker value).
  The shell command is now built by a shared
  `build_shell_command` that `env_remove`s
  `AUTOBUILD_API_KEY` (PATH/toolchains unaffected,
  unlike `env_clear`); the verify gate shares the same
  builder. Test `shell_children_do_not_inherit_api_key`
  (asserts the removal via `get_envs`, no env mutation);
  suites 201 default / 211 http green, plus live re-smoke
  (child now reports the key absent). Dogfood cycle 187
  recorded: hentriacontagonal prism calculator CLI from
  scratch (tools 5, tok 21550+5848, cached 10808), external
  checker passed. Scorecard: 188/188 projects.
- Runner subprocesses scrub the provider key by default:
  both benchmark runners inherited the full parent
  environment into git/eval/checker children (and an
  explicit `dict(os.environ)` checker env), so test code
  could read/print `AUTOBUILD_API_KEY` (subprocess docs:
  `env=None` inherits). `run_group` now copies the env
  and drops the key unless `pass_key=True` — wired only
  at the agent (run_bench) and agent/external-agent (run_official)
  call sites; the `run()` helper forwards the flag.
  Evidence through both real `run_group`s and the helper:
  default and explicit-env calls leaked pre-fix, scrubbed
  post-fix, `pass_key=True` still delivers to the agent.
  Suites 201 default / 211 http green (scripts-only
  change); mock bench 0/2 documented. Dogfood cycle 188
  recorded: dotriacontagonal pyramid calculator CLI from
  scratch (tools 7, tok 32010+9925, cached 15776), external
  checker passed. Scorecard: 189/189 projects.
- Lessons append scrubs the API key: lesson lines persist
  the first 120 chars of the task and are re-injected into
  future prompts, so a credential pasted into a prompt was
  stored verbatim and re-sent on every later run.
  `append_lesson` now takes the configured key and scrubs
  task+detail before truncating (scrub-first so a
  boundary-split key cannot leak a partial); all three
  call sites pass `cfg.api_key()`. Test
  `lessons_append_redacts_api_key_from_task` (keyed append
  masked, unkeyed append unchanged); suites 202 default /
  212 http green. Dogfood cycle 189 recorded:
  dotriacontagonal prism calculator CLI from scratch
  (tools 7, tok 27330+11897, cached 17452), external
  checker passed. Scorecard: 190/190 projects.
- Provider cost accounting rejects non-finite values:
  `usage_f64` returned string-parsed costs verbatim, and
  Rust's f64 parser accepts `"NaN"`/`"inf"` — one such
  reply poisoned every later perf-line total with NaN
  (runner cost regexes then silently recorded 0), and
  negative costs were accepted. Costs now count only if
  finite and >= 0, else 0 (matching the token counters'
  guards). Numeric `1e400` never reaches accounting:
  serde_json rejects out-of-range numbers at parse time
  (retryable path) — pinned by the same test. Test
  `parse_chat_response_usage_rejects_nonfinite_cost`;
  suites 202 default / 213 http green. Dogfood cycle 190
  recorded: tritriacontagonal pyramid calculator CLI from
  scratch (tools 4, tok 16915+6362, cached 12740), external
  checker passed. Scorecard: 191/191 projects.
- Usage accumulation saturates instead of overflowing:
  the loop's token counters used `+=` on u64 fields, so a
  buggy/hostile endpoint reporting near-`u64::MAX` counts
  on consecutive replies panicked debug builds
  ("attempt to add with overflow") and wrapped accounting
  in release; cost could overflow to infinity. Counters
  now use `saturating_add` and cost clamps at `f64::MAX`
  when a sum would become non-finite. Test
  `usage_accumulation_saturates_instead_of_overflowing`
  (two max-value replies saturate all totals); suites 203
  default / 214 http green. Dogfood cycle 191 recorded:
  tritriacontagonal prism calculator CLI from scratch
  (tools 5, tok 20853+5527, cached 16696), external
  checker passed. Scorecard: 192/192 projects.
- Env trust follows applied values only: `apply_env`
  flipped `verify_trusted`/`lessons_trusted` on
  `var_os` *presence* of `AUTOBUILD_VERIFY`/
  `AUTOBUILD_LESSONS`, even when the value was non-UTF8
  and `var()` rejected it unapplied — a workspace-config
  verify command or lessons path would silently inherit
  operator trust (trusted execution / jail escape).
  Env application is now factored over an injected getter
  (`apply_env_from`) and trust flags set only when the
  corresponding value actually applied. Test
  `env_trust_follows_applied_values_only`; suites 204
  default / 215 http green, plus live doctor smokes
  (non-UTF8 env → workspace verify stays "needs shell
  consent"; valid env → "(trusted)"). Dogfood cycle 192
  recorded: tetratriacontagonal pyramid calculator CLI
  from scratch (tools 5, tok 22191+5572, cached 17720),
  external checker passed. Scorecard: 193/193 projects.
- CLI equals-forms enforce space-form value rules: the
  `--flag=value` arms for model/provider/endpoint/verify/
  lessons rejected only truly empty values, while the
  space forms also reject whitespace-only values and
  values starting with `--`. `--model= ` and
  `--verify=--unattended` therefore slipped through with
  values their space-form twins refuse. All five equals
  arms now apply `trim().is_empty() || starts_with("--")`
  checks. Assertions added to
  `rejects_unknown_short_flags_empty_values_and_flag_values`;
  suites 204 default / 215 http green, plus live smokes
  (`--model= ` and `--verify=--unattended` exit 2 naming
  the flag). Dogfood cycle 193 recorded: tetratriacontagonal
  prism calculator CLI from scratch (tools 4, tok
  16900+6928, cached 12484), external checker passed.
  Scorecard: 194/194 projects.
- Terminal rendering strips control sequences: file/shell
  content flows into tool output and diff previews
  verbatim, and the REPL/one-shot renderer printed it raw
  — ESC/OSC/BEL/CR bytes from a crafted workspace file
  would execute as terminal commands (clear screen, fake
  prompts, hyperlinks; CWE-150, whose LLM-output guidance
  is to neutralize escape codes before rendering).
  `render_turn_to` now strips control chars (keeping
  `\n`/`\t`) from prompt echo, plan steps, preview lines,
  tool output, and summary; `clip_display_line` strips
  too, covering doctor/`/model` metadata values. Theme
  paint codes are added after sanitization and are
  unaffected. Test `render_turn_strips_terminal_escape_
  sequences`; suites 205 default / 216 http green, plus
  live smoke (ESC-laden file read renders with zero ESC/
  BEL bytes, text preserved). Dogfood cycle 194 recorded:
  pentatriacontagonal pyramid calculator CLI from scratch
  (tools 5, tok 24960+8420, cached 19512), external
  checker passed. Scorecard: 195/195 projects.
- TUI frame strips terminal controls: cycle 194 sanitized
  the REPL/one-shot renderer, but the TUI frame composer
  (`tui::fit`, used for title/body/status) copied ESC and
  other control bytes verbatim into the boxed frame — the
  same CWE-150 injection through the alternate rendering
  path. `fit` now drops control chars before width
  accounting (printable text and padding preserved).
  Test `frame_strips_terminal_control_sequences`; suites
  206 default / 217 http green, plus live pty smoke
  (ESC[2J and OSC-8 sequences from file content absent,
  text kept). Dogfood cycle 195 recorded: pentatriacontagonal
  prism calculator CLI from scratch (tools 4, tok
  16610+6047, cached 12484), external checker passed.
  Scorecard: 196/196 projects.
- Harness console output sanitized (CWE-150): the
  benchmark runner printed raw checker output (written by
  agent-authored test code) straight to the operator
  terminal — verified live with a temporary task whose
  checker emitted ESC[2J/OSC-8/BEL. `run_bench` now strips
  control chars (keeping `\n`/`\t`) at the FAIL print;
  stored records keep the raw text. The dogfood recorder
  likewise refuses control characters in validated string
  fields at intake, so its confirmation print can never
  inject escapes. Suites 206 default / 217 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 196 recorded: hexatriacontagonal pyramid
  calculator CLI from scratch (tools 5, tok 19659+8035,
  cached 15032), external checker passed. Scorecard:
  197/197 projects.
- Sweep verdict lines strip control characters: filenames
  are attacker-controlled bytes, and the sweep printed
  hit/unreadable paths verbatim — a crafted filename
  containing ESC[2J executed in the operator terminal
  when the CI gate reported it (CWE-150 log/terminal
  injection). Verdict lines now pass through a control-
  stripping display helper (detection and exit codes
  unchanged). The fix also surfaced a real brand-rule
  violation: the cycle-188 changelog entry named an
  upstream agent in "agent/…" prose; reworded to
  "agent/external-agent" so the repo sweep is green
  again. Evidence: ESC-named fixture FAILED with the
  sequence stripped (also under the C locale); repo
  sweep CLEAN. Suites 206 default / 217 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 197 recorded: hexatriacontagonal prism
  calculator CLI from scratch (tools 4, tok 16445+5792,
  cached 12100), external checker passed. Scorecard:
  198/198 projects.
- Dogfood scorecard validates on every load: validation
  (shape, required keys, ranges, unique cycle ids) ran
  only on `--add`; a hand-edited or corrupt
  `dogfood.json` crashed regeneration with a raw
  `KeyError` or silently rendered duplicate cycles.
  `load()` now checks the document shape, validates every
  record, and refuses duplicate cycle ids with clean
  `SystemExit`s. All 198 existing records pass the same
  validation (verified before enforcing). Suites 206
  default / 217 http green (scripts-only change); mock
  bench 0/2 documented. Dogfood cycle 198 recorded:
  heptatriacontagonal pyramid calculator CLI from scratch
  (tools 4, tok 17148+6170, cached 12740), external
  checker passed. Scorecard: 199/199 projects.
- Comparison generator validates results files at load:
  `compare.load()` returned parsed JSON unchecked, so a
  corrupt/hand-edited results file crashed regeneration
  with `AttributeError`/`KeyError` tracebacks mid-run
  (outputs are written atomically at the end, so prior
  files survived — but the operator got a traceback, not
  a diagnosis). Load now refuses cleanly with the file
  named: invalid JSON, non-object documents, non-list
  `results`/`records`, and records missing the keys
  main() dereferences (`task`/`pass`/`seconds`,
  `agent`/`instance_id`). Evidence: corrupt fixtures
  refused by name pre/post; real regeneration byte-
  identical. Suites 206 default / 217 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 199 recorded: heptatriacontagonal prism
  calculator CLI from scratch (tools 6, tok 29070+11697,
  cached 23840), external checker passed. Scorecard:
  200/200 projects.
- Official runner validates the instances file at load:
  the SWE-bench data file was parsed inline and its
  required keys (`instance_id`, `repo`, `base_commit`,
  `problem_statement`, `test_patch`, `FAIL_TO_PASS`)
  dereferenced during the first instance — a malformed
  file died with a raw `KeyError` after setup had begun.
  `load_instances` now refuses cleanly up front: invalid
  JSON, non-list top level, non-object entries, and the
  first missing required key, each naming the file (and
  index). `PASS_TO_PASS` stays optional via `.get`.
  Evidence: missing-key, non-list, and invalid-JSON
  fixtures all refuse by name (exit 1, no traceback).
  Suites 206 default / 217 http green (scripts-only
  change; one http flake — a timing-sensitive stub test
  under load — passed on immediate rerun). Mock bench
  0/2 documented. Dogfood cycle 200 recorded:
  octatriacontagonal pyramid calculator CLI from scratch
  (tools 4, tok 17784+6125, cached 13252), external
  checker passed. Scorecard: 201/201 projects.
- Retry-delay computation saturates: `retry_delay_ms`
  computed `(s * 1000).min(30_000)` on the unbounded
  `Retry-After` delay-seconds value (RFC 9110 defines no
  upper bound; MDN confirms a non-negative decimal
  integer). A header like `18446744073709551615`
  overflowed the multiply — debug panic, wrapped small
  delay in release. Now `saturating_mul(1000)` clamps
  into the existing 30s cap for any input. Assertion
  added to `retry_policy_fails_fast_on_deterministic_
  and_backs_off_on_429`; suites 206 default / 217 http
  green. Dogfood cycle 201 recorded: octatriacontagonal
  prism calculator CLI from scratch (tools 4, tok
  17559+9018, cached 13752), external checker passed.
  Scorecard: 202/202 projects.
- Runner numeric flags require positive values: `--timeout`
  (both runners), `--max-turns`, `--setup-timeout`,
  `--eval-timeout`, and `--trial` accepted zero/negative
  ints. A negative timeout makes `communicate()` raise
  `TimeoutExpired` instantly, so the cohort silently
  recorded bogus all-FAIL results with exit 0 (verified
  live: agent never ran, checker blamed); trial < 1 would
  produce unmergeable records. All seven flags now use a
  `_positive_int` argparse type refusing at parse time.
  Suites 206 default / 217 http green (scripts-only
  change); mock bench 0/2 documented. Dogfood cycle 202
  recorded: enneatriacontagonal pyramid calculator CLI
  from scratch (tools 5, tok 24239+7003, cached 19000),
  external checker passed. Scorecard: 203/203 projects.
- Runner selectors validated up front: an unknown
  `--tasks` id crashed `run_bench` with a
  `FileNotFoundError` traceback mid-cohort, losing every
  earlier task's in-memory results (the summary writes
  only at the end); an unknown `--instances` id filtered
  `run_official` to an empty cohort that then overwrote
  the output records file with `instances=0` at exit 0 —
  verified live on a sentinel fixture (records destroyed
  pre-fix, preserved post-fix). Both runners now refuse
  unknown selectors by name before running anything, and
  an empty instances list is refused at load. Suites 206
  default / 217 http green (scripts-only change); mock
  bench 0/2 documented. Dogfood cycle 203 recorded:
  enneatriacontagonal prism calculator CLI from scratch
  (tools 4, tok 16054+5871, cached 12100), external
  checker passed. Scorecard: 204/204 projects.
- Runner selectors refuse duplicates: `--tasks fix-average
  fix-average` ran the same task twice and double-counted
  it in the cohort pass rate (verified live: total=2 with
  both records for one task), and duplicate `instance_id`
  rows in instances data were accepted for double runs.
  `run_bench` now refuses duplicated task ids by name at
  startup; `load_instances` refuses a repeated
  `instance_id` with its index. Suites 206 default / 217
  http green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 204 recorded: tetracontagonal
  pyramid calculator CLI from scratch (tools 4, tok
  17831+6495, cached 13252), external checker passed.
  Scorecard: 205/205 projects.
- Malformed JSON intake refuses cleanly: the recorder's
  `--add` argument and the merger's `load_doc` let raw
  `JSONDecodeError` tracebacks escape (operator typo or
  corrupt candidate/destination file), unlike every other
  intake path hardened in cycles 198–204. Both now raise
  named `SystemExit`s (`--add argument is not valid JSON:
  …`, `<path>: invalid JSON: …`) before any write, so
  outputs stay untouched. Evidence: both reproduced as
  tracebacks pre-fix, one-line refusals post-fix.
  Suites 206 default / 217 http green (scripts-only
  change); mock bench 0/2 documented. Dogfood cycle 205
  recorded: tetracontagonal prism calculator CLI from
  scratch (tools 7, tok 35434+10979, cached 28576),
  external checker passed. Scorecard: 206/206 projects.
- Recorder load refuses invalid JSON cleanly: it was the
  last unwrapped `json.loads` in the benchmark scripts —
  a corrupt `dogfood.json` crashed every recorder invocation
  (including regeneration) with a raw `JSONDecodeError`
  traceback instead of the named refusals used everywhere
  else (cycles 198–205). It now raises `SystemExit`
  naming the file and parse error before any other work.
  Evidence: invalid fixture refused in one line post-fix;
  the real 206-record scorecard loads and regenerates
  unchanged. Suites 206 default / 217 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 206 recorded: pentacontagonal pyramid
  calculator CLI from scratch (tools 5, tok 23296+6651,
  cached 18360), external checker passed. Scorecard:
  207/207 projects.
- Official runner isolates per-instance failures: only
  `TimeoutExpired` was caught inside `run_instance`; any
  other exception (mkdir/write/OS errors, malformed
  field types) propagated out of the main loop and killed
  the cohort before the summary write — every record
  collected so far lost. The loop now catches `Exception`
  per instance, records `infra_fail`/`exception` with a
  redacted tail (merge-valid shape), and continues.
  Evidence: blocked-work-root fixture crashed pre-fix
  with no output file; post-fix both instances record
  `infra_fail` and the summary writes at exit 0. Suites
  206 default / 217 http green (scripts-only change);
  mock bench 0/2 documented. Dogfood cycle 207 recorded:
  pentacontagonal prism calculator CLI from scratch
  (tools 6, tok 28627+10287, cached 22572), external
  checker passed. Scorecard: 208/208 projects.
- run_bench isolates per-task failures: only
  `TimeoutExpired` was caught inside `run_task` (agent and
  checker stages); any other exception — missing binary
  (spawn `FileNotFoundError`), copytree/prompt OSError —
  propagated out of the main loop and lost every earlier
  task's result, since the summary writes only at the end
  (verified live pre-fix: traceback, no output file).
  The loop now catches `Exception` per task and records a
  FAIL result with a redacted `runner exception:` checker
  entry, mirroring the official runner (cycle 207).
  Evidence: missing-binary fixture records both tasks as
  runner-exception FAILs and writes the summary.
  Suites 206 default / 217 http green (scripts-only
  change); mock bench 0/2 documented. Dogfood cycle 208
  recorded: hexacontagonal pyramid calculator CLI from
  scratch (tools 6, tok 25758+9220, cached 11948), external
  checker passed. Scorecard: 209/209 projects.
- Comparison load type-checks fields: cycle 199 validated
  shapes/keys, but wrong types still slipped through —
  a string `"false"` pass counted as a pass by truthiness,
  a string `seconds` crashed the aggregate sum with a
  traceback, and a string `trial` raised `TypeError` in
  the headline-rate comparison. `load()` now also requires
  `task`/`agent`/`instance_id` strings, `pass` a real bool,
  `seconds` a finite number >= 0, and `trial` an int >= 1,
  refusing by name before any aggregation. Evidence:
  typed fixtures refused cleanly post-fix; real
  regeneration byte-identical. Suites 206 default / 217
  http green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 209 recorded: hexacontagonal
  prism calculator CLI from scratch (tools 6, tok
  26874+6232, cached 22316), external checker passed.
  Scorecard: 210/210 projects.
- Instances fields type-checked at load: key presence was
  validated (cycle 200) but types were not — a string
  `FAIL_TO_PASS` iterated character-by-character into
  bogus test selections, a non-string `repo`/
  `base_commit` misbehaved deep inside git calls, and a
  non-list `PASS_TO_PASS` sliced wrongly. `load_instances`
  now requires string scalar fields and list-of-strings
  test-id fields, refusing by name (file/index/field)
  before any instance runs. Evidence: string/int typed
  fixtures refused post-fix; a valid instance still
  loads. Suites 206 default / 217 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 210 recorded: heptacontagonal pyramid
  calculator CLI from scratch (tools 5, tok 21502+5904,
  cached 15544), external checker passed. Scorecard:
  211/211 projects.
- Comparison load type-checks numeric/result fields:
  cycle 209 validated presence/types for pass/seconds/
  trial, but `tool_calls`/`tool_errors`, token counts,
  `patch_bytes`, `agent_seconds`/`cost_usd`, and
  `resolved` were unchecked — a string tool count crashed
  the aggregate sum, and `resolved: "false"` (truthy)
  silently counted as resolved in headline rates.
  Load now requires int >= 0 counts, finite non-negative
  seconds/cost, and a real bool `resolved`, refusing by
  name. Evidence: mistyped fixtures refused post-fix;
  real regeneration byte-identical. Suites 206 default /
  217 http green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 211 recorded: heptacontagonal
  prism calculator CLI from scratch (tools 6, tok
  26462+9388, cached 19500), external checker passed.
  Scorecard: 212/212 projects.
- Merge destination records validated at load: candidates
  were type-checked (cycle 136) but the existing
  destination file's records were trusted blindly — a
  corrupt/hand-edited `official.json` crashed
  `recompute_summary` with a raw `TypeError` mid-merge.
  `load_doc` now runs `validate_candidate` over every
  existing record and refuses by name before any merge
  work (all 466 legacy records verified passing first, so
  enforcement breaks nothing). Evidence: corrupt fixture
  refused cleanly with destination untouched; no-candidate
  recompute on a copy reproduces records and summary
  exactly. Suites 206 default / 217 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 212 recorded: octacontagonal pyramid
  calculator CLI from scratch (tools 5, tok 22750+5910,
  cached 16312), external checker passed. Scorecard:
  213/213 projects.
- Comparison fallback summary fields type-checked: when a
  results file has no `results` list, compare falls back to
  stored summary fields — whose types were never checked.
  A string `pass_rate` crashed the table format with
  `ValueError` (reproduced pre-fix); other mistyped fields
  printed garbage counts. Load now requires `passed`/
  `total` ints >= 0, `pass_rate` in [0, 1], and finite
  non-negative means/error totals when present. Evidence:
  mistyped fixtures refused by name; real regeneration
  byte-identical. Suites 206 default / 217 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 213 recorded: octacontagonal prism
  calculator CLI from scratch (tools 4, tok 16437+7611,
  cached 7876), external checker passed. Scorecard:
  214/214 projects.
- Session clear() refuses symlinked paths: append/count/
  load already refused symlinked session paths (cycle
  115), but `clear()` deleted blindly — a planted
  symlinked `.autobuild/` let `/clear` delete a
  `session.jsonl` outside the workspace (verified: the
  outside victim was unlinked pre-fix). `clear()` now
  mirrors the append guards (base dir, sessions dir, and
  file symlink checks), and the `/clear` handler reports
  refusal honestly instead of claiming disk cleared
  (memory is still cleared; the message says the session
  file could not be removed). Normal clear unchanged.
  Tests `clear_refuses_symlinked_paths`; suites 207
  default / 218 http green, plus live REPL smoke
  (refusal message shown, outside file intact). Dogfood
  cycle 214 recorded: enneacontagonal pyramid calculator
  CLI from scratch (tools 9, tok 51688+12934, cached
  22280), external checker passed. Scorecard: 215/215
  projects.
- Init refuses a symlinked `.autobuild` dir: `init_project`
  created the config directory and template without
  checking whether `.autobuild` itself was a planted
  symlink — `create_dir_all` happily followed it and wrote
  the config outside the workspace (session-policy parity,
  cycle 115/214). Init now refuses with a named error when
  the final `.autobuild` component is a symlink (a
  symlinked workspace root, e.g. `/tmp` on macOS, is still
  fine). Test `init_refuses_symlinked_autobuild_dir`;
  suites 208 default / 219 http green, plus live smokes
  (symlinked init refused with outside untouched; normal
  init still creates). Dogfood cycle 215 recorded:
  hectagonal pyramid calculator CLI from scratch (tools 5,
  tok 23410+7279, cached 5048), external checker passed.
  Scorecard: 216/216 projects.
- Session reads share the symlink guard: append/clear
  refused symlinked `.autobuild`/`sessions/` parents
  (cycles 115/214) but count/load checked only the final
  file component, so a symlinked `sessions/` dir fed an
  outside transcript into startup counts and resume
  seeding. All four operations now share one
  `session_symlink_blocked` helper (base dir, sessions
  dir, and file checks), so the policy cannot drift
  between operations again. Test
  `session_reads_refuse_symlinked_parents`; suites 209
  default / 220 http green, plus live REPL splash smoke
  (foreign transcript behind symlinked sessions/ counts
  as 0). Dogfood cycle 216 recorded: hectagonal prism
  calculator CLI from scratch (tools 4, tok 16103+5445,
  cached 4804), external checker passed. Scorecard:
  217/217 projects.
- Shell capture temps cleaned by RAII guard: `run_shell`
  removed its `autobuild-shell-*` capture files only on
  the success/timeout paths; spawn and `try_wait` error
  returns (and a failed second temp creation) leaked
  them in the shared temp dir. A `TempFiles` drop guard,
  armed from the first created file, now removes both on
  every exit path; the success/timeout behavior is
  unchanged. Test `temp_files_guard_removes_on_drop`;
  suites 210 default / 221 http green, plus live smoke
  (temp count unchanged across direct runs). Dogfood
  cycle 217 recorded: enneacontagonal prism calculator
  CLI from scratch (tools 4, tok 16364+6455, cached
  12100), external checker passed. Scorecard: 218/218
  projects.
- Runner task ids must be single path components: the
  cycle-203 unknown-id check tested only
  `(TASKS_DIR / tid).is_dir()`, so `--tasks ../results`
  passed validation, escaped the tasks root, and read its
  prompt (and would run its `check.py`) from a sibling
  directory — recorded as a bogus FAIL at exit 0. Task ids
  now also require `Path(t).name == t` and not be
  `""`/`"."`/`".."`, refusing traversal selectors by name
  up front. Suites 210 default / 221 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 218 recorded: hectacontagonal pyramid
  calculator CLI from scratch (tools 5, tok 24060+11410,
  cached 19500), external checker passed. Scorecard:
  219/219 projects.
- Instances `instance_id` must be a single path component:
  the id becomes a directory under the work root
  (`work_root / iid`) where the runner clones and writes,
  but load validation checked only presence/type — a
  crafted data file with `../escape`, `a/b`, `""`, or
  `".."` ids escaped the work root (all reproduced
  pre-fix). `load_instances` now applies the cycle-218
  single-component rule per instance, refusing by
  index+value. Suites 210 default / 221 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 219 recorded: hectacontagonal prism
  calculator CLI from scratch (tools 6, tok 26330+5407,
  cached 20140), external checker passed. Scorecard:
  220/220 projects.
- Instances `repo`/`base_commit` shape-checked at load:
  key presence/types were validated (cycles 200/210), but
  values flowed into a clone URL (`github.com/<repo>.git`)
  and git checkout arguments unchecked — `../evil`,
  `-upload-pack=…`, `--detach`, and `../HEAD` were all
  accepted (reproduced pre-fix). `repo` must now be an
  owner/name slug (no leading-dash or dot segments) and
  `base_commit` a 7–64 char hex id, refusing by name.
  Evidence: all four crafted values refused post-fix;
  hyphenated real shapes (scikit-learn/, 40-hex) load.
  Suites 210 default / 221 http green (scripts-only
  change); mock bench 0/2 documented. Dogfood cycle 220
  recorded: base64url codec CLI from scratch (tools 7, tok
  32304+10219, cached 26400), external checker passed
  (first checker draft wrongly flagged correct padding;
  corrected — the agent was right). Scorecard: 221/221
  projects.
- Instances content validated at load: presence/type
  checks (cycles 200/210) still accepted an empty or
  whitespace-only `problem_statement` (a wasted full run
  on an empty issue), blank test ids in
  `FAIL_TO_PASS`/`PASS_TO_PASS` (select nothing or
  everything downstream), and an empty `FAIL_TO_PASS`
  list (vacuously "resolved"). Load now requires a
  non-blank problem statement, a non-empty FAIL_TO_PASS
  list, and non-blank entries in both test lists,
  refusing by file/index/field. Evidence: all five
  fixtures refused post-fix; a valid instance still
  loads. Suites 210 default / 221 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 221 recorded: chilogonal pyramid
  calculator CLI from scratch (tools 9, tok 56430+13281,
  cached 45704), external checker passed. Scorecard:
  222/222 projects.
- Instances test-id sets validated at load: presence/
  type/content checks (cycles 200–221) still accepted
  duplicate ids within `FAIL_TO_PASS`/`PASS_TO_PASS`
  (double-counted downstream) and, worse, the same test in
  both lists — demanding it must flip to pass AND must
  already pass, a contradictory verdict (all reproduced
  pre-fix). Load now refuses within-list duplicates and
  any FAIL_TO_PASS ∩ PASS_TO_PASS overlap by
  file/index/field/value. Evidence: all three fixtures
  refused post-fix; disjoint sets and a missing
  PASS_TO_PASS still load. Suites 210 default / 221 http
  green (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 222 recorded: hex/HSL color converter CLI
  from scratch (tools 6, tok 42055+28744, cached 32380),
  external checker passed vs colorsys reference (first
  checker draft wrongly equated hue 10 with hue 350;
  corrected — the agent matched the reference exactly).
  Scorecard: 223/223 projects.
- Instances file read bounded at 256MiB: `load_instances`
  read the whole operator data file with `read_text`
  before any validation — a ~300MiB fixture (valid JSON +
  trailing whitespace) loaded fully into memory in 2.1s,
  and missing/non-UTF-8 files crashed with raw
  tracebacks. Ingest now reads at most cap+1 bytes
  (256MiB is generous vs tens-of-MB cohort files; the cap
  holds even if the file grows mid-read), refuses
  oversized files by name before parsing, and maps
  unreadable/non-UTF-8 files to clean named refusals.
  Evidence: huge fixture refused in 0.17s post-fix;
  bad-UTF-8 and missing files refuse cleanly; a valid
  instance still loads. Suites 210 default / 221 http
  green (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 223 recorded: CSV summarizer CLI from
  scratch (tools 10, tok 91233+73723, cached 79328),
  external checker passed. Scorecard: 224/224 projects.
- Merge loader read bounded at 256MiB: `merge_official`'s
  `load_doc` still read whole files with `read_text`
  (cycle-223 pattern missed this loader): a ~300MiB
  fixture loaded fully in 1.7s, and non-UTF-8 input raised
  a raw `UnicodeDecodeError` traceback instead of a named
  refusal. `load_doc` now uses the same capped binary
  read (256MiB, generous vs MB-scale official.json files;
  bytes-actually-read so the cap holds under growth) and
  maps OSError/UnicodeDecodeError to clean named
  refusals. The missing-destination behavior (empty
  records) is unchanged. Evidence: huge fixture refused
  in 0.16s post-fix; bad-UTF-8 refuses cleanly; missing
  and valid files load as before. Suites 210 default /
  221 http green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 224 recorded: HTTP JSON API
  server from scratch (tools 7, tok 42042+8054, cached
  33440), external checker passed. Scorecard: 225/225
  projects.
- Compare loader read bounded at 256MiB: `compare.py`'s
  results loader was the last operator-facing whole-file
  `read_text` (cycles 223–224 pattern): a ~300MiB fixture
  loaded fully in 1.7s before shape validation, and
  non-UTF-8 input raised a raw `UnicodeDecodeError`
  traceback (the cycle-199+ named-refusal arc missed the
  decode step). The loader now uses the same capped
  binary read (256MiB; results files are MB-scale) and
  maps OSError/UnicodeDecodeError to clean named
  refusals. Missing-file (None) and valid-file behavior
  unchanged; `compare.py` reruns clean on the real
  results with byte-identical outputs. Evidence: huge
  fixture refused in 0.18s post-fix; bad-UTF-8 refuses
  cleanly. Suites 210 default / 221 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 225 recorded: markdown static-site
  generator from scratch (tools 6, tok 48972+44292,
  cached 29132), external checker passed. Scorecard:
  226/226 projects.
- Scorecard loader read bounded at 256MiB:
  `record_dogfood.load()` was the last whole-file
  `read_text` in the benchmark harness (cycles 223–225
  pattern): a ~300MiB fixture loaded fully in 1.8s before
  the cycle-198 integrity validation, and non-UTF-8 input
  raised a raw `UnicodeDecodeError` traceback. The
  loader now uses the same capped binary read (256MiB;
  the real scorecard is ~146KB and grows one record per
  cycle) and maps OSError/UnicodeDecodeError to clean
  named refusals. Missing-file (empty records) and valid
  behavior unchanged. Evidence: huge fixture refused in
  0.17s post-fix; bad-UTF-8 refuses cleanly. Suites 210
  default / 221 http green (scripts-only change); mock
  bench 0/2 documented. Dogfood cycle 226 recorded:
  multi-file bugfix in a synthetic shop package (tools
  17, tok 38877+3833, cached 31356), external checker
  passed (first checker draft over-specified the composed
  checkout rounding — exact-Decimal subtotal vs the cart's
  float contract — and carried a wrong hand expectation;
  corrected, the agent's pricing matched its docstrings
  exactly). Scorecard: 227/227 projects.
- Task prompt read bounded at 256KiB: `run_bench` read
  each task's `prompt.txt` whole (cycles 223–226 pattern
  reached the last benchmark-harness read): a 5MiB prompt
  fixture was read fully into memory, then the spawn died
  with a misleading E2BIG instead of a named per-task
  refusal. `run_task` now reads at most cap+1 bytes and
  raises a named ValueError past 256KiB (real prompts are
  a few KB), which the cycle-208 per-task isolation
  records as that task's FAIL while the cohort continues.
  Evidence: huge fixture refused by name pre-spawn;
  small prompt runs the normal path; mock bench
  unaffected. Suites 210 default / 221 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 227 recorded: terminal diagnosis of a
  broken deploy script (tools 12, tok 28034+2377, cached
  22804), external checker passed — all three seeded
  bugs fixed (script cwd, cwd-relative data path,
  string threshold hidden behind the first traceback).
  Scorecard: 228/228 projects.
- Eval test-file scan bounded + regular-only:
  `resolve_bare_ids` whole-read every `test_*.py` in the
  agent-produced repo clone (cycles 223–227 pattern
  reached the eval side): a `test_*.py` symlink to
  `/dev/zero` hung the read forever (reproduced with a
  20s timeout kill), and a 9.4MB test file was read
  whole. The scan now lstats each candidate, skips
  non-regular files (symlink/FIFO/device — same policy
  as the product tools, cycles 166/171), and reads at
  most 8MiB; a def beyond the cap falls back to the bare
  id, the pre-existing miss behavior. Evidence: zero
  symlink refused instantly post-fix; giant file capped
  with bare-id fallback; small defs still resolve; path
  ids pass through. Suites 210 default / 221 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 228 recorded: cron next-run calculator
  from scratch (tools 22, tok 242455+121800, cached
  188772), external checker passed vs an independent
  day-loop reference over 150 random expressions plus
  hand-known cases (Feb 29, dom/dow OR semantics,
  Sunday 0/7). Scorecard: 229/229 projects.
- Benchmark subprocess capture bounded: `run_bench`'s
  `run_group` captured child stdout/stderr through pipes
  via `communicate()`, so memory grew with child output
  (a 200MB-output fixture was captured wholly, in 1.6s,
  before this fix). Capture now redirects to temp files
  (the product shell's cycle-217 pattern) and reads back
  at most 4MiB head + 4MiB tail with a disclosed
  truncation marker — the head keeps early errors and
  the tail keeps the end-of-run perf line `parse_perf`
  depends on; downstream consumers already slice tails.
  Timeout kills (process-group SIGKILL) and partial
  output on `TimeoutExpired` are unchanged; small
  outputs are byte-identical. Evidence: 200MB fixture
  now returns 8.39MB with head/perf-tail/marker intact;
  small output and exit codes exact; timeout path
  verified. Suites 210 default / 221 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 229 recorded: README generated from an
  undocumented package (tools 8, tok 15238+2109, cached
  12344), external checker passed (AST ground-truth
  coverage + executed usage block with recomputed
  outputs). Scorecard: 230/230 projects.
- Official-runner subprocess capture bounded:
  `run_official.run_group` had the identical unbounded
  pipe capture fixed in `run_bench` last cycle (cycle
  229) — a 200MB-output fixture was captured wholly into
  runner memory pre-fix, on the eval/git/agent paths of
  long cohorts. It now uses the same temp-file capture
  with 4MiB head + 4MiB tail readback and disclosed
  truncation marker; timeout process-group kills,
  exit codes, small-output bytes, partial output on
  timeout, and the cycle-188 env key scrub /
  `pass_key` behavior are all verified unchanged.
  Evidence: 200MB fixture returns 8.39MB with head and
  tail intact; scrubbed child env has no key, `pass_key`
  child sees it. Suites 210 default / 221 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 230 recorded: file-backed URL shortener
  CLI from scratch (tools 10, tok 52263+29714, cached
  39920), external checker passed. Scorecard: 231/231
  projects.
- Task checkers read agent files bounded at 1MiB: the
  read-based checkers (readme-from-code, project-scaffold,
  rust-bugfix, terminal-fix-script, csv-totals) whole-read
  agent-produced files — a 200MB padding README not only
  blew checker memory to 410MB RSS, it PASSed (contains
  the needles, length > 300). Each checker now reads at
  most cap+1 bytes and fails cleanly
  ("<path> too large") past 1MiB, which the runner records
  as that task's FAIL. Evidence: 200MB fixture now
  refuses at 26MB RSS; pass fixtures for readme/scaffold/
  csv still PASS; oversize fixtures fail by name in
  scaffold/csv/rust/terminal; small rust file still
  reaches its needle assert. Suites 210 default / 221
  http green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 231 recorded: Rust CLI todo
  app from scratch (tools 12, tok 136371+140471, cached
  114800), external checker passed (fresh build +
  scripted sequences). Scorecard: 232/232 projects.
- Checker subprocess capture bounded: the rust-bugfix
  and terminal-fix-script checkers captured subprocess
  output with `capture_output=True` (cycles 229–231
  pattern reached the last two capture sites): a
  chatty `run_tests.sh` emitting 200MB drove the
  terminal checker to 608MB RSS pre-fix. Both checkers
  now redirect to a temp file and read back only the
  last 64KiB (where verdicts like `OK` and failure
  diagnostics live); exit codes and timeouts unchanged.
  Evidence: chatty fixture PASSes at 11MB RSS; failing
  script still FAILs with its diagnostic tail intact; a
  minimal passing cargo project PASSes the rust checker
  through the new path. Suites 210 default / 221 http
  green (scripts-only changes); mock bench 0/2
  documented. Dogfood cycle 232 recorded: file
  splitter/joiner with sha256 manifest from scratch
  (tools 15, tok 193009+125662, cached 146568),
  external checker passed (first checker draft pinned
  ValueError for bool chunk_size; the agent's TypeError
  bool-as-non-int reading accepted, checker corrected).
  Scorecard: 233/233 projects.
- Eval candidate walk bounded at 250k entries, done
  once: `resolve_bare_ids` re-ran an unbounded `rglob`
  over the agent-produced clone for every bare id
  (cycle-228 bounded the reads, not the walk): a
  270k-entry fixture tree took 1.0s for two missing ids
  with a full rescan per id, and nothing structural
  stopped a multi-million-entry tree from consuming
  eval time in-process. Candidates are now collected by
  a single `os.walk` (venv pruned, symlinked dirs not
  followed) that examines at most 250,000 entries —
  generous vs tens-of-thousands-entry real repos —
  and reused for every id; trees past the cap yield
  the candidates found so far, misses falling back to
  bare ids as always. Evidence: 270k fixture resolves
  two missing ids in 0.4s via one capped walk; small
  repos, venv pruning, the cycle-228 `/dev/zero` skip,
  and path-id passthrough all unchanged. Suites 210
  default / 221 http green (scripts-only change); mock
  bench 0/2 documented. Dogfood cycle 233 recorded:
  JSONL log analyzer CLI from scratch (tools 6, tok
  27921+7162, cached 17580), external checker passed.
  Scorecard: 234/234 projects.
- Bench summary persisted incrementally: `run_bench`
  kept results only in memory until the final write, so
  a hard interrupt mid-cohort (SIGINT is not caught by
  the per-task `except Exception`) lost every completed
  task — reproduced with a wrapper binary that hangs
  on task 2: after SIGINT no summary file existed at
  all. The runner now rebuilds the summary (same
  aggregates as the final write) and atomically writes
  it after each task, so `--out` always holds every
  completed result; the final write is unchanged.
  Evidence: same interrupt scenario now preserves the
  first task's record in a valid summary; normal
  completion produces the identical two-task summary.
  Suites 210 default / 221 http green (scripts-only
  change); mock bench 0/2 documented. Dogfood cycle
  234 recorded: busy-interval merger CLI from scratch
  (tools 8, tok 36996+9441, cached 27168), external
  checker passed. Scorecard: 235/235 projects.
- Official summary persisted incrementally per
  instance: `run_official` had the same end-only write
  as run_bench had before cycle 234 — worse here,
  since instances take minutes each (clone + agent +
  eval), so an interrupt lost potentially hours of
  cohort records. Reproduced with a stubbed
  `run_instance` (instance 1 returns, instance 2
  raises KeyboardInterrupt, which the per-instance
  `except Exception` cannot catch): no output file
  existed. The runner now rebuilds the summary via
  `build_summary()` and atomically writes it after
  every instance; the final write and report are
  unchanged. Evidence: same interrupt scenario now
  preserves instance 1's record with consistent
  aggregates; stubbed normal completion produces the
  identical two-instance summary. Suites 210 default /
  221 http green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 235 recorded: unit
  conversion CLI from scratch (tools 6, tok
  29253+12287, cached 23212), external checker passed.
  Scorecard: 236/236 projects.
- Bench workspaces cleaned after each task: `run_bench`
  created a fresh temp workspace per task and never
  removed it — 856 had accumulated in /tmp (every mock
  run adds two), with no registry and no reuse value
  (unlike the official runner's per-instance clones).
  Workspaces are now removed in a `finally` after the
  checker runs; `AUTOBUILD_BENCH_KEEP_WORKSPACE=1`
  retains them for debugging, and the recorded
  `workspace` field is empty exactly when cleaned.
  Evidence: mock runs no longer grow the pile (856
  before/after), keep-env retains and records the path;
  the accumulated pile was removed. Suites 210 default
  / 221 http green (scripts-only change); mock bench
  0/2 documented. Dogfood cycle 236 recorded as the
  first honest FAIL (scorecard 236/237): the INI-parser
  build fell into the empty-reply loop — repeated
  compaction + nudges and `list_files` calls for 51
  turns, zero files written, budget exhausted. That
  failure mode is now the top recovery-hardening
  target. Scorecard: 236/237 projects.
- Empty-reply abort caps: the agent loop used to
  respond to empty provider replies with compaction +
  nudges until max_turns (49 empty turns in the RED
  test; cycle 236's live failure burned 51 turns and
  488s writing nothing). Runs now abort with a named
  reason after 6 consecutive empty replies, or 12
  empty replies without any mutation (read-only
  circling resets the streak but not the total; a
  successful edit resets it). Tests
  `empty_reply_storm_aborts_early` and
  `empty_replies_without_mutation_abort` pin both caps;
  the pre-existing recovery test (2 empties then done)
  still passes. Suites 212 default / 223 http green.
  Dogfood cycle 237 (INI-parser retry) recorded as FAIL
  (scorecard 236/238): the provider again returned only
  empty replies, but the abort fired live at turn 10
  in 74s with the named reason (vs 51 turns/489s in
  cycle 236) — failure is now fast and honest, though
  the underlying provider behavior remains. Mock bench
  0/2 documented.
- Reasoning-max models get a 16384 completion budget:
  root cause of the cycle 236/237 empty-reply failures
  found by live probe — an agent-shaped request (system
  prompt + tools + task) at the fixed `max_tokens=4096`
  with reasoning effort max returned `finish=length`
  with reasoning consuming 4094/4096 tokens and empty
  content; the same request at 16384 returned a normal
  tool call. A plain-text request was unaffected
  (reasoning ~200 tokens), which is why this only bit
  on dense agent prompts. `max_tokens` is now 16384
  exactly when `reasoning_effort_for(model) == "max"`,
  4096 otherwise (other models' payloads unchanged).
  Test `reasoning_max_models_get_larger_completion_budget`
  captures the wire body for both model classes. Suites
  212 default / 224 http green. Dogfood cycle 238
  recorded: INI parser retry 3 PASSES with the fixed
  binary (tools 9, tok 56847+20420, cached 49416) —
  the same prompt that failed twice now builds clean.
  Scorecard: 237/239 projects.
- Finish-reason-aware length retry: `AssistantReply`
  now carries the provider's `finish_reason` (was
  dropped in parsing), and `HttpProvider` detects the
  exhaustion signature — reasoning-max request,
  finish=length, empty content, no tool calls — and
  retries once WITHOUT the reasoning request (visible
  progress over silent thinking), summing both
  attempts' usage into the returned accounting.
  Non-reasoning models never take this path (payload
  and behavior unchanged, pinned by test). Tests
  `parse_captures_finish_reason` and
  `length_exhausted_empty_retries_without_reasoning`
  (local-server scripted replies asserting the second
  body drops `reasoning` and usage sums). Suites 212
  default / 226 http green. Dogfood cycle 239
  recorded: word-frequency CLI from scratch (tools 7,
  tok 44848+14259, cached 36000), external checker
  passed. Scorecard: 238/240 projects.
- Official runner gains `--prune-work`: instance work
  dirs (clone + venv per instance) were retained
  forever — measured 41G across 177 dirs in
  `benchmarks/official-work`, with no reclaim path
  short of hand-deleting (disk at 66% when measured).
  With the flag, each instance's work dir is removed
  after its record is persisted (incremental write
  first, so pruning can never lose results); default
  remains retain-for-trial-reuse. Evidence (stubbed
  instance run): flag refuses as unrecognized pre-fix;
  post-fix the dir is gone with the flag and retained
  without it. Suites 212 default / 226 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 240 recorded: markdown table formatter
  from scratch (tools 7, tok 40310+19326, cached
  23584), external checker passed. Scorecard: 239/241
  projects.
- Bench fails fast on a missing agent binary:
  `--binary /nonexistent/autobuild` used to record an
  identical runner-exception FAIL per task and exit 0
  with a bogus 0/N summary indistinguishable from
  genuine agent failures (measured). Startup now
  refuses by name (`agent binary not executable: ...`,
  exit 1, no summary written) before any task runs,
  joining the cycle-203/204 selector validations.
  Evidence: missing path and directory-as-binary both
  refuse instantly post-fix; normal mock bench
  unaffected. Suites 212 default / 226 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 241 recorded: number-to-words CLI from
  scratch (tools 5, tok 18432+4629, cached 14904),
  external checker passed. Scorecard: 240/242
  projects.
- Official runner fails fast on a missing agent:
  `run_official` validated neither `--binary`
  (autobuild mode) nor the frontier CLI on PATH (frontier-CLI mode),
  so a missing agent surfaced deep inside instance
  1's agent stage instead of at startup (cycle-241
  pattern). Startup now refuses by name before any
  instance runs: `agent binary not executable: ...`
  or `agent binary not found on PATH: frontier-cli`.
  Evidence (stubbed `run_instance` counting calls):
  missing autobuild binary and PATH-stripped frontier CLI
  both refuse with zero instance calls post-fix;
  present frontier CLI proceeds normally. Suites 212 default
  / 226 http green (scripts-only change); mock bench
  0/2 documented. Dogfood cycle 242 recorded: Roman
  numeral converter from scratch (tools 6, tok
  27704+12987, cached 22956), external checker passed.
  Scorecard: 241/243 projects.
- Official runner fails fast without git: `git` is a
  hard dependency of every instance (clone/checkout/
  clean) but was never validated at startup — with git
  absent from PATH the cohort proceeded and only
  failed deep in instance setup (cycle-241/242
  pattern; `uv` deliberately not required since
  `make_venv` falls back to `python -m venv`).
  Startup now refuses by name (`git not found on
  PATH: run_official requires git`) before any
  instance runs. Evidence (stubbed `run_instance`):
  PATH-stripped cohort proceeded pre-fix (1 call);
  post-fix refuses with zero calls, and proceeds
  normally with git present. Suites 212 default / 226
  http green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 243 recorded: strict
  SemVer parser/comparator from scratch (tools 6, tok
  37070+9321, cached 29612), external checker passed
  (first checker draft carried one wrong expected
  sign; removed — agent matched the reference).
  Scorecard: 242/244 projects.
- Official runner probes output/work dirs at startup:
  an unwritable `--out` parent raised a raw `OSError`
  traceback at the pre-loop mkdir, and an uncreatable
  `--work-root` only failed deep inside instance 1
  (both reproduced pre-fix). Startup now creates both
  directories up front and refuses by name
  (`cannot create output directory ...` /
  `cannot create work root ...`) before any instance
  runs (cycles 241–243 pattern). Evidence: both bad
  paths refuse with zero instance calls post-fix;
  normal stubbed run unaffected. Suites 212 default /
  226 http green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 244 recorded: dice-notation
  roller from scratch (tools 7, tok 44657+8357, cached
  36768), external checker passed. Scorecard: 243/245
  projects.
- Bench output-dir creation refuses by name:
  `run_bench`'s `--out` parent `mkdir` raised a raw
  `OSError` traceback on unwritable paths (measured
  with `--out /proc/nope/out.json`), unlike every
  other startup refusal in the harness. It now raises
  `cannot create output directory <path>: <err>`
  (cycle-244 pattern). Evidence: bad path refuses
  cleanly at exit 1 post-fix; normal mock bench
  unaffected. Suites 212 default / 226 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 245 recorded: IPv4 analyzer CLI from
  scratch (tools 5, tok 24271+6890, cached 14392),
  external checker passed. Scorecard: 244/246
  projects.
- Bench refuses a directory as `--out` at startup:
  an existing directory passed as `--out` was only
  discovered when the first incremental summary write
  tried to replace it — after task 1 had already run,
  dying with a `PermissionError` traceback naming a
  `.tmp` sibling, never `--out` (measured). Startup
  now refuses by name (`output path is a directory:
  ...`) alongside the other fail-fast validations.
  Evidence: `--out /tmp` refuses instantly post-fix;
  normal mock bench unaffected. Suites 212 default /
  226 http green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 246 recorded: Luhn
  check-digit CLI from scratch (tools 5, tok
  23282+6489, cached 18360), external checker passed.
  Scorecard: 245/247 projects.
- Official runner refuses a directory as `--out`:
  the cycle-246 run_bench check had no counterpart
  here, where instances take minutes each — a
  directory `--out` was discovered only when the
  first incremental write tried to replace it,
  after a full instance ran (stub-reproduced:
  instance executed, then `PermissionError` on a
  `.tmp` sibling). Startup now refuses by name
  (`output path is a directory: ...`) before any
  instance runs. Evidence: `--out /tmp` refuses with
  zero instance calls post-fix; normal stubbed run
  unaffected. Suites 212 default / 226 http green
  (scripts-only change); mock bench 0/2 documented.
  Dogfood cycle 247 recorded: relative-time humanizer
  from scratch (tools 6, tok 22984+6270, cached 17580),
  external checker passed. Scorecard: 246/248
  projects.
- Merge refuses missing candidate files by name:
  `load_doc`'s missing-file empty default (correct
  for a first-time destination) was also used for
  candidate files, so a typo'd candidate path
  silently "merged 0" at exit 0 and rewrote the
  destination summary (measured). Candidates must
  now exist (`refusing to merge: candidate not
  found: ...`, exit 1) before loading; destination
  missing-file behavior is unchanged. Evidence:
  missing candidate refuses post-fix; valid merge
  and first-merge-to-fresh-destination still work.
  Suites 212 default / 226 http green (scripts-only
  change); mock bench 0/2 documented. Dogfood cycle
  248 recorded: Caesar cipher CLI from scratch (tools
  5, tok 24153+6805, cached 18232), external checker
  passed. Scorecard: 247/249 projects.
- Merge destination creation refuses by name: the
  destination parent `mkdir` in `merge_official` was
  the last uncaught directory creation in the harness
  — an uncreatable `--out` parent tracebacked with a
  raw `OSError` after candidates were processed
  (measured with `/proc/nope`). It now refuses in
  the merge refusal style (`refusing to merge:
  cannot create output directory ...`, exit 1).
  Evidence: bad parent refuses cleanly post-fix;
  valid merge unaffected. Suites 212 default / 226
  http green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 249 recorded: file
  fingerprint/manifest CLI from scratch (tools 6, tok
  36492+15125, cached 28972), external checker passed.
  Scorecard: 248/250 projects.
- Compare writes refuse by name on OSError: the two
  output writes in `compare.py` (comparison.md/json
  pair) raised a raw traceback naming a `.tmp`
  sibling when the results dir was unwritable
  (measured via monkeypatched RESULTS). Both writes
  now refuse with `cannot write comparison outputs
  in <dir>: <err>` (cycles 241–249 pattern). Evidence:
  bad dir refuses cleanly post-fix; normal rerun
  regenerates byte-identical outputs (clean git
  status on results). Suites 212 default / 226 http
  green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 250 recorded: seeded
  UUIDv4 tool from scratch (tools 5, tok 20548+6464,
  cached 14648), external checker passed. Scorecard:
  249/251 projects.
- Recorder writes refuse by name on OSError: both
  `record_dogfood` writes (scorecard JSON and the
  regenerated DOGFOOD.md) raised raw tracebacks naming
  a `.tmp` sibling when unwritable (measured via
  monkeypatched paths). A `write_named` wrapper now
  refuses with `cannot write <path>: <err>` for both
  (cycles 241–250 pattern). Evidence: bad JSON and
  bad MD paths each refuse cleanly post-fix (JSON
  write still precedes the MD write, as before);
  normal `--add` unaffected (real scorecard untouched
  during verification). Suites 212 default / 226 http
  green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 251 recorded: Hamming(7,4)
  codec from scratch (tools 11, tok 68575+50313,
  cached 58352), external checker passed. Scorecard:
  250/252 projects.
- Empty provider endpoint fails fast by name: a
  misconfigured empty/whitespace endpoint made
  `http_chat` burn all retry attempts plus backoff
  (measured 5.0s) before an opaque transport error.
  It now returns immediately with `empty endpoint:
  set AUTOBUILD_ENDPOINT or --endpoint ...`. Test
  `empty_endpoint_fails_fast_with_named_error` pins
  both the message and the <2s bound. Suites 212
  default / 227 http green; release http build ok;
  mock bench 0/2 documented. Dogfood cycle 252
  recorded: ISBN-10/13 validator/converter from
  scratch (tools 5, tok 32104+16679, cached 23864),
  external checker passed. Scorecard: 251/253
  projects.
- Empty model/key fail fast by name: the cycle-252
  endpoint guard's siblings — an empty model earned
  an opaque 400 after 3 attempts, an empty key an
  opaque 401 after 3 attempts (RED measured 5.0s).
  `http_chat` now refuses both immediately (`empty
  model: set AUTOBUILD_MODEL or --model ...` /
  `empty api key: set AUTOBUILD_API_KEY ...`), at
  the same single seam as the endpoint guard. Test
  `empty_model_or_key_fails_fast_with_named_error`
  pins messages and the <2s bound. Suites 212
  default / 228 http green; release http build ok;
  mock bench 0/2 documented. Dogfood cycle 253
  recorded: Morse code translator from scratch
  (tools 7, tok 42730+11733, cached 35360), external
  checker passed. Scorecard: 252/254 projects.
- Schemeless provider endpoint fails fast by name:
  cycles 252–253 guarded empty endpoint/model/key;
  a schemeless endpoint (`127.0.0.1:9/chat`,
  `ftp://...`) had the same shape — opaque ureq URL
  errors after all retries (RED measured 5.0s).
  `http_chat` now requires an `http://`/`https://`
  prefix (case-insensitive) at the same guard seam,
  refusing instantly with the remedy named. Test
  `schemeless_endpoint_fails_fast_with_named_error`
  pins message + <2s bound for three shapes. Suites
  212 default / 229 http green; release http build
  ok; mock bench 0/2 documented. Dogfood cycle 254
  recorded: Vigenere cipher CLI from scratch (tools
  7, tok 37140+5546, cached 30496), external checker
  passed (first checker draft mis-cased one
  expectation; agent was correct). Scorecard: 253/255
  projects.
- Hostless/spaced endpoints fail fast by name: the
  scheme guard (cycle 254) still let `http://` with
  no host and URLs with embedded whitespace burn all
  ureq attempts (RED measured 5.0s). The guard now
  also requires a non-empty host part and no
  whitespace anywhere in the endpoint, refusing with
  `malformed endpoint: expected http:// or https://
  followed by a host ...`. Test
  `hostless_or_spaced_endpoint_fails_fast` pins four
  shapes + <2s bound. Suites 212 default / 230 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 255 recorded: grade
  converter CLI from scratch (tools 6, tok
  33510+17747, cached 25644), external checker passed.
  Scorecard: 254/256 projects.
- Endpoint host-part validation completes the guard
  family: cycle 255 checked that something follows
  the scheme, but `http:///path` and `http://?q=1`
  still passed with an empty host part (RED measured
  5.0s of opaque retries). The guard now extracts
  the host part (up to the first `/`, `?`, or `#`)
  and refuses empty hosts as malformed endpoints at
  the same seam. Test `empty_host_endpoint_fails_fast`
  pins three shapes + <2s bound. Suites 212 default /
  231 http green; release http build ok; mock bench
  0/2 documented. Dogfood cycle 256 recorded: exact
  age calculator from scratch (tools 6, tok
  43078+23031, cached 31276), external checker passed.
  Scorecard: 255/257 projects.
- Whitespace model ids fail fast by name: model ids
  never contain whitespace, but `"my model"` earned an
  opaque provider 400 after all retries (RED measured
  5.0s). The guard family (cycles 252–256) now also
  refuses trimmed-internal-whitespace models at the
  same seam with `malformed model: model ids contain
  no whitespace ...`. Test
  `spaced_model_fails_fast_with_named_error` pins
  three shapes + <2s bound. Suites 212 default / 232
  http green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 257 recorded: prime-number
  toolkit from scratch (tools 7, tok 35198+7199,
  cached 29728), external checker passed. Scorecard:
  256/258 projects.
- Whitespace API keys fail fast by name: the guard
  family (cycles 252–257) completes — a key with
  interior whitespace passes `clean_api_key` (ends
  trimmed, interior verbatim) and otherwise earns an
  opaque 401 after all retries (RED measured 5.0s).
  `http_chat` now refuses trimmed keys containing
  whitespace (`malformed api key: contains
  whitespace ...`) at the same seam. Test
  `spaced_api_key_fails_fast_with_named_error` pins
  three shapes + <2s bound. Suites 212 default / 233
  http green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 258 recorded: BMI
  calculator from scratch (tools 5, tok 24439+15641,
  cached 19000), external checker passed. Scorecard:
  257/259 projects.
- Endpoint host sub-part validation: the cycle-255
  guard accepted `http://:8080/chat` (port-only),
  `http://@/chat` (userinfo-only), and `http://[]/`
  (empty IPv6 brackets) — all hostless in substance,
  all earning opaque ureq errors after retries (RED
  measured 5.0s). The guard now strips userinfo and
  bracketed-IPv6 syntax and requires a non-empty
  host before any port. Test
  `empty_host_before_port_fails_fast` pins the four
  shapes plus a valid `[::1]:9` endpoint that must
  NOT be refused by the guard. Suites 212 default /
  234 http green; release http build ok; mock bench
  0/2 documented. Dogfood cycle 259 recorded: bill
  splitter CLI from scratch (tools 6, tok
  28875+7977, cached 23724), external checker passed.
  Scorecard: 258/260 projects.
- Endpoint port validation completes the guard
  family: non-numeric (`host:abc`) and empty
  (`host:`) ports passed the cycle-259 host check
  and earned opaque ureq errors after all retries
  (RED measured 5.0s). The malformed-endpoint guard
  now also requires a present port to be all digits
  (bracketed IPv6 handled separately). Test
  `bad_port_endpoint_fails_fast` pins three refused
  shapes plus a valid numeric port that must reach
  a real connection attempt. Suites 212 default /
  235 http green; release http build ok; mock bench
  0/2 documented. Dogfood cycle 260 recorded:
  arbitrary-base converter from scratch (tools 9, tok
  48103+11995, cached 24584), external checker passed.
  Scorecard: 259/261 projects.
- Out-of-range endpoint ports fail fast: numeric
  ports above 65535 passed the cycle-260 digit check
  and earned opaque ureq errors after all retries
  (RED measured 5.0s). The malformed-endpoint guard
  now also range-checks the port (leading-zero-safe,
  overflow-safe). Test
  `out_of_range_port_fails_fast` pins 99999/65536/
  bracketed-70000 refusals plus valid 65535 reaching
  a real connection attempt. Suites 212 default /
  236 http green; release http build ok; mock bench
  0/2 documented. Dogfood cycle 261 recorded: Collatz
  toolkit from scratch (tools 5, tok 20712+5181,
  cached 7480), external checker passed. Scorecard:
  260/262 projects.
- Case-insensitive extraction maps byte offsets:
  `extract_after_ci` searched the lowercased haystack
  and applied the resulting byte offset to the
  ORIGINAL string under the assumption that
  lowercasing preserves byte length — false for 'İ'
  (2 bytes -> 3-byte lowercase) and 'K' Kelvin sign
  (3 bytes -> 'k'), yielding wrong remainders or
  mid-char slice panics for prompts containing such
  characters before a direct-grammar keyword. The
  search now builds a per-char offset map from
  lowered chars back to original byte offsets (with
  an end sentinel). Test
  `extract_after_ci_survives_unicode_lowercase_length_changes`
  pins both expanding and shrinking cases. Suites
  213 default / 237 http green. Dogfood cycle 262
  recorded as FAIL (scorecard 260/263): Game of Life
  simulation core matched the independent reference
  exhaustively (still lifes, blinker, glider, 200-
  generation random grids), but every CLI error was
  printed to stdout instead of the specified stderr
  — recorded honestly rather than weakening the
  checker. Mock bench 0/2 documented.
- Bench validates `--provider` at startup: a typo'd
  provider name passed through to the agent binary,
  whose factory then failed every task individually
  (ErrorProvider per task) while the runner exited 0
  with a bogus 0/N summary (measured). Startup now
  mirrors the factory's normalization (trim +
  lowercase, empty counts as http) and refuses
  unknown names by name before any task runs.
  Evidence: `--provider bogus` refuses instantly
  post-fix with no summary; `--provider MOCK` still
  runs (factory is case-insensitive). Suites 213
  default / 237 http green (scripts-only change);
  mock bench 0/2 documented. Dogfood cycle 263
  recorded: configurable FizzBuzz engine from scratch
  (tools 7, tok 45177+13707, cached 29984), external
  checker passed. Scorecard: 261/264 projects.
- Bench refuses empty endpoint/model for http:
  `--endpoint ""` / `--model " "` launched the cohort
  and failed inside task 1's agent run at exit 0
  (measured), even though the binary now names those
  errors itself (cycles 252–258). Startup mirrors
  the provider normalization and refuses both by
  name for http (and empty-as-http) providers; the
  mock provider is unaffected since it ignores both
  fields. Evidence: empty endpoint and blank model
  refuse instantly post-fix; mock run with empty
  endpoint/model still executes. Suites 213 default /
  237 http green (scripts-only change); mock bench
  0/2 documented. Dogfood cycle 264 recorded: seeded
  shuffle/sample tool from scratch (tools 5, tok
  26114+11736, cached 19512), external checker passed.
  Scorecard: 262/265 projects.
- Official runner refuses blank model env at
  startup: for the autobuild agent the model comes
  from `AUTOBUILD_MODEL` (falling back to a default
  inside `run_autobuild` only when unset), so a
  blank-but-set value sailed into instance 1 and
  failed deep in its agent run (cycle-264 pattern).
  Startup now refuses (`empty model: set
  AUTOBUILD_MODEL ...`) before any instance when
  the resolved model is blank; unset keeps the
  default. Evidence (stubbed instances): blank and
  whitespace models refuse with zero calls post-fix;
  unset and set models proceed. Suites 213 default /
  237 http green (scripts-only change); mock bench
  0/2 documented. Dogfood cycle 265 recorded: seeded
  password generator from scratch (tools 7, tok
  42678+10996, cached 26656), external checker passed.
  Scorecard: 263/266 projects.
- Bench refuses incomplete tasks at startup: a
  selected task missing `prompt.txt` or `check.py`
  was only discovered after the agent's full turn
  ran (missing prompt → per-task isolation FAIL;
  missing check.py → agent turn spent, then checker
  spawn failure recorded as ordinary FAIL). Startup
  now validates both files for every selected task
  and refuses by name (`task file(s) missing: [...]`)
  alongside the unknown/duplicate selector checks
  (cycles 203–204). Evidence (patched TASKS_DIR):
  missing check.py and missing prompt.txt both
  refuse instantly post-fix; a complete stub task
  runs and passes. Suites 213 default / 237 http
  green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 266 recorded:
  tic-tac-toe board analyzer from scratch (tools 8,
  tok 42031+10627, cached 24468), external checker
  passed (exhaustive 3^9 comparison). Scorecard:
  264/267 projects.
- Bench refuses empty task files at startup: cycle
  266 checked existence, but a zero-byte `check.py`
  exits 0 in Python — every agent vacuously PASSes
  (measured: whitespace-only prompt + empty checker
  scored 1/1 PASS pre-fix) — and a whitespace-only
  `prompt.txt` gives the agent nothing to do. Startup
  now also refuses empty prompts (bounded read,
  stripped-empty) and zero-size checkers by name,
  listing exactly which files. Evidence: both-empty,
  prompt-only, and checker-only fixtures each refuse
  post-fix; a complete stub task still runs. Suites
  213 default / 237 http green (scripts-only change);
  mock bench 0/2 documented. Dogfood cycle 267
  recorded: word-length histogram CLI from scratch
  (tools 6, tok 28369+10922, cached 23212), external
  checker passed. Scorecard: 265/268 projects.
- Checker outer timeout exceeds inner timeouts:
  `run_bench` killed checkers at a hardcoded 120s,
  but the rust-bugfix checker allows its inner
  `cargo test` 600s (and terminal's 120s raced the
  outer cap exactly) — a legitimate 125s checker was
  killed and recorded FAIL (measured). The outer cap
  is now 660s, above every inner checker timeout.
  Suites 213 default / 237 http green (scripts-only
  change); mock bench 0/2 documented. Dogfood cycle
  268 recorded: greedy text wrapper from scratch
  (tools 6, tok 24447+5345, cached 13612), external
  checker passed. Scorecard: 266/269 projects.
- Control characters in provider config fail fast:
  endpoint/model/key guards (cycles 252–261) covered
  empty/whitespace/scheme/host/port shapes, but
  embedded control characters (`exa\u{1}mple`,
  `te\u{7}st`) passed every check and earned opaque
  ureq header/URL errors after all retries (RED
  measured 5.0s). The guard seam now also refuses
  control characters in all three fields with the
  same remedy-naming messages. Test
  `control_chars_in_config_fail_fast` pins all three
  fields + <2s bound. Suites 213 default / 238 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 269 recorded as FAIL
  (scorecard 266/270): Pig Latin core matched the
  independent reference, but single-uppercase-letter
  runs took the Capitalized branch instead of the
  specified ALL-CAPS branch (`I` -> `Iway` vs
  `IWAY`; 251/500 random texts contain such a run).
- Doctor marks empty endpoints explicitly: an
  empty/whitespace endpoint rendered as a blank in
  doctor//model output, indistinguishable from a
  rendering bug. `endpoint_display_for` now shows
  `(empty)` (keeping the `(unused)` suffix semantics;
  the plaintext branch cannot fire on empty). Test
  `endpoint_display_marks_empty_endpoint` pins all
  three dialed/unused shapes. Suites 214 default /
  239 http green; release http build ok; mock bench
  0/2 documented. Dogfood cycle 270 recorded:
  Pomodoro session planner from scratch (tools 5,
  tok 31240+7670, cached 8376), external checker
  passed. Scorecard: 267/271 projects.
- Doctor marks empty models explicitly: the model
  line had the same blank-render flaw as the
  endpoint (cycle 270) — `model=` with nothing after
  it. A shared `model_display_for` now renders
  `(empty)` for blank models in both doctor and
  `/model`, keeping the 120-char clip otherwise.
  Test `doctor_marks_empty_model` pins the helper
  and the doctor line. Suites 215 default / 240 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 271 recorded: full text
  justifier from scratch (tools 6, tok 35609+11191,
  cached 28588), external checker passed. Scorecard:
  268/272 projects.
- Doctor marks the default provider explicitly: an
  empty provider name (factory default = http)
  rendered as a blank `provider=` in doctor and
  `/model` (cycles 270–271 pattern for endpoint and
  model). A shared `provider_display_for` now
  renders `(default)` for blank names at both sites,
  keeping unknown-provider marking intact. Test
  `doctor_marks_default_provider` pins helper and
  doctor line. Suites 216 default / 241 http green;
  release http build ok; mock bench 0/2 documented.
  Dogfood cycle 272 recorded: currency converter
  from scratch (tools 5, tok 24681+12539, cached
  18744), external checker passed. Scorecard:
  269/273 projects.
- Doctor marks missing workspaces: a workspace path
  that does not exist printed bare in doctor, while
  the lessons line already distinguishes missing /
  outside-jail / unreadable states. A shared
  `workspace_display_for` now appends `(missing)`
  when the path does not exist (existence only;
  nothing is created). Test
  `doctor_marks_missing_workspace` pins both the
  missing and existing shapes. Suites 217 default /
  242 http green; release http build ok; mock bench
  0/2 documented. Dogfood cycle 273 recorded:
  duration formatter/parser from scratch (tools 5,
  tok 23177+22798, cached 16824), external checker
  passed (first checker draft wrongly listed valid
  two-part `01:00` as a rejection; corrected).
  Scorecard: 270/274 projects.
- Doctor distinguishes file-as-workspace: cycle 273
  marked nonexistent workspaces `(missing)`, but a
  regular file used as workspace exists and printed
  bare — every tool would then fail inside the jail
  obscurely. `workspace_display_for` now reports
  `(not a directory)` for existing non-directories
  (stat-only, three-way: dir / file / missing).
  Test `doctor_marks_missing_workspace` extended
  with the file shape. Suites 217 default / 242 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 274 recorded: progress
  bar renderer from scratch (tools 6, tok
  36962+12684, cached 29612), external checker passed
  (first checker draft miscounted literal dashes;
  agent was correct). Scorecard: 271/275 projects.
- Doctor treats whitespace-only config as off:
  whitespace-only `verify_command`/`lessons_file`
  rendered blank-plus-annotation ((needs shell
  consent) / (missing)) instead of `off`. Both doctor
  checks now trim before the empty test. Test
  `doctor_marks_whitespace_verify_and_lessons_off`
  pins both lines. Suites 218 default / 243 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 275 recorded: stopwatch
  lap analyzer from scratch (tools 6, tok
  33122+10630, cached 23980), external checker passed.
  Scorecard: 272/276 projects.
- Doctor effort claim mirrors the chat guards: the
  endpoint validation accumulated in `http_chat`
  (cycles 252–261) was open-coded there, while
  doctor computed "effort sent" from provider+key
  alone — so blank-model or unsendable-endpoint
  configs (which `http_chat` now refuses pre-send)
  could still claim the effort was sent. The guard
  logic is extracted into a shared
  `endpoint_sendable` predicate used by both seams
  (ordered messages in `http_chat` unchanged), and
  doctor additionally requires a non-blank model.
  Test `endpoint_sendable_matches_chat_guards` pins
  the predicate against every guarded shape plus
  valid forms; doctor test extended. Suites 219
  default / 244 http green; release http build ok;
  mock bench 0/2 documented. Dogfood cycle 276
  recorded: Mastermind scorer from scratch (tools 5,
  tok 20393+5647, cached 16056), external checker
  passed. Scorecard: 273/277 projects.
- Doctor effort claim requires a sendable key:
  cycle 276 mirrored model/endpoint guards, but a
  whitespace/control-containing key passes
  `clean_api_key` (doctor: has_key=true) while
  `http_chat` refuses it pre-send (cycles 258/269),
  so doctor could still claim effort sent. A shared
  `api_key_sendable` predicate (trimmed non-empty,
  no whitespace/control) now gates the claim beside
  the model/endpoint checks. Test
  `api_key_sendable_matches_chat_guards` pins the
  predicate against every guarded shape. Suites 220
  default / 245 http green; release http build ok;
  mock bench 0/2 documented. Dogfood cycle 277
  recorded: periodic-table element lookup from
  scratch (tools 5, tok 23123+6695, cached 18232),
  external checker passed. Scorecard: 274/278
  projects.
- Doctor effort claim requires a sendable model:
  spaced/control-containing model ids are refused
  by `http_chat` pre-send (cycles 257/269), but
  doctor's effort check only required non-blank, so
  such configs claimed effort sent. A shared
  `model_sendable` predicate now gates the claim
  beside the endpoint/key checks (cycles 276–277
  pattern). Test `model_sendable_matches_chat_guards`
  pins the predicate against every guarded shape.
  Suites 221 default / 246 http green; release http
  build ok; mock bench 0/2 documented. Dogfood cycle
  278 recorded: countdown timer from scratch (tools
  5, tok 24756+7888, cached 19000), external checker
  passed. Scorecard: 275/279 projects.
- Doctor key line marks malformed keys: a key with
  interior whitespace/control characters is refused
  by `http_chat` pre-send (cycles 258/269), but
  doctor presented it as an active credential
  ("present (env, never stored)"). `doctor_key_line`
  now takes the sendable predicate and reports
  `malformed: whitespace or control characters` for
  http configurations (unused marking unchanged for
  non-http). Test extended in
  `doctor_key_line_marks_unused_key`. Suites 221
  default / 246 http green; release http build ok;
  mock bench 0/2 documented. Dogfood cycle 279
  recorded: Hangman engine from scratch (tools 5,
  tok 22796+8319, cached 18104), external checker
  passed. Scorecard: 276/280 projects.
- Official runner refuses spaced models at startup:
  cycle 265 refused blank `AUTOBUILD_MODEL`, but a
  whitespace/control-containing value passed and
  failed deep in instance 1's agent run (the binary
  refuses it pre-send since cycle 257; stub-
  reproduced). Startup now mirrors the binary's
  model guard (`malformed model: ... without
  whitespace or control characters`) beside the
  blank check; unset (default) and padded-but-valid
  values proceed. Suites 221 default / 246 http
  green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 280 recorded: run-length
  codec from scratch (tools 8, tok 39368+5789,
  cached 33940), external checker passed. Scorecard:
  277/281 projects.
- Bench refuses spaced `--model` for http at
  startup: cycle 264 refused blank endpoint/model,
  but a whitespace/control-containing model passed
  startup and failed inside task 1's agent run,
  where the binary refuses it pre-send (cycle 257;
  run_official got the mirror in cycle 280).
  Startup now mirrors the binary model guard for
  http (and empty-as-http) providers; mock runs
  unaffected (model ignored). Evidence: spaced
  model refuses instantly post-fix; mock with spaced
  model still runs. Suites 221 default / 246 http
  green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 281 recorded: sensitive-
  data redactor from scratch (tools 5, tok
  29174+11555, cached 21304), external checker passed
  (CLI trailing-newline via print normalized in
  checker). Scorecard: 278/282 projects.
- Bench mirrors endpoint guards at startup: cycles
  252–261 put scheme/host/port/whitespace/control
  endpoint validation in the binary, but `run_bench`
  only checked blankness — a schemeless endpoint
  launched the cohort and failed inside task 1
  (measured). Startup now mirrors `endpoint_sendable`
  for http (and empty-as-http) providers, refusing
  malformed endpoints by name; mock unaffected;
  valid numeric-port endpoints still reach real
  connection attempts. Suites 221 default / 246 http
  green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 282 recorded: text
  statistics analyzer from scratch (tools 6, tok
  28246+9143, cached 22828), external checker passed.
  Scorecard: 279/283 projects.
- Doctor surfaces silently-ignored config files:
  `merge_file` returns quietly for missing,
  non-regular, unreadable, invalid-UTF-8, and
  oversized configs alike, so a corrupt home config
  read as healthy defaults in doctor (measured:
  invalid-UTF-8 home config showed default model/
  endpoint with no hint). Doctor now appends a
  `config_files:` segment classifying each present
  but ignored file (`not a regular file` /
  `unreadable` / `invalid UTF-8 (ignored)` /
  `truncated at 256KiB`) for home and workspace
  configs; absent/healthy files add nothing.
  Loading behavior itself is unchanged. Test
  `config_file_note_classifies_probems` pins the
  classifier. Suites 222 default / 247 http green;
  release http build ok; mock bench 0/2 documented.
  Dogfood cycle 283 recorded: Zeckendorf codec from
  scratch (tools 8, tok 39802+6205, cached 28180),
  external checker passed. Scorecard: 280/284
  projects.
- Bench prompts tolerate BOM: task `prompt.txt`
  decoding used strict utf-8, so a BOM'd prompt
  handed the agent a leading U+FEFF verbatim
  (measured with a recording stub binary). Decoding
  now uses utf-8-sig, completing BOM tolerance
  across ingest paths (config/JSON/provider/lessons
  in cycles 180–183). Suites 222 default / 247 http
  green (scripts-only change); mock bench 0/2
  documented. Dogfood cycle 284 recorded: dice
  probability distribution tool from scratch (tools
  7, tok 40160+8487, cached 33312), external checker
  passed. Scorecard: 281/285 projects.
- TUI status bar marks empty models: the bar
  interpolated the raw model string, so a blank
  model left an empty segment between separators
  (doctor//model parity, cycles 270–271). It now
  renders `(empty)` for trimmed-empty models.
  Test `status_bar_marks_empty_model` pins blank,
  whitespace, and normal shapes. Suites 223
  default / 248 http green; release http build ok;
  mock bench 0/2 documented. Dogfood cycle 285
  recorded: anagram finder from scratch (tools 5,
  tok 23095+7653, cached 11832), external checker
  passed. Scorecard: 282/286 projects.
- Research/dogfood cycle (no product change):
  audited the remaining offset/slicing and display
  surfaces for the cycle-262 defect class and the
  blank-render class (270–275) — `to_lowercase`
  offset reuse in tools.rs matching and agent
  dispatch (word extraction only, no original-string
  slicing), ASCII-delimiter `split_at` in config and
  CLI equals-forms, ASCII searches in
  `redact_url_credentials`, char-based
  `edit_distance`, TUI `frame()` internal width
  clamp [20, 1000], and `max_turns`/`shell_timeout`
  clamps on every load path — all verified safe, so
  no speculative change was made. Suites 223
  default / 248 http green (unchanged); mock bench
  0/2 documented. Dogfood cycle 286 recorded:
  Markdown heading extractor from scratch (tools 8,
  tok 46433+13295, cached 26132), external checker
  passed. Scorecard: 283/287 projects.
- Tool descriptions state their boundaries
  (Anthropic "Building effective agents" Appendix 2
  ACI guidance): `grep` now documents case-sensitive
  literal (not regex) semantics and `[skipped ...]`
  result markers, `write_file` parameters carry
  descriptions, `run_shell` documents bounded
  head+tail output and timeout kills, and
  `list_files` documents workspace-relative paths
  with directory slashes. Test
  `tool_definitions_document_boundaries` pins each
  statement. Suites 224 default / 249 http green;
  release http build ok; mock bench 0/2 documented.
  Dogfood cycle 287 recorded: word-ladder solver
  from scratch (tools 6, tok 29511+13527, cached
  23340), external checker passed (first checker
  draft missed one neighbor; corrected). Scorecard:
  284/288 projects.
- System prompt invites brief reasoning traces:
  mapped from ReAct (arXiv:2210.03629, fetched this
  cycle) — interleaving short reasoning with actions
  improves plan tracking and exception recovery,
  while Autobuild's prompt prescribed tool use
  without ever inviting the model to state its
  hypothesis. The prompt now asks for a one-sentence
  hypothesis/plan before each tool batch, updated
  when results differ. Test
  `system_prompt_invites_brief_reasoning_with_tools`
  pins the guidance. Suites 225 default / 250 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 288 recorded: phone
  multi-tap codec from scratch (tools 10, tok
  51149+12804, cached 42132), external checker
  passed (the task prompt's HI THERE example was
  itself wrong against its own key layout; agent
  correctly followed the layout). Scorecard: 285/289
  projects.
- Direct-grammar failures join episodic memory:
  mapped from Reflexion (Shinn et al.,
  arXiv:2303.11366, fetched this cycle) — verbal
  reflections on *every* trial outcome, failures
  included, maintained in an episodic buffer.
  Autobuild already appended lessons for model-loop
  outcomes (completed/provider_error/empty-abort/
  max_turns) but direct one-shot commands
  (edit/read/write/grep/run) recorded nothing, so
  their failures (pattern absent, file missing,
  shell blocked) left no trace for the next model
  run. Failed direct outcomes now append a
  `direct_failed` lesson in the common run() tail;
  successes deliberately stay unrecorded (signal
  over noise, buffer stays bounded by excerpt caps).
  Test `direct_grammar_failures_append_lessons`
  pins failure-recorded/success-not. Suites 226
  default / 251 http green; release http build ok;
  mock bench 0/2 documented. Dogfood cycle 289
  recorded: Sudoku validator from scratch (tools 7,
  tok 47811+16275, cached 29472), external checker
  passed (first checker draft missed a box conflict
  in its own fixture; corrected). Scorecard: 286/290
  projects.
- Failure lessons carry the reason: cycle-289
  `direct_failed` entries recorded only counts
  (tools/mutations), so the next run learned *that*
  a direct command failed but not *why* (pattern
  absent vs approval missing vs file missing) —
  Reflexion reflections are verbal precisely so the
  buffer carries the cause. The detail now prefixes
  the failure summary's first line (truncated to
  160 chars, key-scrubbed by the existing append
  path) before the counts. Test extended in
  `direct_grammar_failures_append_lessons`. Suites
  226 default / 251 http green; release http build
  ok; mock bench 0/2 documented. Dogfood cycle 290
  recorded: Wordle scorer from scratch (tools 5,
  tok 26467+6329, cached 19128), external checker
  passed. Scorecard: 287/291 projects.
- Completed/error lessons carry reflection text:
  cycle 290 enriched `direct_failed` details with
  the failure summary; the model-loop `completed`
  and `provider_error` lessons still carried only
  counts, so the episodic buffer could not say what
  the run concluded or why it failed. Both details
  now prefix the summary/error first line
  (truncated to 160 chars, key-scrubbed by the
  append path) before the counts, matching
  `direct_failed`. Test
  `completed_and_error_lessons_carry_reflection_text`
  pins both paths. Suites 227 default / 252 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 291 recorded: password
  strength scorer from scratch (tools 5, tok
  24865+6626, cached 7480), external checker passed
  (first checker draft mislabeled a 104.9-bit
  password; corrected). Scorecard: 288/292 projects.
- Abort lessons carry reflection text: cycles
  289-291 enriched `direct_failed`, `completed`, and
  `provider_error` details with the run's summary or
  error first line; the two remaining kinds —
  `incomplete(max_turns)` and
  `incomplete(empty_replies)` — still carried only
  counts. Both abort tails now build their summary
  first and prefix the lesson detail with its first
  line (truncated to 160 chars, key-scrubbed by the
  append path), so all five lesson kinds carry the
  verbal reflection beside the counts. Existing
  tests extended
  (`lessons_injected_bounded_and_incomplete_run_recorded`,
  `empty_reply_storm_aborts_early`). Suites 227
  default / 252 http green; release http build ok;
  mock bench 0/2 documented. Dogfood cycle 292
  recorded: test card-number generator from scratch
  (tools 8, tok 40473+16617, cached 29204), external
  checker passed (one checker fixture was Luhn-valid
  by accident; corrected). Scorecard: 289/293
  projects.
- Compaction marker quantifies elision: mapped
  from Anthropic's context-engineering guidance
  (https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents,
  fetched this cycle) — compaction is the first
  long-horizon lever and must distill faithfully.
  `compact_head_tail` marked elision with a bare
  `…[compacted]…`, which cannot distinguish 10
  elided chars from 100k — the info the model needs
  to decide re-read vs move on, and against this
  codebase's exact cap-marker policy. The marker is
  now `…[compacted: N chars elided]…` with N exact
  (head+tail = budget kept). Test
  `compaction_bounds_old_tool_outputs` extended;
  `compaction_preserves_tail_of_tool_outputs` bound
  raised 270→290 for the longer marker (marker sits
  outside the char budget). Suites 227 default /
  252 http green; release http build ok; mock bench
  0/2 documented. Dogfood cycle 293 recorded:
  synthetic-repo bugfix (tools 4, tok 9782+690,
  cached 7760), external checker passed (visible
  suite green with test file verified untouched,
  plus hidden pricing cases). Scorecard: 290/294
  projects.
- Lessons-excerpt marker quantifies elision:
  mapped from "Lost in the Middle" (Liu et al.,
  arXiv:2307.03172, fetched this cycle) — models
  use beginning/end context best and degrade on
  middle content, so a dropped middle should say
  how much was dropped. Cycle 293 quantified
  `compact_head_tail`; the sibling
  `…[middle truncated]…` marker in
  `lessons_excerpt_from_trimmed` now reads
  `…[middle truncated: N chars elided]…` with N
  exact (2000 head + 4000 tail kept). The windowed
  loader path keeps its bare marker deliberately:
  a windowed read cannot know its exact elision,
  and a guessed number would violate the
  exactness policy. Test
  `lessons_excerpt_marker_quantifies_elision`
  pins exact count + no-marker-at-cap. Suites 228
  default / 253 http green; release http build ok;
  mock bench 0/2 documented. Dogfood cycle 294
  recorded: CSV column-stats CLI from scratch
  (tools 7, tok 29336+9751, cached 24992),
  external checker passed. Scorecard: 291/295
  projects.
- System prompt invites structured note-taking:
  mapped from MemGPT (Packer et al.,
  arXiv:2310.08560, fetched this cycle) — virtual
  context management moves data between the fast
  context window and slow external storage the
  agent itself edits — and Anthropic's
  context-engineering guidance (cycle 293) on
  structured note-taking for long-horizon tasks.
  Autobuild's only persistent memory was
  harness-written lessons; in-context plan text
  (cycle 288) is compacted away on long tasks.
  The prompt now asks the model, for long
  multi-step tasks, to keep brief progress notes
  in a workspace file (e.g. NOTES.md: done /
  remaining / key decisions) and re-read them
  after compaction or resume. Test
  `system_prompt_invites_structured_note_taking`
  pins the guidance. Suites 229 default / 254 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 295 recorded:
  markdown static-site generator from scratch
  (tools 5, tok 23508+14792, cached 13752),
  external checker passed byte-exact. Scorecard:
  292/296 projects.
- Verify gate arms on shell mutations: mapped
  from SWE-bench (Jimenez et al.,
  arXiv:2310.06770, fetched this cycle) — executed
  tests, not model claims, decide resolution.
  Autobuild's gate required `mutations > 0`, but
  that counter only incremented on successful
  write/edit tool calls: a fix applied via
  run_shell (printf >, a python fix script,
  codegen) left the gate unarmed and an
  unverified finish was accepted despite an
  operator-configured --verify. A separate
  counter now arms the gate on successful
  non-exploratory shell runs; exploratory shell
  (cat/ls via `is_exploratory_shell`) deliberately
  does not arm it, or read-only tasks could never
  finish under a failing verify command. Nudges
  and the exploration budget stay edit-based.
  Test `verify_gate_arms_on_shell_mutation_not_exploration`
  pins both sides. Suites 230 default / 255 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 296 recorded: HTTP
  JSON API server from scratch under --verify
  (gate passed live; tools 7, tok 28428+15457,
  cached 22956), external checker passed against
  the live server. Scorecard: 293/297 projects.
- Verify gate caches unchanged failures: mapped
  from SWE-agent (Yang et al., arXiv:2405.15793,
  fetched this cycle) — ACI feedback must carry
  new information each iteration. Autobuild's
  gate re-executed the identical verify command
  on every finish attempt, so a model that
  re-finished without editing burned a full
  verification run (minutes for a test suite)
  per turn for a bitwise-identical result. The
  gate now records a failure signature
  (mutations, shell_mutations, exit code, output
  first line); a finish attempt with an unchanged
  signature feeds the cached failure back
  ("not re-executed") and blocks the finish
  without executing shell. Any edit or substantive
  shell run changes the signature and re-runs.
  Test `verify_gate_skips_rerun_without_changes`
  counts executions via a side-effect file.
  Suites 231 default / 256 http green; release
  http build ok; mock bench 0/2 documented.
  Dogfood cycle 297 recorded: terminal diagnosis
  (broken run.sh + buggy helpers, 3-layer failure;
  tools 6, tok 13977+1460, cached 11960), external
  checker passed. Scorecard: 294/298 projects.
- Consent-denied verify labelled NOT RUN: mapped
  from Self-Refine (Madaan et al.,
  arXiv:2303.17651, fetched this cycle) — refinement
  gains depend on feedback quality. When the gate
  lacked shell consent (untrusted verify command,
  shell off), it fed back "VERIFICATION FAILED"
  with "fix the cause with edit_file/write_file"
  guidance — unactionable for a permissions
  problem no edit can fix, burning turns until
  max_turns. The gate now pre-checks consent and
  labels the outcome "VERIFICATION NOT RUN" with
  the operator remedy (enable shell or supply
  --verify via CLI/env), a distinct transcript
  entry ("verify -> NOT RUN (no shell consent)"),
  plan entry, and nudge that tells the model to
  stop editing and name the blocker. Blocking
  semantics and trust provenance unchanged. Test
  `verify_gate_requires_shell_consent_or_trusted_source`
  extended to pin the label and forbid the FAILED
  mislabel. Suites 231 default / 256 http green;
  release http build ok; mock bench 0/2
  documented. Dogfood cycle 298 recorded: README
  generated from existing source (tools 6, tok
  22809+5561, cached 17720), external checker
  passed (source md5 unchanged, exact signatures,
  no invented functions). Scorecard: 295/299
  projects.
- Direct grammar ignores sentence articles:
  mapped from Anthropic's routing workflow
  (https://www.anthropic.com/engineering/building-effective-agents,
  fetched this cycle) — classification must be
  accurate or downstream handling suffers.
  Sentence-initial articles captured direct
  grammar: "grep the logs for errors" direct-
  grepped the literal phrase (near-guaranteed zero
  hits, no model loop), and "read the
  config.yaml" direct-read a file literally
  named "the config.yaml". `sentence_article`
  now excludes article-led multi-word rests from
  the grep/search and read direct paths, falling
  through to the model loop; single-token forms
  ("grep the") stay direct. Test
  `direct_grammar_ignores_sentence_articles`
  pins both sides. Suites 232 default / 257 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 299 recorded: Rust
  word-frequency CLI from scratch (tools 15, tok
  89087+17602, cached 38476), external checker
  passed vs an independent Python reference.
  Scorecard: 296/300 projects.
- Article guard covers edit/write branches:
  cycle 299 fixed grep/search/read capture;
  the mutating branches had the same hole, worse:
  "edit the config.yaml: a => b" parsed path
  "the config.yaml" (the dot made it path-like)
  and direct-edited a nonexistent spaced file,
  while "write the output.txt: hi" created a
  junk file with that literal name instead of
  reaching the model loop. `sentence_article`
  now also guards `edit_rest` and `write_rest`;
  possessive spaced paths ("write my notes.txt",
  pinned by existing tests) stay direct. Test
  `direct_grammar_ignores_articles_in_edit_and_write`
  pins fall-through + no junk files created.
  Suites 233 default / 258 http green; release
  http build ok; mock bench 0/2 documented.
  Dogfood cycle 300 recorded: JSON CLI tool from
  scratch (tools 5, tok 26535+14328, cached
  19512), external checker passed. Scorecard:
  297/301 projects.
- NOTES.md resumed into context: mapped from
  Anthropic's multi-agent research post
  (https://www.anthropic.com/engineering/built-multi-agent-research-system,
  fetched this cycle) — long-horizon agents
  retrieve their stored plan from memory on
  resume rather than losing prior work when
  context truncates. Cycle 295 invited NOTES.md
  progress notes but nothing surfaced them back:
  a fresh invocation had to remember to re-read.
  The loop now pages a bounded NOTES.md excerpt
  (256KiB read, lessons-style head+tail excerpt
  with quantified elision) into the initial
  context when present, labelled untrusted data
  (workspace-file provenance, plantable in
  clones) with a plan entry. Absent/empty notes
  inject nothing. Test
  `notes_file_resumed_into_context` pins present
  / absent / oversized. Suites 234 default /
  259 http green; release http build ok; mock
  bench 0/2 documented. Dogfood cycle 301
  recorded: two-phase resumed build (phase 1
  add/list + NOTES.md; phase 2 implemented done
  from surfaced notes; tools 13 summed, tok
  53066+8102), external checker passed.
  Scorecard: 298/302 projects.
- Doctor shows NOTES.md resume state: mapped
  from Anthropic's long-running harness guidance
  (https://www.anthropic.com/engineering/effective-harnesses-for-long-running-agents,
  fetched this cycle) — progress files are the
  cross-session memory every later session reads
  first, so their state must be visible, not
  implicit. Cycle 301 made NOTES.md load into
  every run's context, but doctor said nothing:
  an operator could not see ~6k chars of hidden
  context. A presence-only `notes:` segment now
  mirrors `config_files:`: "NOTES.md (N chars
  loaded)" via the same shared
  `load_notes_excerpt` the loop uses (so the
  number is exactly what will be injected),
  "(present, nothing loaded)" for empty/unreadable,
  "(not a regular file)" for non-regular entries;
  absent stays unmentioned. Test
  `doctor_shows_notes_state` pins all four
  states. Suites 235 default / 260 http green;
  release http build ok; mock bench 0/2
  documented. Dogfood cycle 302 recorded:
  unified-diff CLI from scratch (tools 5, tok
  20100+9628, cached 7608), external checker
  passed vs independent difflib expectations.
  Scorecard: 299/303 projects.
- Init seeds the NOTES.md scaffold: mapped from
  MemGPT (Packer et al., arXiv:2310.08560,
  fetched this cycle) — memory tiers are
  structured up front — and Anthropic's harness
  guidance (cycle 302) on an initializer laying
  down the progress file before later sessions
  start. Cycles 295/301/302 invited, resumed,
  and displayed NOTES.md, but a fresh workspace
  had none until an agent remembered to create
  it mid-task. `init` now seeds a NOTES.md
  skeleton (Status / Remaining / Decisions)
  beside the config template: presence-based,
  create_new (never overwrites user or agent
  content; a symlink fails closed), best-effort
  so init's config contract and Created/
  AlreadyExists outcome semantics are unchanged
  (doctor honestly reports resulting state).
  Test `init_seeds_notes_scaffold` pins
  seed/no-overwrite/re-seed. Suites 236 default
  / 261 http green; release http build ok; mock
  bench 0/2 documented. Dogfood cycle 303
  recorded: unit converter in an init-scaffolded
  workspace (tools 9, tok 58256+5021, cached
  33800), external checker passed; init+doctor
  notes thread verified live before the build.
  Scorecard: 300/304 projects.
- Finish deferred for stale progress notes:
  mapped from Anthropic's MCP code-execution
  post (https://www.anthropic.com/engineering/code-execution-with-mcp,
  fetched this cycle) — agents persist state to
  files so later executions resume accurately —
  and the harness guidance (cycle 302) to end
  sessions in a clean state. Cycles 295/301/
  303 invite, resume, and scaffold NOTES.md,
  but a run could mutate files all session and
  finish without ever updating it, leaving the
  next session reading stale state. When
  NOTES.md was resumed into context and the run
  mutated files without a successful NOTES.md
  write/edit, the first finish is now deferred
  once with an update reminder (plan entry
  "Progress notes stale: finish deferred");
  never re-nudged, never triggered in
  notes-free workspaces. Test
  `finish_nudges_notes_update_when_stale` pins
  exactly-once + absent-silent. Suites 237
  default / 262 http green; release http build
  ok; mock bench 0/2 documented. Dogfood cycle
  304 recorded: pomodoro CLI in an
  init-scaffolded workspace (tools 7, tok
  38336+12494, cached 32288) — the deferral
  fired live in the transcript and the agent
  updated NOTES.md before finishing; external
  checker passed. Scorecard: 301/305 projects.
- MCP descriptions disclose gating: mapped
  from Anthropic's tool-use documentation
  (https://docs.anthropic.com/en/docs/build-with-claude/tool-use,
  fetched this cycle) — the model determines
  tool calls from the request and the tool's
  description, so descriptions steer selection.
  tools/list was generated from the canonical
  definitions (cycle ~287 parity), but said
  nothing about this server's consent gates: an
  MCP client model learned write/edit need
  auto_approve and shell needs allow_shell only
  by failing a call. `tools_list_json` now
  appends the gating requirement to the
  autobuild_write/edit/run descriptions (model-
  loop definitions stay neutral — approval there
  is a per-run flag, not server config). Test
  `tools_list_discloses_mcp_gating` pins it.
  Suites 238 default / 263 http green; release
  http build ok; mock bench 0/2 documented.
  Dogfood cycle 305 recorded: live MCP protocol
  smoke-checker built and driven against
  mcp-serve (tools 6, tok 35005+11622, cached
  25388); agent script rerun green plus an
  independent probe (gating text, denied-by-
  default, allowed under env consent,
  notification silence) passed. Scorecard:
  302/306 projects.
- MCP tools carry human-readable titles:
  mapped from the MCP specification
  (https://modelcontextprotocol.io/specification/2025-06-18/server/tools,
  fetched this cycle) — a Tool definition
  includes `title`, the human-readable name for
  display purposes, which clients render in tool
  pickers. Autobuild's tools/list emitted only
  machine names (autobuild_read etc.); without
  titles, clients fall back to raw identifiers.
  Every generated entry now carries a title
  (List Files, Read File, Write File, Edit File,
  Search Workspace, Run Shell Command) mapped
  alongside the canonical name in
  `tools_list_json`. Test
  `tools_list_includes_human_readable_titles`
  pins count + spot values. Suites 239 default
  / 264 http green; release http build ok; mock
  bench 0/2 documented. Dogfood cycle 306
  recorded: MCP tool-browser client built and
  driven against mcp-serve (tools 9, tok
  63796+9473, cached 42632); agent script rerun
  green plus an independent probe (exact titles
  for all 6 tools, read/grep content) passed.
  Scorecard: 303/307 projects.
- MCP initialize negotiates protocol version:
  mapped from the MCP lifecycle specification
  (https://modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle,
  fetched this cycle) — if the server supports
  the requested version it MUST respond with the
  same version, otherwise another supported one
  (latest preferred). Autobuild hardcoded
  "2024-11-05", so a 2025-06-18 client got a
  version it may not support. Initialize now
  reads params.protocolVersion (scoped, bounded
  64 chars): echoes 2025-06-18 or 2024-11-05
  when supported, substitutes latest supported
  (2025-06-18) for present-but-unknown values,
  and keeps the legacy 2024-11-05 default when
  absent. Test
  `initialize_negotiates_protocol_version`
  pins all four cases. Suites 240 default /
  265 http green; release http build ok; mock
  bench 0/2 documented. Dogfood cycle 307
  recorded: MCP negotiation checker built and
  driven live (tools 4, tok 20450+6693, cached
  13636); agent script rerun green (8 PASS) plus
  an independent probe passed. Scorecard:
  304/308 projects.
- Help text matches current behavior: mapped
  from SWE-agent (Yang et al., arXiv:2405.15793,
  fetched this cycle) — interface descriptions
  must accurately describe behavior or users
  (human and model) are misled. Auditing
  --help against live behavior found three
  stale lines: init claimed only
  .autobuild/config (it also seeds NOTES.md,
  cycle 303); --lessons claimed "failed runs
  appended" (every run outcome appends since
  cycles 289-292); --verify said "after edits"
  (the gate also arms on shell changes, cycle
  296). All three corrected; test
  `help_text_matches_current_behavior` pins the
  fresh claims and forbids the stale ones.
  Suites 241 default / 266 http green; release
  http build ok; live --help verified; mock
  bench 0/2 documented. Dogfood cycle 308
  recorded: INI config CLI from scratch (tools
  6, tok 35579+11623, cached 19372), external
  checker passed vs an independent reference
  parser. Scorecard: 305/309 projects.
- README corrected to current behavior: mapped
  from AgentBench (Liu et al., arXiv:2308.03688,
  fetched this cycle) — instruction following
  depends on consistent interfaces across
  surfaces. Auditing README.md against the
  shipped product found v0.2-era staleness:
  "24 unit + 8 integration tests" (actual suites
  are 240+), MCP row omitting tools/call, no
  verify-gate/lessons/NOTES rows, init described
  as config-only, roadmap claiming MCP execution
  as future work. Updated: v0.3 heading, volatile
  test counts replaced with a durable pointer,
  MCP row gains gated tools/call, doctor/init
  row gains NOTES.md state/scaffold, new
  Verification gate + Episodic memory rows,
  roadmap corrected (v0.3 shipped, MCP execution
  shipped). Docs-only change: verified by grep
  assertions (fresh strings present, stale
  strings absent) plus full suites green — no
  new unit test, deliberately, since doc wording
  churn should not break the test suite. Dogfood
  cycle 309 recorded: markdown link checker from
  scratch (tools 5, tok 23517+12584, cached
  18360), external checker passed vs an
  independent reference extractor. Scorecard:
  306/310 projects.
- Invalid UTF-8 MCP lines rejected, not mangled:
  mapped from the MCP transports specification
  (https://modelcontextprotocol.io/specification/2025-06-18/basic/transports,
  fetched this cycle) — JSON-RPC messages MUST
  be UTF-8 encoded. `read_bounded_line` used
  `String::from_utf8_lossy` on both return paths,
  so invalid bytes became U+FFFD and the mangled
  line was processed as valid — a write payload
  with invalid UTF-8 would silently land
  corrupted on disk. Strict `String::from_utf8`
  now yields a new `LineRead::InvalidUtf8`
  variant; `serve_io` answers -32700 "parse
  error: invalid UTF-8 in request line" and
  resyncs at the next line (newline already
  consumed, oversized-line resync untouched).
  Test `serve_io_rejects_invalid_utf8_and_resyncs`
  pins reject + resync-to-ping. Suites 242
  default / 267 http green; release http build
  ok; mock bench 0/2 documented. Dogfood cycle
  310 recorded: raw-bytes MCP transport probe
  built and driven live (tools 6, tok
  28598+7290, cached 24108); agent script rerun
  green plus an independent byte-level probe
  passed. Scorecard: 307/311 projects.
- Complete the MCP initialize result: mapped
  from the MCP lifecycle spec example
  (https://modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle,
  fetched cycle 307) — serverInfo carries a
  display title, and the result may carry
  instructions for the client. Autobuild
  emitted neither. serverInfo now includes
  title "Autobuild", and the result includes a
  short instructions string (workspace-relative
  paths; write/edit need auto_approve, shell
  needs allow_shell) so clients/models get
  server-level guidance at negotiation time.
  Also audited this cycle: SEP-1303 (Final,
  fetched) moves input-validation failures to
  tool execution errors so models can self-
  correct — Autobuild's missing-arg isError
  shape already complies, so no change there
  (pinned live by the dogfood checker). Test
  `initialize_includes_server_title_and_instructions`.
  Suites 243 default / 268 http green; release
  http build ok; mock bench 0/2 documented.
  Dogfood cycle 311 recorded: initialize-result
  checker built and driven live (tools 4, tok
  19558+6402, cached 15044); agent script rerun
  green plus an independent probe passed.
  Scorecard: 308/312 projects.
- MCP tools carry behavior annotations: mapped
  from the MCP schema reference
  (https://modelcontextprotocol.io/specification/2025-06-18/schema,
  fetched this cycle) — ToolAnnotations hints
  (readOnlyHint, destructiveHint, idempotentHint,
  openWorldHint) describe tool behavior to
  clients for confirmation UX. Autobuild's
  tools/list emitted none, so clients could not
  distinguish read-only from destructive or
  open-world tools without descriptions alone.
  Each entry now carries faithful hints:
  list/read/grep read-only + closed-world;
  write destructive + idempotent + closed-world;
  edit destructive + closed-world; run
  destructive + open-world. Test
  `tools_list_carries_behavior_annotations`
  pins exact hint counts per category. Suites
  244 default / 269 http green; release http
  build ok; mock bench 0/2 documented. Dogfood
  cycle 312 recorded: live MCP reference-doc
  generator built and driven against mcp-serve
  (tools 4, tok 20988+8641, cached 15556);
  agent script rerun green plus byte-compare of
  TOOLS.md against an independent rendering
  passed. Scorecard: 309/313 projects.
- Retrieval definition bonus respects token
  boundaries: mapped from "Lost in the Middle"
  (Liu et al., arXiv:2307.03172, fetched this
  cycle) — retrieved lines compete for the
  best-attended head-of-context slots, so
  ranking precision matters. `definition_bonus`
  matched bare substrings: "def tokenizer"
  earned the +20 definition bonus for token
  `token`, and "thread:" for `read`, promoting
  decoy lines above true definitions. Keyword
  patterns (def/class/fn) now require a
  non-identifier char after the token;
  assignment patterns (tok =, tok:) require one
  before it. Test
  `definition_bonus_respects_token_boundaries`
  pins true-definition-outranks-decoy for both
  shapes; all prior relevant_context tests
  stay green. Suites 245 default / 270 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 313 recorded:
  decoy-rich synthetic bugfix (tools 5, tok
  10296+625, cached 8144), external checker
  passed (hidden quote-semantics cases, decoy
  file md5 unchanged). Scorecard: 310/314
  projects.
- Mention floods cannot evict definitions:
  mapped from ColBERT (Khattab & Zaharia,
  arXiv:2004.12832, fetched this cycle) —
  ranking quality is bounded by candidate
  generation; a definition outside the pool
  cannot be ranked at all. Pre-retrieval's flat
  40-per-token cap had that eviction flaw: 40
  filler mentions in walk-first files filled
  the pool and the saturation break fired
  before later files were scanned, so the true
  definition never became a candidate. Plain
  mentions now reserve out at 32/token;
  definition-shaped lines may use the remaining
  budget to 40; past mention-saturation the
  scan continues for a bounded grace window of
  32 further files (definitions only still
  admitted), then stops with the existing
  saturation disclosure. Tests:
  `relevant_context_definition_survives_mention_flood`
  (100 fillers, def in last file) plus the
  existing saturation perf test still green.
  Suites 246 default / 271 http green; release
  http build ok; mock bench 0/2 documented.
  Dogfood cycle 314 recorded: mention-flood
  bugfix (60 filler mentions walk-first; tools
  5, tok 10009+771, cached 5712), external
  checker passed. Scorecard: 311/315 projects.
- Saturation marker quantifies the unscanned
  remainder: mapped from the MCP pagination
  specification (https://modelcontextprotocol.io/specification/2025-06-18/server/utilities/pagination,
  fetched this cycle) — list operations must
  disclose continuation rather than silently
  truncating. When pre-retrieval's grace window
  expires, the marker said only "search stopped
  once token candidate caps saturated" — hiding
  whether 1 or 1000 entries were never scanned
  for definitions (the exact-cap-marker policy).
  It now states the exact count: "search stopped
  at token candidate caps; N entr(ies) unscanned
  for definitions", computed from the break
  index against the capped walk. Test
  `saturation_marker_quantifies_unscanned_entries`
  pins 18 unscanned in its fixture. Suites 247
  default / 272 http green; release http build
  ok; mock bench 0/2 documented. Dogfood cycle
  315 recorded: beyond-grace-window bugfix (real
  definition past the grace window by
  construction; tools 5, tok 11332+858, cached
  6224), external checker passed. Scorecard:
  312/316 projects.
- Plain identifiers become retrieval tokens:
  mapped from ColBERT (Khattab & Zaharia,
  arXiv:2004.12832, fetched cycle 314) —
  candidate generation bounds ranking quality:
  a token never extracted cannot retrieve its
  definition. `salient_tokens` only extracted
  backticked, snake_case, dotted, or CamelCase
  words, so natural prompts naming plain
  lowercase/Capitalized identifiers ("fix the
  parser bug", "the Parser is broken") retrieved
  nothing and the model started blind. Plain
  alphabetic tokens of length >= 5 are now
  accepted (lowercase or Capitalized), guarded
  by a 24-word function-word stoplist (please,
  about, should, ...); precise snake/camel/
  dotted/backticked tokens still load first.
  Test `salient_tokens_include_plain_identifiers`
  pins extraction, stoplist exclusion, and
  end-to-end definition retrieval. Suites 248
  default / 273 http green; release http build
  ok; mock bench 0/2 documented. Dogfood cycle
  316 recorded: plain-identifier bugfix (natural
  prompt, no backticked/snake identifiers; tools
  5, tok 10269+888, cached 8016), external
  checker passed. Scorecard: 313/317 projects.
- Emergency compaction targets the task
  message: mapped from Anthropic's long-running
  harness guidance (fetched this cycle) —
  compaction must preserve the current task
  faithfully, not just shrink tokens.
  `aggressive_compact` found the FIRST user
  message and compacted it if >2000 chars;
  with seeded history that is an old seeded
  turn (<=2000 by construction), so the
  function no-oped and the actual task message
  (repo map + relevance + task - the big one)
  survived emergency compaction untouched
  precisely in resumed sessions. It now targets
  the LAST user message carrying "\n\nTask:",
  compacts its head to 500 chars, and quantifies
  elision precisely ("[context compacted: N
  chars elided]") instead of the previous
  double unquantified marker. Tests:
  `aggressive_compaction_targets_task_message_not_seeded_history`
  plus the existing shrink test updated for
  the quantified marker. Suites 249 default /
  274 http green; release http build ok; mock
  bench 0/2 documented. Dogfood cycle 317
  recorded: statistics CLI from scratch (tools
  5, tok 28721+6163, cached 21048), external
  checker passed. Scorecard: 314/318 projects.
- Deep compaction keeps the task message:
  mapped from Anthropic's context-engineering
  guidance on compaction (fetched this cycle) —
  maximal recall first; losing critical context
  is the failure to avoid. `deep_compact` kept
  a fixed [system, first] prefix plus the last
  6 messages. With seeded history and
  lessons/notes system messages now sitting
  between the system prompt and the task
  message, the task fell outside both keep-sets
  whenever the session exceeded 8 messages -
  empty-reply recovery then continued with no
  task in context at all. The prefix now runs
  through the task message (last user message
  carrying "\n\nTask:", falling back to the
  first user message), and when the prefix
  already covers the tail start nothing is
  dropped. Test
  `deep_compaction_keeps_task_message_after_seed_systems`
  pins task retention + pairing; the existing
  pairing test stays green. Suites 250 default
  / 275 http green; release http build ok; mock
  bench 0/2 documented. Dogfood cycle 318
  recorded: safe arithmetic evaluator from
  scratch (tools 5, tok 29035+15237, cached
  22200), external checker passed. Scorecard:
  315/319 projects.
- Splash tools line generated, turns honest:
  mapped from the MCP stdio specification
  (https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio,
  fetched this cycle) — interfaces should not
  hand-enumerate a surface that has a canonical
  source. The TUI splash hardcoded
  "tools: list · read · grep · edit · write ·
  run" as a literal (drift-prone vs
  tool_definitions) and passed turns=0 to the
  status bar even after seeding resumed
  history (contradicting the "resumed N turn(s)"
  line printed just above and the per-turn
  frames' history.len()). The tools line is now
  generated from provider::tool_definitions via
  a short-name map (definition order), and the
  splash status bar reports agent.history.len()
  like per-turn frames do. Test
  `splash_tools_line_covers_canonical_surface`
  pins coverage + separator count. Suites 251
  default / 276 http green; release http build
  ok; mock bench 0/2 documented. Dogfood cycle
  319 recorded: TUI splash probe built and
  driven live (tools 5, tok 18123+4725, cached
  14648); agent script rerun green (14 PASS)
  plus an independent probe passed. Scorecard:
  316/320 projects.
- Generate the /tools syntax line: mapped from
  Anthropic's define-tools documentation
  (https://platform.claude.com/docs/en/agents-and-tools/tool-use/define-tools,
  fetched this cycle) — descriptions/definitions
  must accurately state when and how tools are
  used across every surface. The REPL /tools
  output was a hand-enumerated literal (same
  drift class as the splash line fixed in cycle
  319) and had already diverged in ORDER from
  the generated splash surface
  (grep before write/edit there, canonical
  order here). It is now generated from
  provider::tool_definitions with per-tool
  syntax fragments in definition order, matching
  the splash. Test
  `tools_syntax_line_covers_canonical_surface`
  pins all six fragments + separator count.
  Suites 252 default / 277 http green; release
  http build ok; mock bench 0/2 documented.
  Dogfood cycle 320 recorded: live REPL surface
  probe built and driven (plain + framed; tools
  4, tok 15649+4285, cached 12356); agent script
  rerun green (13 PASS) plus an independent
  probe passed. Scorecard: 317/321 projects.
- Correct stale MCP "discovery" descriptions:
  mapped from the MCP intro (https://modelcontextprotocol.io/docs/2026-07-28/getting-started/intro,
  fetched this cycle) — servers expose callable
  tools, and docs should say so. The server
  executes gated tools/call (cycles 305-312),
  yet four surfaces still called it discovery-
  only: --help ("MCP-style discovery server"),
  lib.rs module doc, README architecture
  diagram, and docs/ARCHITECTURE.md (diagram +
  module row). All corrected to name gated
  tools/call; ARCHITECTURE also updated
  (v0.2->v0.3 heading, approval invariant now
  --yes/auto_approve, volatile test counts and
  binary sizes removed). help_text test
  extended to forbid "discovery server" and
  require "gated tools/call"; other surfaces
  verified by grep. Suites 252 default / 277 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 321 recorded:
  architecture-doc consistency checker built
  and driven live (tools 5, tok 25522+5732,
  cached 19512); agent script green on the real
  repo plus mutation checks passed. Scorecard:
  318/322 projects.
- Research-only docs audit (no product change):
  mapped from the MCP intro documentation
  (fetched this cycle) — docs should describe
  the real, current surface. Swept the remaining
  docs for the stale-claim classes fixed in
  cycles 308/309/321 (discovery-only MCP,
  volatile counts, v0.2 framing): DESIGN.md and
  RECON.md are honest historical records
  (v0.1-scoped decisions, attributed recon) with
  no incorrect current-state claims; OFFICIAL.md
  headline (58/176 vs 58/175 trial-1) matches
  the corrected record; benchmarks README clean.
  No evidenced gap found, so no product or doc
  edits this cycle (deliberately no empty
  churn commits). Suites unchanged 252 default
  (235 lib + 17 bin/other) green. Dogfood cycle
  322 recorded: CSV-to-JSON converter from
  scratch (tools 7, tok 36847+19750, cached
  30752), external checker passed vs an
  independent reference implementation.
  Scorecard: 319/323 projects.
- TUI status bar mirrors doctor provider
  display: mapped from Reflexion (Shinn et al.,
  arXiv:2303.11366, fetched this cycle) —
  feedback surfaces must stay consistent or the
  episodic record diverges. `status_bar`
  rendered a blank segment for blank providers
  and the factory's bare "error" for unknown
  configured names, while doctor marks
  "(default)"/"(unknown: expected http or mock)"
  (cycles 121/272). The bar now normalizes via
  normalize_provider_name: blank -> "(default)"
  (fn-level parity; Config::load defaults make
  it unreachable live), known names normalized,
  unknown shown as "<name> (unknown)"; both
  callers pass the configured provider instead
  of the effective provider_name(). Test
  `status_bar_marks_blank_and_unknown_providers`.
  Suites 253 default / 278 http green; release
  http build ok; mock bench 0/2 documented.
  Dogfood cycle 323 recorded as FAIL (honest):
  the agent probe's Run B expected "(default)"
  live, but init config sets provider=http so
  the bar correctly shows "http"; the agent
  burned max turns (51 tools, 374s) investigating
  instead of adapting. Product behavior
  verified independently (bogus marked, HTTP
  normalized). Scorecard: 319/324 projects.
- Research-only session-store audit (no product
  change): mapped from Reflexion (Shinn et al.,
  arXiv:2303.11366, fetched this cycle) —
  episodic memory must preserve coherent trial
  structure. Audited the resume path end to end
  and found it sound: seed_history pairing
  (orphan replies dropped via take-both flush,
  same-role accumulation bounded 4000, pairs
  compacted 2000, capped at 6 pairs),
  count_capped honesty (lower bound + truncated
  flag; final over-cap line counted), load_recent
  adaptive tail window (partial-first-line
  discard absorbed by growth, terminates at
  start==0), /model doctor parity, and
  render_turn_to caps (200-char metadata clips,
  40-line bounded previews with quantified
  elision). No evidenced gap, so no churn edits.
  Dogfood cycle 324 recorded: dotenv parser CLI
  from scratch (tools 7, tok 49260+12570, cached
  40480), external checker passed vs an
  independent reference parser. Scorecard:
  320/325 projects.
- Research-only provider-construction audit
  (no product change): mapped from Anthropic's
  tool-use overview (fetched this cycle) —
  tool_choice defaults to auto and governs
  whether calls happen at all. Audited
  http_chat body assembly end to end and found
  it sound: explicit tool_choice auto,
  temperature 0.2 pinned, max_tokens split
  deliberate (16384 reasoning-max with the
  cycle-238 length-exhaustion evidence, 4096
  otherwise for benchmark comparability),
  reasoning effort max only for muse-ember
  models, length-exhaustion retry drops the
  reasoning request once and sums usage across
  attempts saturatingly, transient retries
  bounded at 3 attempts with parsed Retry-After
  capped at 30s. Empty-tools payloads never
  occur live (loop always passes 6 definitions).
  No evidenced gap, so no churn edits. Dogfood
  cycle 325 recorded: HTTP health-check CLI from
  scratch (tools 6, tok 30151+10263, cached
  24748), external checker passed against a live
  local server fixture. Scorecard: 321/326
  projects.
- Shell progress counts for budgets: mapped
  from ReAct (Yao et al., arXiv:2210.03629,
  fetched this cycle) — reasoning must track
  actual progress from observations. Cycle 296
  armed the verify gate on shell mutations, but
  every other progress signal keyed on edit-only
  mutations: after a shell-applied fix the
  exploration budget still refused reads
  ("until you edit"), last-change tracking never
  started (finish check could not fire), and the
  turn-4/12/final nudges plus the cycle-304
  notes deferral ignored shell progress.
  Successful non-exploratory shell runs now
  count as progress at all six sites (exploration
  refusal, last-mutation turn + empty-total reset,
  final-verification nudge, turn-12 reminder,
  turn-4 budget nudge, notes deferral); finish-
  check copy now says "changed" not "edited".
  Test
  `shell_progress_counts_for_budgets_and_finish_check`
  pins read-after-shell-fix execution and
  finish-check firing from a shell-only change.
  Suites 254 default / 279 http green; release
  http build ok; mock bench 0/2 documented.
  Dogfood cycle 326 recorded: shell-driven log
  rotation (tools 2, tok 5824+779, cached 4444),
  external checker passed. Scorecard: 322/327
  projects.
- Lessons report shell progress: mapped from
  Self-Refine (Madaan et al., arXiv:2303.17651,
  fetched this cycle) — feedback quality drives
  refinement, and the episodic lesson is the
  feedback the next session reads. After a
  shell-only fix, completed/provider_error/
  abort lesson details recorded mutations=0
  with no shell segment, teaching the next
  session the run changed nothing. All four
  model-loop detail formats now append
  " shell=N" iff substantive shell runs happened
  (shell_part helper); edit-only runs keep the
  historical byte shape. Test
  `completed_lesson_reports_shell_progress`
  pins shell=1 on shell-only runs and absence
  on edit-only runs. Suites 255 default / 280
  http green; release http build ok; mock bench
  0/2 documented. Dogfood cycle 327 recorded:
  shell-only fix under --lessons (tools 2, tok
  5499+362, cached 4444) — live lesson line
  reads "mutations=0 shell=1"; external checker
  passed. Scorecard: 323/328 projects.
- Research-only one-shot persistence audit (no
  product change): mapped from SWE-bench
  (Jimenez et al., arXiv:2310.06770, fetched
  this cycle) — recorded state must mean exactly
  what the protocol claims. Audited one-shot
  session persistence in main.rs: seeding reads
  the store only when one exists, and the turn
  is appended back ONLY on resumed workspaces
  (seeded > 0), so fresh one-shot and benchmark
  workspaces stay pristine by construction —
  deliberate and documented in code; append
  failures are best-effort by the same
  never-break-the-loop philosophy as lessons.
  No evidenced gap, so no churn edits. Dogfood
  cycle 328 recorded: URL parser/normalizer CLI
  from scratch (tools 5, tok 32206+20421, cached
  23864), external checker passed vs an
  independent urllib-based reference.
  Scorecard: 324/329 projects.
- Quantify diff rendering elisions: mapped
  from ColBERT's efficiency framing (Khattab &
  Zaharia, arXiv:2004.12832, fetched cycle 314)
  — bounded rendering must still disclose
  exactly what it dropped. render_diff's global
  marker said only "(further changes elided in
  display)" and per-line clips were a bare
  ellipsis. The global marker now states the
  exact remaining count "(N further change lines
  elided in display)" via an emitted-diff-lines
  counter (run markers already quantified), and
  capped() lines carry "(+N chars)". Tests
  updated/extended in
  render_diff_bounds_alternating_changes
  (marker line carries a digit count) and
  render_diff_elides_long_change_runs_and_lines
  ((+4800 chars) on a 5000-char line). Suites
  256 default / 281 http green; release http
  build ok; mock bench 0/2 documented. Dogfood
  cycle 329 recorded: unified-diff patch applier
  from scratch (tools 5, tok 35823+53696, cached
  28832), external checker passed. Scorecard:
  325/330 projects.
- Quantify display-clip elisions: mapped from
  Anthropic's "Building effective agents"
  (fetched this cycle) — prioritize transparency
  by explicitly showing the agent's working
  state. The last two bare-ellipsis clippers
  now quantify exactly: session.rs
  clip_display_line renders "(+N chars)" beyond
  the kept prefix (doctor values, /model, prompt
  echo, plan steps), and agent.rs truncate()
  renders "[truncated: +N chars]" (lesson first
  lines, repo context, retrieval body). Bounds
  unchanged (same kept counts); only accounting
  added. Tests:
  display_line_clips_long_metadata_lines
  (updated pins (+300)/(+100)) and
  truncate_quantifies_elision. Suites 256
  default / 281 http green; release http build
  ok; mock bench 0/2 documented. Dogfood cycle
  330 recorded: live display-clip probe (tools
  6, tok 27762+6616, cached 22316); agent script
  rerun green plus an independent probe passed.
  Scorecard: 326/331 projects.
- Quantify the last bare line clippers: mapped
  from Anthropic's long-running harness guidance
  (fetched this cycle) — compaction/display
  bounds must stay faithful about what they
  dropped. Sweeping every remaining "…" site
  found two unquantified clippers:
  bounded_line_content (grep/retrieval hit
  lines, 500-char cap) and first_line
  (transcript entries, 200-char cap), both bare
  ellipsis. Both now render "(+N chars)" with
  the exact elided count. Deliberate exceptions
  left bare with reasons: TUI fit() width clips
  (box geometry forces the budget; body elision
  above it is quantified) and the windowed
  lessons-loader marker (exact count unknowable
  from a windowed read, cycle 294). Tests:
  grep_hit_lines_are_length_capped and
  first_line_caps_long_lines updated to pin
  quantified forms. Suites 257 default / 282
  http green; release http build ok; mock bench
  0/2 documented. Dogfood cycle 331 recorded:
  live long-line probe (tools 5, tok 16728+3980,
  cached 13880); agent script rerun green plus
  an independent probe passed. Scorecard:
  327/332 projects.
- Disclose retrieval pool size at context head:
  mapped from "Lost in the Middle" (Liu et al.,
  arXiv:2307.03172, fetched this cycle) —
  head-of-context disclosure is actually
  attended. Pre-retrieval silently showed the
  top 12 of a possibly much larger candidate
  pool, indistinguishable from a complete pool.
  When the pool exceeds 12, the retrieved
  context now opens with "[showing top 12 of N
  ranked candidate lines; use grep for the
  rest]" (exact count, head placement surviving
  the 3000-char truncate); at/under budget no
  marker appears (no false caps). Test
  `relevant_context_discloses_candidate_pool_size`
  pins both sides. Suites 258 default / 283 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 332 recorded:
  pool-overflow bugfix (18 mention candidates;
  tools 5, tok 10018+680, cached 8144), external
  checker passed. Scorecard: 328/333 projects.
- Quantify edit-error and provider-error clips:
  mapped from Anthropic's context-engineering
  guidance (fetched this cycle) — bounded
  outputs must disclose exactly what they
  dropped. The .take() sweep found three more
  bare clips: the pattern echo in
  pattern_not_found_message (200-char cap),
  similar-line candidates (160-char cap), the
  MultipleMatches pattern (200-char cap), and
  the provider error-body excerpt (500-char
  cap) — all now quantified ("(+N chars)";
  error body states "showing first 500 of N
  chars read" against its bounded 8KiB read).
  Tests: edit_error_clips_are_quantified and
  error_body_excerpt_quantifies_elision. Suites
  258 default / 284 http green (zero warnings
  both feature sets); release http build ok;
  mock bench 0/2 documented. Dogfood cycle 333
  recorded: live edit-error probe (tools 26, tok
  257365+31911, cached 119100); agent script
  rerun green plus an independent probe passed.
  Scorecard: 329/334 projects.
- Research-only silent-truncation sweep (no
  product change): mapped from "Lost in the
  Middle" (Liu et al., arXiv:2307.03172,
  fetched this cycle) — undisclosed truncation
  corrupts attended positions. Audited every
  remaining .take(/skip/split_at/format-precision
  site in src/: all are probe caps (cap+1 exact
  detection), quantified markers (cycles
  293-333), structural skips (argv, history
  pairing, head/tail compaction), ASCII-delimiter
  splits (boundary-safe), the binary sniff
  (8KiB by design), or the two documented bare
  exceptions (TUI fit() width clip; windowed
  lessons marker). Format-precision sweep found
  only the perf-cost numeric format. No silent
  caps remain beyond documented exceptions, so
  no churn edits. Dogfood cycle 334 recorded:
  JSON-lines log analyzer from scratch (tools 9,
  tok 45221+8803, cached 39176), external checker
  passed vs an independent reference counter.
  Scorecard: 330/335 projects.
- Research-only config-clamp audit (no product
  change): mapped from Anthropic's "Building
  effective agents" (fetched this cycle) —
  stopping conditions/budgets must be explicit
  and bounded. Auditing Config::set numeric
  edges found them already sound and tested:
  max_turns and shell_timeout parse with
  unparseable-keeps-current semantics, clamped
  to 1..=200 and 1..=600 respectively (0 clamps
  to 1, verified by existing tests at config.rs)
  — no zero-turn or unbounded-timeout config is
  reachable. No evidenced gap, so no churn
  edits. Dogfood cycle 335 recorded: SemVer
  compare/sort/bump CLI from scratch (tools 5,
  tok 35327+8641, cached 26168), external checker
  passed vs an independent reference comparator.
  Scorecard: 331/336 projects.
- Splash marks blocked session stores: mapped
  from the frontier provider's function-calling guide (fetched
  this cycle) — state/exposure honesty about
  what the tool surface can actually do. A
  symlinked or non-regular session file makes
  every store operation refuse, yet the splash
  counted it as "0 entr(ies) on disk" -
  indistinguishable from an empty store.
  SessionStore::blocked() now exposes the shared
  guard (symlink components + non-regular file);
  the splash prints "session store: blocked
  (symlinked or non-regular path); resume
  disabled" instead of the count, while empty
  and populated stores keep their exact counts.
  Test `splash_marks_blocked_session_store`
  (FIFO fixture) pins blocked + no zero claim.
  Suites 259 default / 285 http green; release
  http build ok; mock bench 0/2 documented.
  Dogfood cycle 336 recorded: live splash probe
  (tools 5, tok 18737+4137, cached 5176); agent
  script rerun green (blocked/empty/populated)
  plus an independent probe passed. Scorecard:
  332/337 projects.
- Quantify the windowed lessons-excerpt marker:
  mapped from Reflexion (Shinn et al.,
  arXiv:2303.11366, fetched this cycle) —
  episodic memory text must disclose what it
  dropped so the agent can judge re-read vs move
  on. The >512KiB windowed loader path was the
  last bare context marker ("…[middle
  truncated]…"): exact char elision is
  unknowable without slurping, but the file byte
  size is known from metadata, so the marker now
  reads "showing 2000-char head + 4000-char tail
  of {len}-byte file" (provider error-body
  precedent, cycle 333) instead of a bare marker
  or a guessed count. Test
  `lessons_windowed_marker_states_file_size`
  pins the exact byte total on a 606021-byte
  fixture; the stale 6050-char bound in the
  large-file test moves to 6100 for the longer
  marker (measured 6083). Suites 260 default /
  286 http green; release http build ok; mock
  bench 0/2 documented. Dogfood cycle 337
  recorded: live nested --lessons probe (tools
  9, tok 39270+8101, cached 28436); agent script
  PASS twice plus an independent rerun PASS
  (marker copied verbatim with 606021-byte
  total). Scorecard: 333/338 projects.
- Quantify TUI frame line clips: mapped from
  Anthropic's context-engineering guidance
  (anthropic.com/engineering/effective-context-engineering-for-ai-agents,
  fetched this cycle) — bounded displays spend
  a finite budget and must maximize signal.
  fit() was the last documented bare clip: a
  lone ellipsis said "some dropped" for 1 char
  or 10,000 alike. Truncated lines now carry an
  exact "(+N)" dropped-char suffix funded by
  popping kept chars within the same cell
  budget (bare ellipsis only when the suffix
  cannot fit a degenerate inner width); the
  wide-char cell invariant is preserved (pops
  tracked in cells, drops counted in chars,
  control chars excluded from the count). Test
  `frame_quantifies_truncated_line_elision`
  pins "| xxxxxxxxxx…(+30) |" at width 20 and
  the CJK case at exactly 20 cells. Suites 261
  default / 287 http green (zero warnings);
  release http build ok; mock bench 0/2
  documented. Dogfood cycle 338 recorded: live
  TUI probe (tools 9, tok 41344+13758, cached
  25736); agent script green twice plus an
  independent probe (43 shown + (+67) == 110,
  all frame lines 72 chars). Scorecard:
  334/339 projects.
- Doctor shows session-store state: mapped
  from SWE-bench (Jimenez et al.,
  arXiv:2310.06770, fetched this cycle) —
  executed-state evaluation requires the
  harness state itself to be visible. The
  splash marks blocked stores (cycle 336) but
  doctor, the capability-transparency surface,
  said nothing about sessions. It now appends
  a "sessions=" segment only when .autobuild
  exists (absent is the norm and stays silent,
  like config_files/notes): exact capped count
  ("N entr(ies) on disk", "+" form past the
  16MiB scan cap), or "blocked (resume
  disabled)" for symlinked/non-regular session
  paths - never a misleading zero. Test
  `doctor_shows_session_store_state` pins all
  four states (absent/empty/populated/blocked).
  Suites 262 default / 288 http green (zero
  warnings); release http build ok; mock bench
  0/2 documented. Dogfood cycle 339 recorded:
  live doctor probe (tools 6, tok 25829+5433,
  cached 20652); agent script rerun green
  (4 PASS) plus an independent probe passed.
  Scorecard: 335/340 projects.
- NOTES scaffold gains a feature checklist:
  mapped from Anthropic's long-running harness
  guidance (anthropic.com/engineering/effective-harnesses-for-long-running-agents,
  fetched this cycle) — the initializer seeds
  a feature list up front, and agents must not
  declare victory or mark work done without
  verification. The NOTES.md scaffold now
  carries a "## Feature checklist" section
  with the checkbox convention (check off only
  after verifying end-to-end), and the system
  prompt's note-taking guidance teaches the
  discipline explicitly. create_new semantics
  are preserved: existing notes are never
  overwritten. Existing tests
  `init_seeds_notes_scaffold` and
  `system_prompt_invites_structured_note_taking`
  extended (RED first). Suites 262 default /
  288 http green (zero warnings); release http
  build ok; mock bench 0/2 documented. Dogfood
  cycle 340 recorded: live checklist probe
  (tools 4, tok 16962+5063, cached 5572);
  agent script rerun green (3 PASS, incl. a
  nested run that verified add/mul before
  checking both items) plus an independent
  probe passed. Scorecard: 336/341 projects.
- Defer finish on unchecked resumed checklist:
  mapped from the frontier provider's evals guidance
  (frontier provider docs,
  fetched this cycle) — every expected outcome
  is a graded assertion, and unmet assertions
  are not a pass. The long-running harness
  failure mode is the mirror image: a resumed
  agent declares victory while the checklist
  still lists unverified work. When resumed
  NOTES.md contains unchecked "- [ ]" items
  (counted deterministically at resume) and a
  run finishes with zero mutations and notes
  untouched, the first finish is now deferred
  once, naming the exact unchecked count ("do
  the remaining work, verifying each item, or
  correct the notes"). Mutually exclusive with
  the stale-notes deferral (which requires
  mutations); all-checked and notes-free runs
  never nudge. Test
  `finish_nudges_when_resumed_checklist_unchecked`
  pins fired-once + exact count (2) + both
  negatives. Suites 263 default / 289 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 341 recorded: live
  deferral probe (tools 4, tok 14487+4160,
  cached 11588); agent script rerun green
  (3 PASS) plus an independent nested probe
  passed. Scorecard: 337/342 projects.
- Doctor counts unchecked checklist items:
  mapped from ReAct (Yao et al.,
  arXiv:2210.03629, fetched this cycle) —
  reasoning must ground in observations, and
  the operator surface is an observation too.
  The cycle-341 deferral keys on unchecked
  "- [ ]" items in resumed notes, but doctor's
  notes segment showed only chars loaded, so
  the deferral's trigger was invisible before
  it fired. The counting is now one shared
  helper (`unchecked_checklist_items`, used by
  both the gate and doctor, counted on the same
  injected excerpt), and the segment reads
  "(N chars loaded, M unchecked)" when M > 0;
  zero-unchecked format is unchanged. Test
  `doctor_notes_suffix_counts_unchecked_items`
  pins the exact "(33 chars loaded, 2
  unchecked)" form and the silent all-checked
  case. Suites 264 default / 290 http green;
  release http build ok; mock bench 0/2
  documented. Dogfood cycle 342 recorded: live
  doctor probe (tools 4, tok 13276+3185,
  cached 10948); agent script rerun green
  (4 PASS) plus an independent probe passed.
  Scorecard: 338/343 projects.
- Resume plan line states unchecked count:
  mapped from SWE-agent (Yang et al.,
  arXiv:2405.15793, fetched this cycle) — the
  agent-computer interface includes every
  surface the agent and operator read, and
  stale or partial descriptions mislead both.
  This cycle's ACI audit verified every tool
  description against behavior (list_files '/'
  suffix, 8192-char read pages, grep skip
  markers, 16MiB edit cap named in its error,
  head+tail shell capture) — all accurate, no
  stale claims. The one parity gap found: the
  resume plan line showed only chars loaded
  while doctor (cycle 342) states the unchecked
  count, so the two session-start surfaces
  disagreed. The plan line now reads
  "(N chars, M unchecked)" when M > 0 (shared
  counter, zero-case unchanged). Test
  `resume_plan_states_unchecked_count` pins
  both forms. Suites 265 default / 291 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 343 recorded: live
  resume-plan probe (tools 4, tok 14165+5167,
  cached 11460); agent script rerun green
  (3 PASS) plus an independent nested probe
  passed. Scorecard: 339/344 projects.
- Splash shows notes state: mapped from
  MemGPT (Packer et al., arXiv:2310.08560,
  fetched this cycle) — tiered memory must be
  visible at the tier boundary or operators
  cannot tell what the fast tier holds. The
  compaction audit first confirmed resumed
  notes/lessons survive deep compaction by
  prefix design (cycle 318 keep-set) — no gap
  there. The remaining silent surface was the
  REPL splash: doctor (342) and the resume
  plan (343) state notes/checklist state, the
  splash did not. It now prints the same
  presence-only line via the shared
  notes_suffix_for (identical wording, cannot
  drift), silent when NOTES.md is absent. Test
  `splash_shows_notes_state` pins absent-silent
  and the exact "(25 chars loaded, 2
  unchecked)" form. Suites 266 default / 292
  http green; release http build ok; mock
  bench 0/2 documented. Dogfood cycle 344
  recorded: live splash probe (tools 6, tok
  20905+3687, cached 17708); agent script
  rerun green (3 PASS) plus an independent
  probe passed. Scorecard: 340/345 projects.
- Pin slash-help/dispatch parity by test:
  mapped from the frontier provider's agents guidance
  (frontier provider docs,
  fetched this cycle) — runtime surfaces must
  state/manage what they actually execute.
  This cycle's audit found /help and the
  dispatch table in exact agreement (all nine
  commands incl. /quit and /q aliases listed;
  CLI --help likewise accurate), but parity
  rested on spot assertions while drift had
  already needed manual fixes three times
  (cycles 308/319-321). New token-wise guard
  `help_lists_exactly_the_slash_commands`
  checks both directions (every dispatched
  command listed; every listed token a real
  command), proven effective by a temporary
  mutation (help text renamed /theme ->
  named failure "help omits /theme", restored
  green). No product behavior change. Suites
  267 default / 293 http green; release http
  build ok; mock bench 0/2 documented. Dogfood
  cycle 345 recorded: live help-parity probe
  (tools 5, tok 21509+6215, cached 16824);
  agent script rerun green (4 PASS) plus an
  independent probe passed. Scorecard:
  341/346 projects.
- Pin CLI help parity by test: applying the
  cycle-345 guard one level up (frontier provider agents
  guidance, fetched previous cycle — surfaces
  must state what they execute). The binary
  --help test held only spot assertions while
  cli.rs accepts 12 long flags and 5
  subcommands; the new guard
  `cli_help_lists_every_flag_and_subcommand`
  checks both directions token-wise (reverse
  scoped to USAGE/FLAGS, since EXAMPLES
  legitimately shows cargo's --features;
  short aliases -h/-V/-y deliberately
  abbreviated in help). Mutation-proven:
  renaming --tui in help failed named, restored
  green. No product behavior change. Suites
  268 default / 294 http green; release http
  build ok; mock bench 0/2 documented. Dogfood
  cycle 346 recorded: live CLI help probe
  (tools 5, tok 18554+5563, cached 14020);
  agent script rerun green (5 PASS) plus an
  independent probe passed. Scorecard:
  342/347 projects.
- run_official gains --strict: mapped from
  the SWE-bench leaderboards (swebench.com,
  fetched this cycle) — published results are
  argued from executed outcomes, and a cohort
  runner must be able to fail a gate. Auditing
  runner parity found run_bench's --strict
  (exit 1 unless all pass) had no counterpart:
  run_official always exited 0, so scripts/CI
  could only learn of a failed cohort by
  parsing JSON. It now accepts --strict and
  returns 1 when resolved < instances (default
  unchanged: exit 0). Verified without a real
  cohort via a monkeypatched import harness
  (strict+unresolved=1, plain+unresolved=0,
  strict+resolved=0). Suites unchanged 268
  default / 294 http (no Rust change); mock
  bench 0/2 documented. Dogfood cycle 347
  recorded: strict harness probe (tools 14,
  tok 73733+15633, cached 46320); agent script
  rerun green plus an independent harness
  passed. Scorecard: 343/348 projects.
- Document run_official --strict: mapped from
  the frontier provider's evaluation best practices
  (frontier provider docs,
  fetched this cycle) — automated scoring only
  works when success criteria are stated where
  operators look. Cycle 347's --strict existed
  in --help only; the protocol doc
  (docs/OFFICIAL.md) and benchmarks README now
  state its exit semantics (exit 1 unless every
  selected instance resolved; incremental
  persistence either way). Docs-only change;
  suites unchanged 268 default / 294 http;
  mock bench 0/2 documented. Dogfood cycle 348
  recorded: docs-consistency probe (tools 5,
  tok 23632+4298, cached 17604); agent script
  rerun green (4 PASS) plus an independent
  probe passed. Scorecard: 344/349 projects.
- Research-only clean-state audit (no product
  change): mapped from Voyager (Wang et al.,
  arXiv:2305.16291, fetched this cycle) —
  lifelong agents persist skills and progress
  outside the context window. Autobuild's
  analogs are NOTES.md/checklist resume
  (cycles 301-304/340-344) and lessons memory.
  Two candidate additions were audited and
  rejected on evidence: (1) prompt-level
  git-commit checkpoints (Anthropic harness
  practice) would silently vanish agent work
  from benchmark patch capture, which reads
  `git diff` — correctly absent; (2) a
  Voyager-style executable skill library is a
  large feature with no eval evidence of a win
  here — deferred per the routing rule. No
  churn edits. Dogfood cycle 349 recorded:
  loan amortization CLI from scratch (tools
  13, tok 93254+38480, cached 66008) — FAIL:
  independent full-precision checker passed 6
  valid cases byte-exact and 13 error cases,
  but a single-month loan emitted a phantom
  zero month=2 from a float-residue
  `while balance > 0` loop with no epsilon
  snap (the agent's own verifier shared the
  loop shape and missed it). Scorecard:
  344/350 projects.
- Prompt gains numeric-loop hygiene: mapped
  from the cycle-349 dogfood failure above —
  executed-state evaluation found a defect the
  agent's self-verification structurally could
  not see (its reference shared the loop). The
  generic lesson now lives in the system
  prompt: loops terminating on a computed
  value reaching zero/a target must snap
  within a small epsilon and clamp, never loop
  on raw float residue, and the immediate-stop
  boundary case must be tested. Test
  `system_prompt_warns_about_float_loop_termination`
  pins the guidance. Suites 269 default / 295
  http green; release http build ok; mock
  bench 0/2 documented. Dogfood cycle 350
  recorded: amortization retry from scratch
  (tools 11, tok 71738+22692, cached 39664) —
  PASS: the agent added a relative-epsilon
  snap (principal*1e-9) and the independent
  checker passes all 9 valid cases byte-exact
  including the single-month case that failed
  cycle 349, plus 13 error cases. Scorecard:
  345/351 projects.
- Prompt gains independent-verification
  guidance: mapped from Anthropic's
  multi-agent research post
  (anthropic.com/engineering/built-multi-agent-research-system,
  fetched this cycle) — separation of concerns
  and independent investigations reduce path
  dependency and shared blind spots. The
  single-agent analog: when writing its own
  checks, the agent must derive expected
  values by an independent method (closed-form
  formula, hand-computed anchor, different
  algorithm) instead of mirroring the
  implementation — generalizing the cycle-349
  failure where a same-shaped reference
  checker missed the phantom month. Test
  `system_prompt_invites_independent_verification`
  pins the guidance. Suites 270 default / 296
  http green; release http build ok; mock
  bench 0/2 documented. Dogfood cycle 351
  recorded: proleptic Gregorian weekday CLI
  from scratch (tools 11, tok 43041+8132,
  cached 36616) — PASS vs an independent
  datetime oracle (anchors, 400 random dates,
  leap centuries, 15 invalid classes) with no
  forbidden imports in the product file.
  Scorecard: 346/352 projects.
- Label verify-blocked exhaustion distinctly:
  mapped from the Agents SDK runner guidance
  (frontier provider docs,
  fetched this cycle) — runtime failures,
  guardrail blocks, and tool errors are
  distinct outcome classes and must be handled
  (and recorded) deliberately. Autobuild's
  lessons taxonomy had completed /
  provider_error / incomplete(max_turns) /
  incomplete(empty_replies), but a run that
  exhausted its turns because the verify gate
  kept blocking the finish was labelled plain
  incomplete(max_turns) — indistinguishable
  from stopping mid-work. When the last verify
  failure is on the current mutation counts,
  the lesson now records
  incomplete(verify_failed) with the command
  and exit code; plain mid-work exhaustion is
  unchanged (byte-identical label/detail).
  Test `max_turns_lesson_distinguishes_verify_blocked`
  pins label, exit detail, and absence of the
  plain label. Suites 271 default / 297 http
  green; release http build ok; mock bench 0/2
  documented. Dogfood cycle 352 recorded: live
  lessons-label probe (tools 4, tok
  16996+4777, cached 12356); agent script
  rerun green (2 PASS) plus an independent
  nested probe passed. Scorecard: 347/353
  projects.
- Dogfood header gains Wilson CI: mapped from
  the Terminal-Bench leaderboards
  (tbench.ai, fetched this cycle) — resolution
  rate is reported with its 95% confidence
  interval alongside tokens and cost, never a
  bare percent. The official comparison
  already did this (compare.py Wilson); the
  dogfood scorecard header now matches: "(98%;
  95% Wilson CI 96%-99%)" for 347/353, same
  formula, empty-scorecard case unchanged.
  Also audited this cycle: direct-grammar
  failure prefixes cover every dispatch
  failure class (list is infallible by capped
  walk) — no gap. Suites unchanged 271
  default / 297 http (Python-only change);
  mock bench 0/2 documented. Dogfood cycle
  353 recorded: Wilson probe (tools 10, tok
  65284+6870, cached 32892); agent script
  rerun green (3 PASS) plus independent
  recomputation passed. Scorecard: 348/354
  projects.
- Runner headlines gain Wilson CIs: the
  cycle-353 honesty applied to the remaining
  bare percents. run_bench's pass@1 line and
  run_official's resolved line now carry the
  same 95% Wilson interval compare.py
  publishes ("pass@1 0/2 (0%; 95% Wilson CI
  0%-66%)" on the mock sanity run; a 9/9 suite
  reads (100%; 95% Wilson CI 70%-100%) instead
  of implying certainty). Summary JSON shapes
  are unchanged — console surface only. Suites
  unchanged 271 default / 297 http (Python-only
  change); mock bench 0/2 documented (now with
  CI). Dogfood cycle 354 recorded: headline-CI
  probe (tools 14, tok 88518+7751, cached
  44388); agent script rerun green (3 PASS:
  both headlines + compare.py formula parity)
  plus independent harness passed. Scorecard:
  349/355 projects.
- Docs prose headlines gain Wilson CIs:
  completing the cycles 353-354 honesty arc —
  every rate surface now carries its interval:
  generated comparison (compare.py), dogfood
  header, both runner consoles, and now the
  prose in OFFICIAL.md (58/176 26%-40%, 58/175
  27%-40%, shared 52/160 vs 51/160 at 26%-40%
  vs 25%-39%) and benchmarks/README. Values
  verified against the generated comparison.md
  they summarize. Also audited this cycle
  (frontier provider prompt-caching guide, fetched):
  Autobuild already keeps a stable system/tools
  prefix and reports cached tokens per run —
  no structural gap on this provider. Docs-only
  change; suites unchanged 271 default / 297
  http; mock bench 0/2 (with CI) documented.
  Dogfood cycle 355 recorded: docs-CI probe
  (tools 9, tok 51848+7015, cached 34452);
  agent script rerun green (4 PASS) plus
  independent recomputation passed. Scorecard:
  350/356 projects.
- Approval errors name only real remedies:
  mapped from the Agents SDK guardrails guide
  (frontier provider docs,
  fetched this cycle) — validation belongs at
  the tool creating the side effect, and an
  approval denial must state the real path to
  approval. Autobuild's write/edit Denied
  errors promised approval via "--yes or
  interactive confirm", but no per-call
  interactive confirm flow exists anywhere in
  the product (approval is run-level: --yes,
  --unattended, auto_approve config) — a model
  could retry expecting a prompt that never
  comes. Both messages now name only the real
  remedies, matching the already-honest MCP
  variants. Test
  `approval_errors_name_only_real_remedies`
  pins remedy-present and phantom-absent.
  Suites 272 default / 298 http green; release
  http build ok; mock bench 0/2 documented.
  Dogfood cycle 356 recorded: live approval
  probe (tools 4, tok 14492+3308, cached
  11588); agent script rerun green (3 PASS)
  plus an independent probe passed. Scorecard:
  351/357 projects.
- Research-only remedy/MCP audit (no product
  change): mapped from the MCP tools spec
  (modelcontextprotocol.io/specification/2025-06-18/server/tools,
  fetched this cycle) — tool errors split into
  protocol errors and execution errors, and
  validation belongs at the tool boundary.
  Extending cycle 356's remedy sweep: shell
  and MCP denial messages all name real
  remedies (AUTOBUILD_ALLOW_SHELL / allow_shell
  config, auto_approve launch config — verified
  against config.rs). MCP spec audit: tools
  capability declared, listChanged honestly
  omitted (static list never changes), unknown
  tool is a -32602 protocol error naming the
  tool, execution failures use isError results.
  No gaps found, so no churn edits. Dogfood
  cycle 357 recorded: strict Base64 codec CLI
  from scratch (tools 5, tok 28488+8587,
  cached 21688) — PASS vs an independent
  base64-module oracle (lengths 0..1024,
  all-byte-value file, canonical-form
  rejections, mode alphabets). Scorecard:
  352/358 projects.
- Deep compaction marks dropped messages:
  mapped from the frontier provider's compaction guide
  (frontier provider docs,
  fetched this cycle) — compaction carries
  state forward explicitly; silently dropping
  context breaks that contract. Autobuild's
  deep_compact dropped whole middle messages
  with no in-context trace, the last elision
  violating the house quantified-marker policy
  (every other cap states its size where it
  lands). It now inserts a system junction
  marker "…[N earlier message(s) elided by
  compaction]…" with the exact dropped count
  (middle slice plus any orphan-stripped tool
  results). Test
  `deep_compaction_marks_dropped_messages`
  pins count 10 at the junction; the pairing
  test bound moves 8 -> 9 for the marker.
  Suites 273 default / 299 http green; release
  http build ok; mock bench 0/2 documented.
  Dogfood cycle 358 recorded: deep-compaction
  probe (tools 4, tok 15967+4602, cached
  9028); agent script rerun green (repo tests
  + nested six-file run) plus direct cargo
  test passed. Scorecard: 353/359 projects.
- Resume label states omitted entries: mapped
  from the frontier provider's keep-prefix-unchanged guidance
  (frontier provider docs,
  fetched this cycle) — prefix changes should
  be explicit and append-only where possible.
  The resume window (last 12 entries / 6 pairs)
  silently dropped earlier store entries, so
  the seeded slice read as the whole transcript
  in the untrusted-history label. Seeding now
  records the omitted count (exact via the
  splash-precedent 16MiB-capped store count,
  lower-bound "+" form when the scan caps;
  skipped entirely when the window was not
  full, which proves nothing was omitted) and
  the label + plan line state it. Tests:
  `resume_label_states_omitted_entries`
  (exact, capped, zero) and the extended seed
  test (16-entry store -> (4, false)). Suites
  274 default / 300 http green (zero warnings);
  release http build ok; mock bench 0/2
  documented. Dogfood cycle 359 recorded:
  live resume probe (tools 4, tok 14450+4461,
  cached 11716); agent script rerun green
  (2 PASS) plus independent probes passed
  (16-entry states 4 not loaded; 4-entry and
  exact-12-entry stores plain). Scorecard:
  354/360 projects.
- Research-only reasoning/prefix audit (no
  product change): mapped from the frontier provider's
  reasoning guide (frontier provider docs,
  fetched this cycle) — reasoning tokens occupy
  the output budget and prefix changes can
  drop reasoning items. Autobuild's posture
  was re-verified against the guide: reasoning
  effort is sent only where live-probed
  (muse-ember max, 16384-token budget with
  length-retry-without-reasoning, cycles
  238-239 — the guide's reserve-more guidance
  is noted but hundreds of live runs since
  show no exhaustion at 16384 on this model);
  every prefix-changing operation now carries
  a quantified in-context marker (compaction
  358, resume window 359, ingest bounds since
  cycle 38). No evidenced gap, so no churn
  edits. Dogfood cycle 360 recorded: exact
  dice probability CLI from scratch (tools 9,
  tok 55426+7521, cached 47496) — PASS vs
  brute-force enumeration and independent
  Fraction DP (incl. 50d200 sum-to-1). Scorecard:
  355/361 projects.
- Research-only retention audit (no product
  change): mapped from the frontier provider's conversation
  state guidance (frontier provider docs,
  fetched this cycle) — manual replay keeps
  alternating history with every item preserved.
  Autobuild's bounded replay (last 6 pairs)
  was audited for silent live expiry: retention
  removes oldest-first so seeded_count
  decrements exactly on seeded fronts (and
  saturates at zero), the untrusted label
  disappears only when resumed content has
  actually left the window, and store totals
  stay operator-visible via sessions=. No
  silent-drop gap beyond the quantified seed
  window (cycle 359); no churn edits. Dogfood
  cycle 361 recorded: exact-rational
  temperature converter from scratch (tools
  5, tok 23014+6182, cached 18360) — PASS vs
  an independent Kelvin-base Fraction oracle
  (300 random decimals x all unit pairs,
  absolute-zero anchors, invalid classes).
  Scorecard: 356/362 projects.
- Direct write rejects empty content: mapped
  from Anthropic's tool-writing guidance
  (anthropic.com/engineering/writing-tools-for-agents,
  fetched this cycle) — helpful errors teach
  the correctly formatted input instead of
  opaque failure or silent damage. The direct
  grammar's `write <path>: ` (empty content)
  silently truncated the target to zero bytes
  under --yes (the no-colon form was already
  safe: its filter falls through to the model
  loop). It is now a "Write syntax:" error
  mirroring the Edit syntax arm, recorded in
  lessons via the direct_failed prefixes. Test
  `write_without_content_is_syntax_error_not_empty_truncation`
  pins syntax + byte-identical file + lesson.
  Suites 275 default / 301 http green; release
  http build ok; mock bench 0/2 documented.
  Dogfood cycle 362 recorded: live write probe
  (tools 4, tok 14888+3134, cached 10948);
  agent script rerun green (3 PASS) plus an
  independent probe passed. Scorecard:
  357/363 projects.
- Grep gains a limit parameter: mapped from
  Anthropic's tool-writing guidance
  (anthropic.com/engineering/writing-tools-for-agents,
  fetched previous cycle) — pagination/range
  selection with sensible defaults steers
  agents to token-efficient strategies. Grep
  had only a fixed internal cap (50 agent /
  100 MCP); both surfaces now accept an
  optional limit through one shared helper
  (missing -> surface default, 0 -> 500 hard
  max, clamped 1..=500), the tool schema
  documents it, and the truncation marker
  states the EFFECTIVE limit instead of a
  hard-coded constant. Direct-grammar grep
  keeps its terse fixed form. Tests:
  `grep_effective_limit_clamps_to_hard_max` +
  `grep_tool_honors_limit_argument`. Suites
  276 default / 302 http green (zero
  warnings); release http build ok; mock
  bench 0/2 documented. Dogfood cycle 363
  recorded: live MCP probe (tools 4, tok
  17814+6749, cached 13508); agent script
  rerun green (3 PASS) plus independent MCP
  probes passed (schema, paging, default,
  limit=0 hard-max). Scorecard: 358/364
  projects.
- Listings gain a limit parameter: pagination
  parity with grep (cycle 363) for the other
  enumerated surface. list_files on both the
  agent and MCP paths used a fixed 200-entry
  cap; both now accept an optional limit via
  one shared helper (missing -> 200 on both
  surfaces, 0 -> 1000 hard max, clamped
  1..=1000), the tool schema documents it, and
  the truncation marker states the effective
  limit. Tests:
  `list_effective_limit_clamps_to_hard_max` +
  `list_tool_honors_limit_argument`. Suites
  278 default / 304 http green (zero
  warnings); release http build ok; mock
  bench 0/2 documented. Dogfood cycle 364
  recorded: live MCP list probe (tools 5, tok
  27795+6937, cached 20792); agent script
  rerun green (3 PASS) plus independent MCP
  probes passed. Scorecard: 359/365 projects.
- Research-only evaluator audit (no product
  change): mapped from the frontier provider's evaluation
  cookbook (frontier provider docs,
  fetched this cycle) — LLM-as-judge evaluators
  carry documented bias toward LLM-generated
  text and prompt sensitivity, the same
  shared-blind-spot class as cycle 349.
  Autobuild's evaluator posture (programmatic
  verify gate, external deterministic checkers,
  independent-oracle dogfoods, no LLM judge)
  was re-verified as the right trade for
  coding outcomes with ground truth. No
  evidenced gap, so no churn edits. Dogfood
  cycle 365 recorded: Markdown table formatter
  from scratch (tools 8, tok 55698+31032,
  cached 44820) — PASS vs an independent
  unicodedata-width reference (CJK/combining
  widths, escapes, separator specs, malformed
  line numbers). Scorecard: 360/366 projects.
- Research-only result-surface audit (no
  product change): mapped from the Agents SDK
  results guide (frontier provider docs,
  fetched this cycle) — a result is the
  handoff/continuation surface, not just the
  final answer. Autobuild's TurnResult already
  carries plan, summary, tool output, diff
  preview, and token/cost usage beyond the
  final text; the one missing SDK surface,
  resumable approval state (interruptions +
  serialized snapshot), belongs to per-command
  approvals already on the v0.4 roadmap and
  was not forced into a small cycle. Dogfood
  cycle 366 recorded: JSON path query CLI from
  scratch (tools 5, tok 33271+15918, cached
  23096) — PASS vs an independent recursive
  evaluator (wildcards, dead branches, unicode,
  malformed-query classes). Scorecard:
  361/367 projects.
- Research-only orchestration audit (no
  product change): mapped from the Agents SDK
  orchestration guide
  (frontier provider docs,
  fetched this cycle) — "Start with one agent
  whenever you can. Add specialists only when
  they materially improve capability isolation,
  policy isolation, prompt clarity, or trace
  legibility." Autobuild's single-agent posture
  with no routing (settled cycles 9/11 for lack
  of eval evidence) matches the guidance
  exactly; routing stays gated on measured
  wins, not architecture fashion. Dogfood
  cycle 367 recorded: cron next-fire CLI from
  scratch (tools 9, tok 80016+24411, cached
  64020) — PASS vs an independent
  minute-stepping oracle (DOM/DOW OR-rule,
  Feb 29 and 2100-none boundaries, invalid
  classes; first checker draft had its own
  OR-clause bug, corrected — agent was right).
  Scorecard: 362/368 projects.
- Research-only agent-definition audit (no
  product change): mapped from the Agents SDK
  define-agents guide
  (frontier provider docs,
  fetched this cycle) — instructions are static
  with dynamic context passed separately, and
  local (runtime) context stays out of model
  context. Autobuild already matches: the
  system prompt is a static template varying
  only by workspace substitution, and the API
  key lives only in Config/provider headers,
  never in messages (audited since cycles
  185-191). No evidenced gap. Dogfood cycle
  368 recorded: URL shortener CLI from scratch
  (tools 9, tok 87124+17159, cached 52488) —
  PASS vs a scripted-sequence simulation with
  independent base36 (boundaries, monotonic
  counter, corrupt-store byte-identity).
  Scorecard: 363/369 projects.
- Research-only models/providers audit (no
  product change): mapped from the Agents SDK
  models guide
  (frontier provider docs,
  fetched this cycle) — prefer explicit model
  selection over runtime defaults, and reach
  for provider/transport overrides only when
  the workflow needs them. Autobuild already
  matches: the default model is explicit in
  code and config templates, doctor//model
  display the effective resolution (cycles
  121-128/270-283), and the single http
  transport exists because the workflow needs
  a non-frontier-provider endpoint. No evidenced gap.
  Dogfood cycle 369 recorded: Morse translator
  CLI from scratch (tools 6, tok 31523+11641,
  cached 25004) — PASS vs an independent ITU
  table oracle (round-trips, every code
  decoded, invalid classes). Scorecard:
  364/370 projects.
- MCP server gains an opt-in trace: mapped
  from the Agents SDK integrations guide
  (frontier provider docs,
  fetched this cycle) — local stdio MCP is the
  right pattern when the runtime owns
  connectivity and approvals (Autobuild's
  mcp-serve exactly), but it was silent on the
  operator channel: client misbehavior and
  line rejections left no local trace.
  AUTOBUILD_MCP_TRACE (shared boolean
  vocabulary, default off) now logs
  method+id per request and rejection reasons
  to stderr, control-stripped, with stdout
  protocol untouched. Test
  `serve_io_traced_matches_untraced_responses`
  pins wire parity. Suites 279 default / 305
  http green (zero warnings); release http
  build ok; mock bench 0/2 documented. Dogfood
  cycle 370 recorded: live MCP trace probe
  (tools 4, tok 16009+4858, cached 12996);
  agent script rerun green (3 PASS) plus
  independent probes passed (trace on/off/0,
  rejection traced with -32700 intact).
  Scorecard: 365/371 projects.
- Dogfood records gain tool_errors: mapped
  from the Agents SDK agent-evals guide
  (frontier provider docs,
  fetched this cycle) — define checks for the
  final response AND important intermediate
  actions such as tool calls, and run the same
  cases before/after a change. Official
  records already carried tool_errors
  (run_bench); dogfood records now accept an
  optional tool_errors (ERROR: count on the
  outer run, validated non-negative int,
  unknown keys otherwise still refused).
  Legacy records render "n/r" in the new
  Errors column — never a fabricated zero —
  and all 371 legacy records re-validate
  unchanged. First recorded value: cycle 371
  itself, 2 (two sandbox refusals the agent
  recovered from). Suites unchanged 279
  default / 305 http (Python-only change);
  mock bench 0/2 documented. Dogfood cycle
  371 recorded: schema probe (tools 7, errors
  2, tok 32782+4634, cached 25644); agent
  script rerun green (4 PASS) plus independent
  validation matrix passed. Scorecard:
  366/372 projects.
- Research-only eval-structure audit (no
  product change): mapped from the frontier provider's
  Promptfoo guide
  (frontier provider docs,
  fetched this cycle) — define test cases with
  assertions, keep assertions fixed across
  changes so comparisons stay meaningful, use
  executable correctness checks. The loop
  already runs exactly this discipline:
  append-only records, external checkers fixed
  per spec before the run, before/after
  comparisons on the same cases (trial-1
  headlines). No evidenced gap. Dogfood cycle
  372 recorded: Pomodoro schedule CLI from
  scratch (tools 5, errors 0, tok 28758+6894,
  cached 21944) — PASS vs an independent
  minutes-accumulation oracle (midnight wrap,
  zero-break, bounds, invalid classes).
  Scorecard: 367/373 projects.
- Research-only evals audit (no product
  change): mapped from Anthropic's
  "Demystifying evals for AI agents"
  (anthropic.com/engineering/demystifying-evals-for-ai-agents,
  fetched this cycle) — deterministic
  code-based graders are the natural fit for
  coding agents; grade outcomes/end-state over
  prescribed paths; pass@1 (first-try) is the
  coding-relevant headline while pass^k suits
  consistency-critical surfaces; a saturated
  suite tracks regressions but stops measuring
  capability. Autobuild already runs exactly
  this posture (trial-1 headlines with Wilson
  CIs, external deterministic checkers,
  capability signal carried by the 33% official
  suite while the 98% dogfood suite sits in
  regression territory). No evidenced gap.
  Dogfood cycle 373 recorded: activity
  selection CLI from scratch (tools 8, errors
  0, tok 42881+14617, cached 36628) — PASS vs
  brute-force subset enumeration (300 random
  instances: greedy equals tie-broken spec and
  subset-maximum). Scorecard: 368/374 projects.
- Research-only evaluator-optimizer audit (no
  product change): mapped from Anthropic's
  "Building effective agents"
  (anthropic.com/engineering/building-effective-agents,
  re-fetched this cycle) — the workflow fits
  when evaluation criteria are clear and
  feedback demonstrably improves output, with
  ground truth from the environment at each
  step. Autobuild's verify gate is exactly
  this loop with a programmatic (not model)
  evaluator: executed commands decide, failure
  output feeds the next iteration. No evidenced
  gap. Dogfood cycle 374 recorded: weighted
  interval scheduler from scratch (tools 10,
  errors 0, tok 93988+122086, cached 76224) —
  PASS vs brute-force subset enumeration (250
  random instances: output equals max-weight
  tie-broken optimum). Scorecard: 369/375
  projects.
- Agents gain an append_file tool: mapped
  from the frontier provider's tools guide
  (frontier provider docs,
  fetched this cycle) — tool surfaces should
  match the workflow's natural operations.
  Appending (logs, incremental notes) forced a
  whole-file rewrite or a shell redirect around
  the sandbox. append_file now exists on all
  three surfaces (model tool, direct grammar,
  MCP autobuild_append) with the same approval
  gate and honest remedies as write (cycle
  356), workspace jail, non-regular targets
  refused by metadata, a named 16MiB
  resulting-size cap checked before writing,
  mutation/notes accounting parity, and empty
  direct content as Append syntax (cycle 362
  parity). Six surface-pinning tests updated
  (doctor tools=7, splash/syntax lines, MCP
  lists/annotations). Suites 283 default / 309
  http green (zero warnings); release http
  build ok; mock bench 0/2 documented. Dogfood
  cycle 375 recorded: live append probe
  (tools 17, errors 0, tok 164262+11819,
  cached 74664); agent script rerun green
  (5 PASS) plus independent probes passed.
  Scorecard: 370/376 projects.
- Document append in README: mapped from
  the frontier provider's structured-outputs guide
  (frontier provider docs,
  fetched this cycle) — schema-constrained
  outputs suit typed extraction, not
  provider-agnostic agent summaries judged by
  execution; not adopted (free-text summaries +
  programmatic gates retained). The cycle-375
  append tool was missing from README's
  quick-start and tool table; both now document
  it (example line + "Write, append + edit
  tools" row). Suites unchanged 283 default /
  309 http; mock bench 0/2 documented. Dogfood
  cycle 376 recorded: README parity probe
  (tools 6, errors 0, tok 23379+7506, cached
  19628) — PASS (rerun). Honest infra note:
  the first outer attempt failed instantly
  because cycle 375's agent had run
  `cargo test --release` (default features),
  clobbering the http release binary with a
  feature-less build; rebuilt --features http
  (doctor http_feature=on verified) and reran
  green. Scorecard: 371/377 projects.
- Research-only strict-mode audit (no product
  change): mapped from the frontier provider's structured
  outputs guide (fetched previous cycle) —
  strict schemas constrain model output
  provider-side. Autobuild's transport
  (Chat Completions via OpenRouter) has no
  strict-mode equivalent, and its client-side
  contract already enforces at dispatch:
  named missing-arg errors, clamped numeric
  params (cycles 363-364), jail/cap refusals
  with real remedies. No evidenced gap.
  Dogfood cycle 377 recorded: greedy word-wrap
  CLI from scratch (tools 7, errors 0, tok
  41950+10935, cached 32160) — PASS vs an
  independent greedy wrapper (11 hand cases +
  200 random texts byte-exact, invariants
  checked). Scorecard: 372/378 projects.
- Strict numeric tool arguments: mapped from
  the frontier provider's function-calling guide (fetched this
  cycle) — strict mode enforces schemas
  provider-side; on this transport the client
  parser is the enforcement point. arg_u64
  silently truncated malformed numbers
  (2.5 -> 2, 12abc -> 12) into paging/limit
  decisions on corrupted values; it now
  requires the digit run to end at a JSON
  delimiter (whitespace, comma, brace) with
  floats/exponents/trailing garbage rejected
  to the surface default. Test
  `arg_u64_rejects_non_integer_tokens`.
  Suites 284 default / 310 http green (zero
  warnings); release http build ok; mock
  bench 0/2 documented. Dogfood cycle 378
  recorded: live strict-numeric MCP probe
  (tools 9, errors 0, tok 61585+21038, cached
  21512); agent script rerun green (4 PASS,
  agent correctly adapted its offset check to
  char semantics) plus independent probes
  passed. Scorecard: 373/379 projects.
- Research-only streaming audit (no product
  change): mapped from the function-calling
  guide's streaming section (fetched previous
  cycle) — streaming surfaces progress
  incrementally. Autobuild deliberately uses
  buffered bounded reads instead: every byte
  cap in the product (8KiB error bodies, 10MiB
  success bodies, 16KiB shell readbacks) is a
  safety invariant whose exact truncation
  accounting streaming would weaken. No
  evidenced gap. Dogfood cycle 379 recorded:
  event-ledger replay CLI from scratch (tools
  8, errors 0, tok 48860+11287, cached 33428)
  — PASS vs an independent integer-simulation
  oracle (150 random sequences, seq/overdraft
  rejections, interest flooring). Scorecard:
  374/380 projects.
- Strict boolean tool arguments: mapped from
  the frontier provider's latest-model guidance
  (frontier provider docs,
  fetched this cycle) — prefix edits and
  malformed inputs should fail closed, never
  silently coerce. arg_bool used starts_with,
  so a bare `truex` token read as true — for
  replace_all the dangerous direction (silent
  mass replace on garbage). It now requires
  the full token (bare or quoted "true",
  both forms models emit) terminated by a
  JSON delimiter; missing/garbage stays false
  (safe direction preserved). Test
  `arg_bool_rejects_true_prefix_garbage`.
  Suites 285 default / 311 http green (zero
  warnings); release http build ok; mock
  bench 0/2 documented. Dogfood cycle 380
  recorded: live MCP boolean probe (tools 6,
  errors 0, tok 34825+10791, cached 27948);
  agent script rerun green (3 PASS) plus
  independent probes passed. Scorecard:
  375/381 projects.
- Research-only transport audit (no product
  change): mapped from the frontier provider's Responses
  migration guide
  (frontier provider docs,
  fetched this cycle) — Responses is
  recommended for new projects, with reasoning
  carried via encrypted items and store:false
  for stateless ZDR flows. Autobuild's Chat
  Completions transport via OpenRouter is the
  live-probed path (hundreds of runs, reasoning
  budgets validated cycles 238-239/360) and
  the provider seam contains any future swap
  to http_chat alone; no evidenced win forces
  migration now. Dogfood cycle 381 recorded:
  countdown numbers solver from scratch (tools
  13, errors 0, tok 104347+27227, cached
  64984) — PASS vs an independent ast/Fraction
  validator plus brute-force completeness
  cross-check (60 random small cases agree on
  solvable/none). Scorecard: 376/382 projects.
- Research-only strict-arg audit extension (no
  product change): closing the cycles 378/380
  class — config numeric parsing already
  fails closed (unparseable keeps current,
  audited cycle 335), CLI --max-turns parses
  strictly, config booleans accept only the
  shared vocabulary with garbage reading as
  disabled, and quoted-number tool args stay
  rejected by arg_u64. No silent coercions
  remain in the audited surfaces. Dogfood
  cycle 382 recorded: zigzag varint codec CLI
  from scratch (tools 5, errors 0, tok
  28883+15778, cached 21816) — PASS vs an
  independent bit-loop oracle (anchors,
  200 random 64-bit sequences, overlong and
  truncated rejections). Scorecard: 377/383
  projects.
- Reads gain a limit parameter: completing the
  pagination-parity arc (grep 363, list 364)
  for the remaining enumerated surface.
  read_file already paged by offset at a fixed
  8192 chars; both agent and MCP paths now
  accept an optional limit via one shared
  helper (missing -> 8192, 0 -> 65536 hard
  max, clamped 1..=65536), the schema documents
  it, and the read cache key now includes the
  limit so differently-sized pages cannot
  alias. Tests: `read_effective_limit_clamps_to_hard_max`
  + `read_tool_honors_limit_argument`. Suites
  287 default / 313 http green (zero warnings);
  release http build ok; mock bench 0/2
  documented. (Research fetch this cycle:
  swebench.com/docs/ returned 404; leaderboard
  methodology from cycle 347 stands.)
  Dogfood cycle 383 recorded: live MCP read
  probe (tools 5, errors 0, tok 22309+9787,
  cached 14520); agent script rerun green
  (4 PASS) plus independent probes passed.
  Scorecard: 378/384 projects.
- Direct-read marker guides continuation:
  mapped from the Agents API observability
  guide (frontier provider docs,
  fetched this cycle) — recorded usage/truncation
  state should be inspectable and actionable.
  The direct read probe's truncation marker
  stated only the 16384-byte cap with no path
  forward; it now also names the continuation
  ("use read_file with offset to continue").
  No numeric offset is fabricated: the direct
  probe counts bytes while the tool pages by
  chars, and the two differ on multibyte text.
  Exact-cap files stay unmarked (probe-exact,
  existing tests preserved). Test
  `direct_read_truncation_guides_continuation`.
  Suites 288 default / 314 http green (zero
  warnings); release http build ok; mock
  bench 0/2 documented. Dogfood cycle 384
  recorded: live direct-read probe (tools 5,
  errors 0, tok 19718+3815, cached 16568);
  agent script rerun green (3 PASS) plus
  independent probes passed. Scorecard:
  379/385 projects.
- Research-only marker-completeness audit (no
  product change): mapped from the Agents API
  errors guide (frontier provider docs,
  fetched this cycle) — failures should be
  inspectable and recoverable from recorded
  state. Completing the quantified-elision
  sweep: the last unexamined marker, shell
  readback "[... N bytes omitted ...]",
  already states the exact omitted byte count
  (total minus kept head+tail), verified in
  code. Every cap/elision surface now states
  its size where it lands (cycles 293-384).
  Dogfood cycle 385 recorded: streaming top-k
  CLI from scratch (tools 8, errors 0, tok
  45479+11672, cached 38676) — PASS vs an
  independent binary-read Counter oracle
  (120 random files, tie expansion, 200k-line
  identity). Scorecard: 380/386 projects.
- Session traces are exportable: mapped from
  the Agents API tracing guide
  (frontier provider docs,
  fetched this cycle) — traces are inspectable
  per turn and exportable for other tools
  (paginated, permission-gated). The session
  transcript existed on disk but had no operator
  surface; `autobuild traces` now exports it as
  JSONL with the house bounds: blocked stores
  refuse by name, a 64MiB counting cap refuses
  over-large stores instead of partially
  exporting, missing stores export empty with
  success, and flag compatibility is strict
  like init (no run-only flags ride along).
  Tests: CLI parse/flag matrix +
  `traces_export_missing_store_succeeds_empty`
  + `traces_export_blocked_store_refuses`;
  --help parity guard extended. Suites 291
  default / 317 http green (zero warnings);
  release http build ok; mock bench 0/2
  documented. Dogfood cycle 386 recorded:
  live traces probe (tools 5, errors 0, tok
  22615+6478, cached 17336); agent script
  rerun green (4 PASS) plus independent
  probes passed. Scorecard: 381/387 projects.
- /traces slash command parity: the tracing
  guide (fetched previous cycle) lists
  inspect/export as first-class session
  surfaces; doctor already existed as both
  subcommand and slash command, traces only
  as a subcommand. /traces now exports in-
  session through the same shared
  SessionStore::export_lines helper (blocked
  and cap refusals named identically), the
  slash registry and /help grew the command
  under the cycle-345 parity guard, and the
  /help Try line gained the append example
  (cycle 375). Tests:
  `export_lines_empty_blocked_and_populated`,
  `slash_traces_exports_store`. Suites 293
  default / 319 http green (zero warnings);
  release http build ok; mock bench 0/2
  documented. Dogfood cycle 387 recorded:
  live /traces probe (tools 11, errors 0, tok
  73569+14519, cached 43248); agent script
  rerun green (4 PASS — agent caught and
  corrected a flaw in my check-4 spec: /TRACE
  is a typo that correctly suggests /traces)
  plus independent probes passed. Scorecard:
  382/388 projects.
- MCP tools/list rejects unknown cursors:
  mapped from the MCP pagination spec
  (modelcontextprotocol.io/specification/2025-06-18/server/utilities/pagination,
  fetched this cycle) — invalid cursors SHOULD
  error -32602. This server never issues
  cursors (single-page list of 7), yet silently
  ignored any presented cursor and returned
  page 1 again. Present non-null cursors now
  error -32602 "invalid cursor", detected with
  depth-aware params scoping so quoted/nested
  fakes cannot trigger it; absent/null cursors
  keep the normal flow. Test
  `tools_list_rejects_unknown_cursor`. README
  also gains the Session traces row deferred
  from cycle 386. Suites 294 default / 320
  http green (zero warnings); release http
  build ok; mock bench 0/2 documented. Dogfood
  cycle 388 recorded: live MCP cursor probe
  (tools 5, errors 0, tok 21616+7998, cached
  17464); agent script rerun green (4 PASS)
  plus independent probes passed. Scorecard:
  383/389 projects.
- MCP batch payloads refused, not ignored:
  mapped from the MCP resources spec
  (modelcontextprotocol.io/specification/2025-06-18/server/resources,
  fetched this cycle) — servers declare only
  capabilities they implement (resources stays
  undeclared and resources/list honestly
  answers -32601). Auditing the wire path found
  batch/array request lines silently ignored:
  extract_method finds no method, so no response
  ever comes and a waiting client hangs. Array
  payloads (first non-whitespace byte '[') now
  answer -32600 invalid request with id null,
  like the parse-error paths; the server stays
  unharmed for following requests. Test
  `batch_array_line_gets_invalid_request_error`.
  Suites 295 default / 321 http green (zero
  warnings); release http build ok; mock
  bench 0/2 documented. Dogfood cycle 389
  recorded: live MCP batch probe (tools 3,
  errors 0, tok 13289+5166, cached 10064);
  agent script rerun green (4 PASS) plus
  independent probes passed. Scorecard:
  384/390 projects.
- MCP malformed lines answered, not dropped:
  mapped from the Agents API errors guide
  (fetched previous cycle) — failures must be
  inspectable and recoverable, never silent.
  Extending cycle 389: non-JSON garbage and
  JSON scalars now answer -32700 parse error
  (id null); JSON objects without a method
  answer -32600 invalid request preserving the
  id; blank lines stay ignored (keep-alive
  newlines). Two pins of the old silent
  behavior updated (unit + integration test).
  Tests: `malformed_lines_get_parse_and_invalid_request_errors`.
  Suites 296 default / 322 http green (zero
  warnings); release http build ok; mock
  bench 0/2 documented. Dogfood cycle 390
  recorded: live malformed-line probe (tools
  6, errors 0, tok 32942+9326, cached 18988);
  agent script rerun green (4 PASS) plus
  independent probes passed. Scorecard:
  385/391 projects.
- Research-only prompts audit (no product
  change): mapped from the MCP prompts spec
  (modelcontextprotocol.io/specification/2025-06-18/server/prompts,
  fetched this cycle) — servers MUST declare
  the prompts capability to support it; ours
  stays undeclared and prompts/list honestly
  answers -32601, same posture as resources
  (cycle 389). No prompt surface exists to
  expose yet; declaring an empty capability
  would be decoration, not honesty. Dogfood
  cycle 391 recorded: Minesweeper deduction
  CLI from scratch (tools 12, errors 1, tok
  116894+45025, cached 95332) — PASS vs an
  independent set-fixpoint oracle plus
  ground-truth property checks on 200 random
  boards. Scorecard: 386/392 projects.
- Research-only completion audit (no product
  change): mapped from the MCP completion spec
  (modelcontextprotocol.io/specification/2025-06-18/server/utilities/completion,
  fetched this cycle) — completions MUST be
  declared to be supported, and the spec's own
  error table assigns -32601 to unsupported
  completion. Ours stays undeclared (no prompt
  or resource templates exist to complete
  against), completing the capability honesty
  arc: tools implemented, resources/prompts/
  completions honestly absent. Dogfood cycle
  392 recorded: Sudoku solver CLI from scratch
  (tools 6, errors 0, tok 40320+16626, cached
  25528) — PASS vs an independent MRV reference
  solver (classic/hardest puzzles, 40 random
  punched puzzles property-validated,
  consistent-but-unsolvable verified none).
  Scorecard: 387/393 projects.
- Research-only sampling audit (no product
  change): mapped from the MCP sampling spec
  (modelcontextprotocol.io/specification/2025-06-18/client/sampling,
  fetched this cycle) — sampling is a
  client-declared capability where servers
  request generations from clients. Autobuild
  is only an MCP server (never initiates
  sampling) and has no MCP client mode, so
  there is no surface to declare or implement;
  capability honesty arc complete (tools only).
  Dogfood cycle 393 recorded: Lights Out
  solver CLI from scratch (tools 5, errors 0,
  tok 33624+15940, cached 25912) — FAIL:
  GF(2) solver verdicts and press matrices
  all valid vs independent elimination +
  simulation (150 random boards), but
  missing-row diagnostics always report
  line-2 instead of the first missing physical
  line (spec: physical line numbering).
  Scorecard: 387/394 projects.
- Research-only roots audit (no product
  change): mapped from the MCP roots spec
  (modelcontextprotocol.io/specification/2025-06-18/client/roots,
  fetched this cycle) — roots are a
  client-declared capability defining filesystem
  boundaries a server may operate within.
  Autobuild is an MCP server whose tools already
  operate only inside its launch workspace jail
  and which never requests roots, so there is
  no roots surface to add. Dogfood cycle 394
  recorded: Lights Out solver retry (tools 5,
  errors 0, tok 29912+18228, cached 23736) —
  PASS vs an independent GF(2) oracle plus
  press simulation (200 random boards plus
  larger shapes), with exact missing-row line
  numbers on valid `00` rows. Checker
  correction, recorded honestly: the first
  external draft reused `.` board rows from
  other tasks even though this spec alphabet
  is `0`/`1`; with corrected fixtures the
  retry passes, and rechecking the cycle 393
  artifact with valid `00` rows shows it also
  reports line-3/line-4 correctly, so the
  cycle 393 FAIL diagnostic appears
  checker-caused. The append-only cycle 393
  record is left unchanged; this note is the
  correction trail. Suites 296 default / 322
  http green (zero warnings); release http
  build ok; mock bench 0/2 documented.
  Scorecard: 388/395 projects.
- Brand sweep restored to clean: mapped from
  the frontier function-calling guide and the
  building-effective-agents engineering post
  (both fetched this cycle) — explicit naming
  and transparent, tested interfaces matter.
  Auditing with the sweep itself found the
  product changelog still named an upstream
  vendor and tool in historical research
  citations, so the sweep failed on
  pre-existing copy (found while verifying
  cycle 394; that diff introduced none of the
  hits). Historical changelog citations now
  say frontier provider / frontier CLI and
  generic frontier-provider docs; honest
  attribution remains in the excluded docs and
  benchmark surfaces by design. The sweep
  returns SWEEP CLEAN again. Suites 296
  default / 322 http green (zero warnings);
  release http build ok; mock bench 0/2
  documented. Dogfood cycle 395 recorded:
  HTTP JSON API server from scratch (tools 9,
  errors 0, tok 75690+20601, cached 65032) —
  PASS vs live HTTP probes (CRUD/list,
  validation boundaries, invalid bodies with
  no state change); repeated leading slashes
  normalize to the health route (unspecified
  in the prompt, noted, not counted).
  Scorecard: 389/396 projects.
- Research-only lifecycle/logging audit (no
  product change): mapped from the MCP
  lifecycle spec
  (modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle)
  and logging utility
  (modelcontextprotocol.io/specification/2025-06-18/server/utilities/logging),
  both fetched this cycle — initialization is
  client-initiated, clients SHOULD NOT send
  non-ping requests before the initialize
  response, and servers MUST declare logging
  only if they emit log notifications.
  Autobuild never sends server-initiated
  requests or log notifications and does not
  declare logging, so `logging/setLevel`
  honestly answers method-not-found; there is
  no MUST-level gap to implement. Dogfood
  cycle 396 recorded: CSV aggregation CLI
  from scratch (tools 5, errors 0, tok
  38089+21177, cached 10680) — PASS vs an
  independent Decimal oracle (120 randomized
  tables matched exactly, avg half-up ties,
  quoted/Unicode groups, exact malformed
  line numbers). Suites 296 default / 322
  http green (zero warnings); release http
  build ok; mock bench 0/2 documented; sweep
  clean. Scorecard: 390/397 projects.
- Compaction preserves decisive middle lines:
  mapped from the effective-context-engineering
  guidance (anthropic.com/engineering/effective-context-engineering-for-ai-agents)
  and the lost-in-the-middle study
  (arXiv:2307.03172), both fetched this cycle —
  context is a finite attention budget; keep the
  smallest high-signal set, preserve critical
  details (architectural decisions, unresolved
  bugs) and discard redundant output; relevant
  information is best recalled at the beginning
  or end. Autobuild's head+tail compaction could
  elide the one decisive middle line (an
  unresolved error found mid-output) while
  keeping filler from both ends. It now also
  carries decisive middle lines (error / fail /
  panic / exception / unresolved / todo-class)
  within the same kept budget, still quantifying
  the exact elision. Test
  `compaction_preserves_decisive_middle_lines`.
  Suites 297 default / 323 http green (zero
  warnings); release http build ok; mock bench
  0/2 documented. Dogfood cycle 397 recorded:
  Markdown-to-HTML generator from scratch
  (tools 5, errors 0, tok 37609+31071, cached
  28856) — PASS vs an independent
  expected-output oracle (60 randomized
  documents byte-exact, link-scheme and
  malformed-line classes exact). Scorecard:
  391/398 projects.
- Verify failures name the decisive line:
  mapped from the frontier evaluation best
  practices (frontier provider docs,
  fetched this cycle) — define success
  criteria, score automatically, log and
  inspect individual outputs, and cover edge
  cases. Autobuild's verify gate automated the
  verdict, but its FAILED transcript entry and
  cached-failure signature used only the first
  output line, which is usually benign
  preamble (`running N tests`) while the
  failure sits later. Both now use the first
  decisive line through a shared
  `verify_outcome_line` helper (same predicate
  family as compaction, cycle 397), falling
  back to the first line when none exists.
  Test `verify_outcome_line_picks_decisive_failure_line`.
  Suites 298 default / 324 http green (zero
  warnings); release http build ok; mock bench
  0/2 documented. Dogfood cycle 398 recorded:
  multi-file bugfix in a synthetic repo
  (tools 20, errors 0, tok 93355+8503, cached
  57012) — PASS vs the public suite plus
  hidden probes (exact exception messages,
  parser grammar table, generator/Decimal
  statistics, CLI precision), tests untouched.
  Scorecard: 392/399 projects.
- Verify-failed lessons carry the failure text:
  mapped from Reflexion (arXiv:2303.11366) and
  MemGPT (arXiv:2310.08560), both fetched this
  cycle — agents improve by reflecting on task
  feedback stored in episodic memory, and
  memory tiers page bounded high-signal content
  into context. The cached verify-failure
  signature stored the decisive outcome line
  (cycle 398), but the `incomplete(verify_failed)`
  lesson bound it away and recorded only the
  command and exit code, so the next session
  learned that verification failed without
  learning what failed. The lesson detail now
  includes the outcome line (bounded) when
  present. Test
  `verify_failed_lesson_carries_decisive_outcome_line`.
  Suites 299 default / 325 http green (zero
  warnings); release http build ok; mock bench
  0/2 documented. Dogfood cycle 399 recorded:
  terminal diagnosis of a broken wordcount
  tool + wrapper (tools 10, errors 0, tok
  32431+4764, cached 21664) — PASS vs an
  independent README oracle (Unicode/CRLF/
  whitespace counting, exact errors, executable
  cwd-independent wrapper). Scorecard:
  393/400 projects.
- Missing-argument errors are actionable:
  mapped from the writing-effective-tools
  guidance (anthropic.com/engineering/writing-tools-for-agents)
  and the frontier tools guide (frontier
  provider docs), both fetched this cycle —
  return meaningful context, optimize token
  efficiency, and prompt-engineer error
  responses with specific, corrected examples
  rather than opaque errors. Scanning recent
  dogfood logs found the only tool error was a
  bare `missing arg: path`. Both dispatch
  surfaces (agent tools and MCP tools/call)
  now share a `missing_arg` helper naming the
  tool, its full required-arg list, and an
  example call shape, so the next call can be
  formed correctly in one step. Tests
  `missing_arg_errors_name_tool_requirements_and_example`
  (agent + MCP twins). Suites 301 default /
  327 http green (zero warnings); release http
  build ok; mock bench 0/2 documented. Dogfood
  cycle 400 recorded: README generated from
  existing package code (tools 10, errors 0,
  tok 36180+6282, cached 23328) — PASS vs an
  external checker (code unchanged, exact
  signatures/CLI documented, every fenced
  Python block executed, documented JSON
  equals live CLI output). Scorecard:
  394/401 projects.
- Stated hypothesis joins the visible plan:
  mapped from ReAct (arXiv:2210.03629) and
  Tree of Thoughts (arXiv:2305.10601), both
  fetched this cycle — interleaved reasoning
  traces help induce/track/update plans and
  handle exceptions, and deliberate choice
  among paths beats left-to-right drift. The
  system prompt already invited a one-sentence
  hypothesis beside each tool batch, but that
  text never reached the visible plan, which
  carried only mechanical tool/nudge steps.
  A reply carrying text with tool calls now
  adds a bounded `Plan:` first-line entry;
  content-free tool batches are unchanged.
  Test `stated_hypothesis_appears_in_visible_plan`.
  Suites 302 default / 328 http green (zero
  warnings); release http build ok; mock bench
  0/2 documented. Dogfood cycle 401 recorded:
  Rust todo CLI with JSON persistence (tools
  21, errors 0, tok 224535+32735, cached
  180356) — PASS vs its cargo suite plus
  black-box scenarios (id non-reuse,
  Unicode/quote/newline round-trips, corrupt
  data refusal, exact error classes).
  Scorecard: 395/402 projects.
- Official evaluator verdicts per test:
  mapped from SWE-bench (arXiv:2310.06770) and
  the SWE-bench leaderboards (swebench.com),
  both fetched this cycle — resolution is
  per-instance test verdicts (FAIL_TO_PASS all
  pass, PASS_TO_PASS preserved), reported as
  percent resolved. Our runner trusted suite
  exit codes alone, so an all-skipped or
  xfail FAIL_TO_PASS run (pytest exit 0) could
  false-resolve. Pytest eval now parses JUnit
  statuses (passed/failed/error/skipped per
  requested id) and the Django path parses
  verbose per-label verdicts; skipped, failed,
  errored, or missing tests block resolution,
  with records carrying f2p_all_passed /
  p2p_all_passed (exit code remains the
  fallback only when no parseable statuses
  exist). Tests: benchmarks/test_run_official.py
  (6 tests, RED first) plus a live pytest probe
  (rc=0 with 1 passed + 1 skipped correctly
  refused). Suites 302 default / 328 http
  green (zero warnings); mock bench 0/2
  documented. Dogfood cycle 402 recorded:
  cron next-run calculator from scratch
  (tools 7, errors 0, tok 65714+24713, cached
  41120) — PASS vs an independent brute-force
  minute-scan oracle (OR day semantics, leap
  years, exact invalid-field messages).
  Scorecard: 396/403 projects.
- Bench tasks can prove solvability up front:
  mapped from Terminal-Bench (tbench.ai and
  its GitHub README, fetched this cycle) —
  every task ships an instruction, a test
  script, and a reference oracle solution, with
  resolution reported with confidence
  intervals, cost, and tokens. Our local tasks
  had prompt + checker but no oracle, so an
  impossible checker would surface only as
  agent failures. `run_bench --verify-oracles`
  now runs each selected task's `oracle.py`
  in a scratch copy of its input and requires
  `check.py` to pass there before any agent
  runs (missing oracle refused by name;
  scratch always removed). Pilot oracles added
  for fix-average and add-slugify. Tests:
  benchmarks/test_run_bench.py (3 tests, RED
  first); live mock run prints both oracle OK
  lines before the documented 0/2. Rust suites
  unchanged: 302 default / 328 http green.
  Dogfood cycle 403 recorded: Python intervals
  package + CLI (tools 16, errors 0, tok
  121885+24036, cached 90316) — PASS vs an
  independent oracle (150 randomized tables,
  exact validation messages, CLI error classes;
  checker oracle corrected on zero-length
  intervals splitting gaps). Scorecard:
  397/404 projects.
- Every local bench task ships an oracle:
  mapped from the Harbor task format
  (harborframework.com/docs/task-format,
  fetched this cycle) — a task is an
  instruction, environment, and test script,
  with solution/ holding the reference solve
  and trials isolated/reproducible. Cycle
  403's `--verify-oracles` refused the seven
  tasks that still lacked `oracle.py`;
  csv-totals, duration-parser,
  multifile-bugfix, project-scaffold,
  readme-from-code, rust-bugfix, and
  terminal-fix-script now ship reference
  solutions. A full mock cohort with
  `--verify-oracles` prints all nine
  `oracle <task> OK` lines before the
  documented mock 0/9. Bench unit tests
  (9 total across both runners) green; Rust
  suites unchanged 302 default / 328 http.
  Dogfood cycle 404 recorded: JSON config
  validator package + CLI (tools 14, errors
  0, tok 87241+14819, cached 62844) — PASS vs
  hidden probes (exact error ordering,
  grammar boundaries, bool/non-finite settings
  values, CLI error classes; agent suite 63
  green). Scorecard: 398/405 projects.
- Resume surfaces name the next unchecked item:
  mapped from Harbor multi-step tasks
  (docs.harborframework.com/tasks/multi-step)
  and the effective long-running-agent harness
  guidance (anthropic.com/engineering/effective-harnesses-for-long-running-agents),
  both fetched this cycle — steps interleave
  verification and must continue across
  sessions; a coding agent starts by reading
  progress/feature state, choosing the
  highest-priority unfinished feature, and
  making incremental progress. Autobuild's
  resume plan and doctor/splash notes segments
  stated only the unchecked count. They now
  also name the first unchecked item (bounded
  and control-stripped in doctor) via a shared
  `first_unchecked_checklist_item` helper.
  Tests extended:
  `resume_plan_states_unchecked_count`,
  `doctor_notes_suffix_counts_unchecked_items`.
  Suites unchanged: 302 default / 328 http
  green (zero warnings); mock bench with
  --verify-oracles prints both oracle OK
  lines then documented 0/2. Dogfood cycle
  405 recorded: expense ledger CLI from
  scratch (tools 7, errors 0, tok
  61217+20108, cached 50976) — PASS vs hidden
  black-box scenarios (id non-reuse, exact
  cents totals, validation boundaries,
  corrupt-data refusal; trailing-dot amount
  form is grammar-ambiguous and not counted).
  Scorecard: 399/406 projects.
- Bench checker runs isolated from the
  workspace: mapped from the demystifying-evals
  guidance (anthropic.com/engineering/demystifying-evals-for-ai-agents)
  and Harbor's separate-verifier docs
  (docs.harborframework.com/tasks/separate-verifier),
  both fetched this cycle — graders must resist
  bypasses, and a separate verifier improves
  the security boundary from the agent. Our
  checker ran with the untrusted workspace
  first on PYTHONPATH, so an agent-created
  `csv.py` shadowed the real stdlib inside the
  grader (reproduced locally). Checkers now run
  under `python3 -I` with a bootstrap that
  appends the checker dir, then the workspace,
  AFTER the stdlib paths: agent modules stay
  importable, stdlib cannot be shadowed. Test
  `test_checker_stdlib_not_shadowed_by_workspace`;
  all nine oracles still pass isolated. Rust
  suites unchanged: 302 default / 328 http.
  Dogfood cycle 406 recorded: file organizer
  CLI from scratch (tools 6, errors 0, tok
  35395+18808, cached 27948) — PASS vs hidden
  scenarios (bucket rules, dry-run purity,
  collision preflight atomicity, symlink
  skipping; checker fixtures corrected twice).
  Scorecard: 400/407 projects.
- Pre-retrieval matching is term-bounded:
  mapped from BEIR (arXiv:2104.08663), fetched
  this cycle — lexical BM25 is a robust
  baseline, and lexical retrieval matches
  terms, not arbitrary substrings. Mention
  admission in `relevant_context` used raw
  substring containment, so prompt token
  `parser` matched `reparser` lines and
  `target_token` matched `target_token_extra`,
  letting substring-only lines consume the
  per-token candidate budget (the definition
  bonus was already boundary-aware). Occurrence
  now requires non-identifier boundaries on
  both sides (dots remain boundaries, so
  `mod.parser` and `parser.py` still match).
  Test `relevant_context_ignores_substring_only_mentions`.
  Suites 303 default / 329 http green (zero
  warnings); release http build ok; mock bench
  with oracles prints OK lines then 0/2.
  Dogfood cycle 407 recorded: JSON-lines log
  analyzer from scratch (tools 9, errors 0,
  tok 64085+11300, cached 48392) — PASS vs an
  independent oracle (60 randomized logs,
  slowest-tie rules, 16 malformed classes with
  exact line numbers; duplicate-key rejection
  stricter than spec, not counted).
  Scorecard: 401/408 projects.
- Pre-retrieval scoring is IDF-weighted:
  mapped from BEIR (arXiv:2104.08663, fetched
  last cycle) and BM25 ranking references
  (elastic.co/docs/solutions/search/ranking,
  fetched this cycle) — BM25 ranks by term
  frequency and inverse document frequency,
  so a token in one file is far more specific
  than a token in every file. Our weights were
  length/specialness only, letting a longer
  workspace-common token outrank a rarer
  precise one. Hits now collect per-token
  document frequencies over scanned files and
  score by weight x (ln(1 + (N-df+0.5)/(df+0.5)) + 1),
  with the definition bonus unscaled on top.
  Test `relevant_context_rare_token_outranks_common_token`.
  Suites 304 default / 330 http green (zero
  warnings); release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 408
  recorded: word-frequency CLI from scratch
  (tools 6, errors 0, tok 34743+12737, cached
  22328) — PASS vs an independent oracle
  (60 randomized texts as ordered JSON,
  apostrophe/digit tokenization, --top and
  error classes exact). Scorecard:
  402/409 projects.
- Retrieval saturates term frequency (BM25):
  mapped from the Okapi BM25 ranking function
  (en.wikipedia.org/wiki/Okapi_BM25, fetched
  this cycle) and the ranking references
  (elastic.co/docs/solutions/search/ranking,
  fetched this cycle) — score sums
  IDF x f(q,D)(k1+1) / (f(q,D) + k1(1-b+b|D|/avgdl))
  with k1 in [1.2, 2.0] and b=0.75 by default.
  Our hits counted each token once per line no
  matter how often it occurred. Hits now carry
  bounded-occurrence counts and line lengths,
  scored with that saturation/normalization
  (k1=1.2, b=0.75, pool-mean line length).
  Test `relevant_context_repeated_token_outranks_single`.
  Suites 305 default / 331 http green (zero
  warnings); release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 409
  recorded: BM25-style mini search CLI from
  scratch (tools 5, errors 0, tok
  28483+17630, cached 16184) — PASS vs an
  independent oracle (40 randomized corpora
  matched to 4dp, ties, ignored entry classes).
  Scorecard: 403/410 projects.
- Shell results carry their exit code: mapped
  from the writing-effective-tools guidance
  (anthropic.com/engineering/writing-tools-for-agents,
  fetched this cycle) — return meaningful,
  high-signal context and steer with clear
  outcome signals. Model-facing shell output
  deliberately hid the exit status, so a quiet
  failure (`false`, a failing grep) read as an
  empty success; on the MCP surface a nonzero
  command even returned isError=false. Shell
  output now ends with an `[exit N]` footer
  (signal/timeout forms stated), and MCP
  `autobuild_run` maps nonzero exits to
  isError=true with output preserved. Tests
  `shell_output_carries_exit_code` and
  `shell_nonzero_exit_is_tool_error_with_footer`
  (direct-run pin updated). Suites 307
  default / 333 http green (zero warnings);
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 410
  recorded: subprocess runner CLI from
  scratch (tools 5, errors 0, tok
  17212+4616, cached 9796) — PASS vs hidden
  probes (exit propagation, signal footer,
  binary passthrough, not-found 127).
  Scorecard: 404/411 projects.
- Direct shell runs report honest outcomes:
  mapped from the frontier agents/errors
  guidance (frontier provider docs, fetched
  this cycle) — inspect structured errors and
  check completed actions before retrying; a
  completed-looking response must not hide a
  failed operation. The direct `run` grammar
  summarized every outcome as "Command
  finished." and recorded no failure lesson,
  even on nonzero exits (the cycle-410
  footer's summary-level twin). It now uses
  the status-returning shell call:
  "Command finished." only on exit 0,
  otherwise "Command failed (exit N).",
  timed-out, or killed-by-signal — and such
  runs record a `direct_failed` lesson.
  Test extended in
  `direct_run_accepts_common_commands_but_not_sentences`.
  Suites unchanged: 307 default / 333 http
  green; mock bench with oracles OK then 0/2.
  Dogfood cycle 411 recorded: manifest task
  runner CLI from scratch (tools 8, errors 0,
  tok 45959+14329, cached 30880) — PASS vs
  hidden probes (stop vs keep-going side
  effects, exit propagation, signal footer,
  whole-manifest prevalidation).
  Scorecard: 405/412 projects.
- Tool schemas are closed objects: mapped
  from the structured-outputs guidance
  (frontier provider docs, fetched this
  cycle) — schema examples consistently
  declare `additionalProperties: false` so the
  object shape is the whole contract. All
  seven tool parameter schemas now close their
  objects the same way (the MCP input schemas
  derive from these definitions). Strict-mode
  enforcement is deliberately not enabled:
  optional parameters remain unrequired and
  the hand parser stays lenient, so this is
  contract clarity, not a behavior change.
  Test extended in
  `tool_definitions_document_boundaries`.
  Suites unchanged: 307 default / 333 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle
  412 recorded: mini JSON-schema validator
  from scratch (tools 6, errors 0, tok
  61644+26796, cached 36524) — PASS vs hidden
  probes (type short-circuit, bool/number
  distinctions, ordering, bounds, invalid
  schemas, CLI classes; agent suite 84 green).
  Scorecard: 406/413 projects.
- Unknown tool arguments are rejected, not
  ignored: mapped from the structured-outputs
  guidance (fetched last cycle) — closed
  schemas declare the whole contract. Closing
  the schemas (cycle 412) only half-enforced
  that: the hand parser silently ignored
  unknown keys, so a typo'd optional argument
  (`limt`) fell back to defaults with no
  signal, and the call executed anyway
  (reproduced in RED tests on both surfaces).
  A depth-aware top-level key scanner plus
  per-tool allowlists now reject unknown keys
  before execution (grep's deliberate
  needle/query aliases retained agent-side),
  on both the agent and MCP dispatch paths.
  Tests `unknown_argument_is_rejected_not_ignored`
  + MCP twin (quoted-fake routing pin updated
  to the new contract). Suites 309 default /
  335 http green (zero warnings); release http
  build ok; mock bench with oracles OK then
  0/2. Dogfood cycle 413 recorded:
  strict-flag deploy CLI from scratch (tools
  6, errors 0, tok 42146+19154, cached 32684)
  — PASS vs hidden probes (flag-order/= forms,
  '--' terminator, exact error classes and
  boundaries; agent suite 70 green).
  Scorecard: 407/414 projects.
- Invalid optional numerics error, not default:
  mapped from JSON Schema basics
  (json-schema.org/understanding-json-schema/basics,
  fetched this cycle) — a declared integer
  type means non-integer values are simply not
  compliant. Present-but-invalid `limit` /
  `offset` values (floats, quoted strings,
  negatives) were indistinguishable from absent
  in `arg_u64`'s Option and silently fell back
  to defaults (a float paging offset re-read
  from the start). A presence-aware
  `invalid_u64_arg` helper (using the cycle-413
  top-level key scanner) now errors by name
  with an example, wired into list/read/grep
  paging arguments on both surfaces. Tests
  `invalid_optional_numeric_arg_is_error_not_default`
  + MCP twin. Suites 311 default / 337 http
  green (zero warnings); release http build
  ok; mock bench with oracles OK then 0/2.
  Dogfood cycle 414 recorded: character-paging
  CLI from scratch (tools 8, errors 0, tok
  51422+15812, cached 42912) — PASS vs a hidden
  oracle (paging boundaries/markers, Unicode
  offsets, every invalid numeric form exact).
  Scorecard: 408/415 projects.
- Invalid boolean arguments error, not false:
  mapped from JSON Schema type keywords
  (json-schema.org/understanding-json-schema/reference/type,
  fetched this cycle) — boolean is its own
  type, distinct from numbers and strings.
  A present-but-malformed `replace_all`
  ("yes", 1, truex) silently read as false,
  so edits failed on multiple matches for the
  wrong reason. `arg_bool` is refactored
  around a `bool_token` probe, and a
  presence-aware `invalid_bool_arg` helper
  errors by name with an example on both the
  agent and MCP edit paths. Tests
  `invalid_bool_arg_is_error_not_false` + MCP
  twin. Suites 313 default / 339 http green
  (zero warnings); release http build ok;
  mock bench with oracles OK then 0/2.
  Dogfood cycle 415 recorded: feature-flag
  CLI from scratch (tools 5, errors 0, tok
  34024+13395, cached 26040) — PASS vs hidden
  probes (strict true/false only, key
  boundaries, corrupt-state refusal with file
  untouched; agent suite 34 green).
  Scorecard: 409/416 projects.
- Wrong-type string arguments are invalid, not
  missing-or-empty: mapped from the JSON
  Schema string reference
  (json-schema.org/understanding-json-schema/reference/string,
  fetched this cycle) — data 42 is simply not
  compliant with type string. Present-but-
  non-string values were misreported as
  missing (`path: 123`) or, worse, silently
  defaulted: numeric `content` wrote an empty
  file and numeric `replace` deleted matched
  text. Presence-aware `typed_string_arg` /
  `required_string_arg` helpers now distinguish
  absent (missing-arg error) from present-but-
  wrong-type (invalid-arg error with example),
  wired into path/content/find/replace/command
  on both surfaces (grep's alias chain is
  agent-side only and unchanged). Tests
  `wrong_type_string_arg_is_invalid_not_missing_or_empty`
  + MCP twin. Suites 315 default / 341 http
  green (zero warnings); release http build
  ok; mock bench with oracles OK then 0/2.
  Dogfood cycle 416 recorded: typed config
  CLI from scratch (tools 8, errors 0, tok
  56659+17308, cached 46740) — PASS vs hidden
  probes (per-type strictness with state
  unchanged, canonicalization, corrupt-state
  refusal; agent suite 32 green).
  Scorecard: 410/417 projects.
- Grep alias arguments are type-checked:
  mapped from the JSON Schema object reference
  (json-schema.org/understanding-json-schema/reference/object,
  fetched this cycle) — a property present
  with the wrong type is invalid, and missing
  required properties are a distinct failure.
  Cycle 416 deliberately left the agent grep
  alias chain (pattern/needle/query) on the
  old fallback: a wrong-type alias value fell
  through to a misleading missing-arg error,
  or silently searched for a later alias. The
  first present alias is now type-checked via
  the typed-string helper; none present keeps
  the missing-arg error. Test
  `wrong_type_grep_alias_is_invalid_not_missing`.
  Suites 316 default / 342 http green (zero
  warnings); release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 417
  recorded: recursive text-search CLI from
  scratch (tools 9, errors 0, tok
  60415+23046, cached 43424) — FAIL recorded:
  all search behavior matched hidden probes,
  but directory errors print with an added
  `error:` prefix where the spec quoted the
  bare `invalid value: <dir>` message.
  Scorecard: 410/418 projects.
- Billing 429s fail fast, never retry: mapped
  from the frontier error-codes guide
  (frontier provider docs, fetched this
  cycle) — credit-balance, spend-limit, and
  usage-limit 429s carry distinct codes, and
  retrying billing/spend/quota errors will
  not restore access. Our retry loop retried
  every 429, burning 2s+8s of backoff on
  responses that could never succeed. The
  bounded error body is now inspected for
  those codes (or insufficient_quota type)
  and fails fast; rate-limit 429s keep their
  Retry-After backoff. Test
  `billing_429_fails_fast_without_retrying`
  (loopback server: exactly 1 request, was 3
  attempts over 10s). Suites 316 default /
  343 http green (zero warnings); release
  http build ok; mock bench with oracles OK
  then 0/2. Dogfood cycle 418 recorded:
  retry-classifier CLI from scratch (tools
  6, errors 0, tok 41057+10860, cached
  33324) — PASS vs a hidden oracle (every
  status class, all six billing codes,
  Retry-After capping; one checker fixture
  collision corrected). Scorecard:
  411/419 projects.
- Insufficient-credits 402 fails fast: mapped
  from OpenRouter's error documentation
  (openrouter.ai/docs/api-reference/errors,
  fetched this cycle) — errors carry a numeric
  code with HTTP status equal to it, 402 means
  insufficient credits, and a 402 with a
  Retry-After header is the transient
  in-flight-budget case that should wait and
  retry explicitly. Our default endpoint is
  OpenRouter-shaped, but retry_delay_ms fell
  through to the transient arm for 402,
  retrying credits-exhausted responses twice.
  402 now fails fast unless Retry-After is
  present (then the capped header delay, like
  429). Test extended in
  `retry_policy_fails_fast_on_deterministic_and_backs_off_on_429`.
  Suites unchanged: 316 default / 343 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 419
  recorded: attempt-aware retry-policy CLI
  from scratch (tools 7, errors 0, tok
  51565+12278, cached 43424) — PASS vs a hidden
  oracle (402 header matrix, billing codes,
  attempt boundaries; agent suite 47 green).
  Scorecard: 412/420 projects.
- 200-with-error-body replies surface as
  errors: mapped from OpenRouter's limits and
  errors documentation
  (openrouter.ai/docs/api_reference/limits.md
  and .../errors, fetched this and last cycle)
  — provider errors during generation arrive
  inside a 200 body, either top-level or at
  choices[0].error with partial content, and
  clients must check the body for an error
  field rather than relying on status alone.
  Our parser checked only the top level (and
  treated a null error as failure), returned
  partial content as success on choice-level
  errors, and fabricated an empty reply when
  choices were missing. It now fails on any
  non-null error at either level, errors on
  missing/empty choices, and ignores null
  error fields. Test extended in
  `parse_chat_response_handles_valid_invalid_and_error_bodies`.
  Suites unchanged: 316 default / 343 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 420
  recorded: saved-response inspector CLI
  from scratch (tools 7, errors 0, tok
  49124+9750, cached 39840) — PASS vs hidden
  probes (exact-byte output, error precedence,
  fallbacks; agent suite 54 green).
  Scorecard: 413/421 projects.
- Embedded 200 errors classify by their code:
  mapped from MDN's Retry-After reference
  (developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Retry-After,
  fetched this cycle) — the header says how
  long to wait before a follow-up request on
  429/503 responses. Cycle 420 made 200-body
  errors surface, but the retry loop still
  treated every 200 parse failure as generic
  transient, retrying embedded deterministic
  and billing codes (and ignoring any
  Retry-After on the 200). The embedded
  numeric/string code is now extracted (top
  level or choice level; billing-code checks
  cover both levels) and routed through the
  same retry_delay_ms policy as HTTP statuses,
  honoring a 200's Retry-After header. Test
  `embedded_billing_error_in_200_fails_fast_without_retrying`
  (loopback 200 with numeric 402: exactly 1
  request, was 3). Suites 316 default / 344
  http green (zero warnings; one transient
  timing failure on first full run, twice
  green on rerun); release http build ok;
  mock bench with oracles OK then 0/2.
  Dogfood cycle 421 recorded: Retry-After
  parser CLI from scratch (tools 7, errors
  0, tok 50459+16863, cached 42272) — PASS vs
  a hidden oracle (fractional ceil exactness
  incl a 2^53+1 trap, HTTP-date anchors,
  malformed shapes). Scorecard:
  414/422 projects.
- Fail-fast guard tests hardened against
  wall-clock flakes: mapped from Software
  Engineering at Google's testing chapter
  (abseil.io/resources/swe-book/html/ch11.html,
  fetched this cycle) — flakes come from
  nondeterminism (clock, scheduling, network
  latency), rerunning only delays the root
  cause, and repeated flakes destroy trust in
  the suite. The cycle-421 transient failure
  was not reproduced in three full http runs
  plus a 64-thread stress run, but the
  pattern is clear: eleven provider guard
  tests asserted elapsed < 2s, a bound the
  named-error assertions already pin more
  precisely. Bounds raised to 10s across those
  assertions (still far under any ureq
  timeout/backoff progression), with the
  reasoning recorded at the first site.
  Suites unchanged: 316 default / 344 http
  green across repeated runs; mock bench with
  oracles OK then 0/2. Dogfood cycle 422
  recorded: flake-detecting test runner from
  scratch (tools 5, errors 0, tok
  21814+5992, cached 17720) — PASS vs hidden
  probes (stable-pass/fail/flaky verdicts and
  exit codes, not-found 127, runs boundaries;
  agent suite 11 green). Scorecard:
  415/423 projects.
- FIFO refusal tests assert state, not clock:
  mapped from the unit-testing guidance
  (abseil.io/resources/swe-book/html/ch12.html,
  fetched this cycle) — test behavior through
  the public contract, prefer state assertions
  over interaction/timing checks, and keep
  tests deterministic. Cycle 422 loosened
  eleven 2s guard bounds; the remaining tight
  bounds were two live-FIFO refusal tests
  asserting elapsed < 1500ms, where the real
  pin is the error kind (a blocking-open
  regression returns Ok or a different error,
  and the writer's 3s hold keeps any such
  regression slow enough to notice in-suite).
  Those elapsed assertions are removed.
  Suites unchanged: 316 default / 344 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 423
  recorded: FIFO-safe paging reader from
  scratch (tools 7, errors 0, tok
  44902+15585, cached 36012) — PASS vs hidden
  probes (live FIFO refused under a subprocess
  timeout bound, symlink/directory refusal,
  paging/marker exactness; agent suite 40
  green). Scorecard: 416/424 projects.
- Remaining redundant elapsed assertions
  removed: mapped from Rust's Instant
  documentation (doc.rust-lang.org/std/time/struct.Instant.html,
  fetched this cycle) — instants are not
  guaranteed steady, ticks may dilate, so
  wall-clock bounds are inherently approximate
  pins. Two heuristic bounds remained after
  cycles 422-423: a 500ms retrieval-saturation
  bound (now pinned by the quantified
  saturation marker, which only appears on an
  actual early stop) and a 10s bounded-read
  bound (now pinned by the too-large error
  after cap+1 bytes). Promptness-specific
  bounds (the 15s drip-feed readback guard,
  shell timeout tests) are retained where
  elapsed time is the behavior under test.
  Suites unchanged: 316 default / 344 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 424
  recorded: extractive summarizer CLI from
  scratch (tools 6, errors 0, tok
  45714+27706, cached 36780) — PASS vs a
  hidden Fraction-exact oracle (40 randomized
  texts matched, tie-breaking, tokenless
  sentences; agent suite 32 green).
  Scorecard: 417/425 projects.
- Cached-token accounting covers alternate
  provider shapes: mapped from the prompt
  caching guidance (frontier provider docs,
  fetched this cycle) — cached usage is
  reported as usage.input_tokens_details.cached_tokens
  on the Responses shape, one of several
  provider spellings for the same quantity.
  Our extraction chain knew three spellings;
  DeepSeek-style `prompt_cache_hit_tokens`
  and Responses-style `input_tokens_details.cached_tokens`
  silently accounted as zero cached tokens.
  Both are now in the chain (existing
  spellings keep precedence). Test extended in
  `parse_chat_response_usage_accepts_string_and_float_encodings`.
  Suites unchanged: 316 default / 344 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 425
  recorded: token-usage aggregator CLI from
  scratch (tools 10, errors 0, tok
  87565+20557, cached 60040) — PASS vs a
  hidden oracle (alias precedence incl
  zero-wins/null fall-through, cost rounding,
  malformed classes; agent suite 34 green).
  Scorecard: 418/426 projects.
- Prompt/completion accounting covers alternate
  spellings: mapped from the Ollama API docs
  (raw.githubusercontent.com/ollama/ollama/main/docs/api.md,
  fetched this cycle) — final responses carry
  prompt_eval_count and eval_count, and
  prompt_eval_cached_count for cache reads,
  while Responses-style bodies use
  input_tokens/output_tokens. Our parser read
  only prompt_tokens/completion_tokens, so
  those shapes accounted as zero tokens.
  Fallbacks now chain canonical -> input/output
  -> eval counts (canonical keys keep
  precedence), and prompt_eval_cached_count
  joins the cached chain. Test extended in
  `parse_chat_response_usage_accepts_string_and_float_encodings`.
  Suites unchanged: 316 default / 344 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 426
  recorded: token-cost estimator CLI from
  scratch (tools 6, errors 0, tok
  49550+20305, cached 30648) — PASS vs a
  hidden Decimal oracle (cached-split pricing,
  half-up ties, flag/error classes; agent
  suite 55 green). Scorecard:
  419/427 projects.
- Per-task bench limits: mapped from Harbor
  task configuration docs
  (docs.harborframework.com/tasks/configuration,
  fetched this cycle) — tasks declare their
  own agent and verifier timeouts
  (timeout_sec under [agent]/[verifier]).
  Our runner had only global flags, so a
  long compile-heavy task shared the 600s
  default with trivial ones. `run_bench` now
  reads an optional per-task `limits.json`
  (timeout_sec / checker_timeout_sec /
  max_turns), validates it fail-fast by name
  (64KiB cap, int-in-range, unknown keys
  refused) before any agent runs, applies it
  to that task's agent/checker/turn budget,
  and records the effective values per
  result. Pilot `limits.json` ships for
  rust-bugfix (900s, 20 turns). Tests:
  TaskLimitsTests (4) in test_run_bench.py,
  bench suites 14 green; mock bench records
  default 600/10/660 and pilot 900/20/660.
  Rust suites unchanged: 316 default / 344
  http green. Dogfood cycle 427 recorded:
  timezone converter CLI from scratch
  (tools 8, errors 0, tok 59447+15533,
  cached 42656) — PASS vs a hidden zoneinfo
  oracle (fold=0 DST gap/ambiguity both
  hemispheres; agent suite 29 green).
  Scorecard: 420/428 projects.
- Reasoning-token accounting: mapped from the
  frontier provider reasoning guide (fetched
  this cycle) — reasoning models spend
  reasoning tokens billed as output, reported
  exactly in the usage details
  (output_tokens_details.reasoning_tokens on
  the Responses shape). Our parser discarded
  that subset, so where the completion budget
  went (385/386-era exhaustion diagnoses
  included) was invisible. Details objects
  now parse into `AssistantReply.reasoning_tokens`
  with saturating accumulation through the
  length-retry spent tuple and the agent loop
  (saturation test extended); the perf line
  appends `reasoning N` only when nonzero,
  preserving the established shape otherwise,
  and `run_bench` captures it per result.
  Test extended RED->GREEN in
  `parse_chat_response_usage_accepts_string_and_float_encodings`.
  Suites unchanged: 316 default / 344 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 428
  recorded: HTTP JSON notes API from scratch
  (tools 10, errors 0, tok 81820+16890,
  cached 59912, reasoning 8898 in the live
  perf line) — PASS vs a hidden HTTP oracle
  (CRUD, error classes, concurrency; agent
  suite 31 green). Scorecard:
  421/429 projects.
- Direct-grammar mutations run the verify
  gate: mapped from the verify-gate contract
  (evaluator-optimizer loop; our own --help
  promises "run after changes; finish only if
  it passes"). The gate existed only inside
  the model loop, so direct edit/write/append
  and `run` commands returned success with
  the verify command never executed. Direct
  successes now run the same gate with the
  same consent rule (allow_shell or a
  CLI/env-trusted command): pass is noted in
  the summary, failure is marked
  `Verify failed (exit ..)` with the decisive
  line and recorded as a direct_failed lesson
  carrying the verdict line, and no consent
  is labelled NOT RUN. Read-only direct
  commands never arm it. Test
  `direct_mutations_run_verify_gate` RED->GREEN.
  Suites: 317 default / 345 http green, zero
  warnings; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 429
  recorded: static-site generator from
  scratch (tools 7, errors 0, tok
  52837+18165, cached 35500, reasoning 11975)
  — PASS vs a hidden renderer (byte-identical
  pages; agent suite 23 green). Scorecard:
  422/430 projects.
- Deep compaction resurfaces recent reads:
  mapped from context-engineering guidance
  (provider engineering post on effective
  context engineering, fetched this cycle) —
  after compaction the agent should continue
  with the summary plus its most recently
  accessed files, and clearing old tool
  results is the safest light-touch lever.
  Our deep compaction dropped middle read
  results outright and aggressive truncation
  capped retained ones at 160 chars, so just-
  inspected files vanished from context. The
  last five successful read_file results are
  now collected before dropping and
  resurfaced in one bounded survivor system
  message (1,200-char head+tail each via the
  quantified clipper); a previous survivor is
  replaced rather than stacked, and the
  junction dropped-count stays exact after
  replacement. Test
  `deep_compaction_resurfaces_recent_reads`
  RED->GREEN (two existing length pins updated
  for the added survivor message). Suites:
  318 default / 346 http green; release http
  build ok; mock bench with oracles OK then
  0/2. Dogfood cycle 430 recorded: multi-file
  ledger bugfix (tools 8, errors 0, tok
  30053+5863, cached 13368) — PASS vs a hidden
  Decimal oracle (half-up rounding anchors,
  strict dates, stable chronological balance;
  pre-fix failures reproduced first).
  Scorecard: 423/431 projects.
- Official records carry bounded patch text:
  mapped from the frontier benchmark
  evaluation guide (fetched this cycle) —
  the upstream harness keeps a patch.diff
  per instance so verdicts can be reproduced
  and regraded. Our records stored only
  patch_bytes; the patch text lived in the
  work dir and vanished under --prune-work,
  making a recorded verdict unreproducible.
  Records now store bounded_patch output:
  key-redacted patch text capped at 256KiB
  (UTF-8-boundary-safe cut) plus a
  patch_truncated flag, alongside the
  existing byte count. Tests: 5 new
  BoundedPatchTests (small/empty/oversize/
  multibyte-boundary/redaction) RED->GREEN;
  bench suites 19 green. Rust suites
  unchanged: 318 default / 346 http green;
  mock bench with oracles OK then 0/2.
  Dogfood cycle 431 recorded: terminal
  diagnosis of a broken batch job (tools 12,
  errors 0, tok 47058+10430, cached 22780) —
  PASS vs a hidden oracle (cwd-independent
  run.sh, quoted CSV amounts, exact-cent
  rounding; agent suite 8 green; one checker
  launch bug corrected first). Scorecard:
  424/432 projects.
- Shell readback excerpts decisive middle
  lines: mapped from code-execution/MCP
  efficiency guidance (provider engineering
  post on code execution with MCP, fetched
  this cycle) — intermediate tool results
  should be filtered before they reach the
  model, because every token costs attention.
  Our shell readback kept 16KiB head + 16KiB
  tail and elided everything between, so a
  failure line buried mid-stream (pytest
  FAILURES sections, compiler errors) vanished.
  The readback now scans a bounded 1MiB
  window at the start of the omitted region
  through the shared decisive-line segmenter
  (now pub(crate)) and excerpts up to ~2K
  chars of decisive lines between head and
  tail, with the omitted-bytes count
  subtracting the excerpt. Test
  `shell_readback_excerpts_decisive_middle_lines`
  RED->GREEN. Suites: 319 default / 347 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 432
  recorded: README generated from code
  (tools 9, errors 0, tok 38873+8642, cached
  14764) — PASS vs a hidden checker (exact
  signatures, flags, edge cases; agent suite
  9 green; three checker-side bugs corrected
  openly first). Scorecard: 425/433 projects.
- Lessons injection collapses duplicate
  reflections: mapped from Reflexion
  (arXiv:2303.11366, fetched this cycle) —
  agents maintain reflective text in an
  episodic buffer to improve later trials.
  Identical failures repeated every run
  appended kind+task+detail lines differing
  only by timestamp, flooding the bounded
  6,000-char excerpt with copies and crowding
  out diverse reflections. Injection now
  folds duplicates to the first occurrence
  with an honest (×N) count on both excerpt
  paths; the file stays append-only, and
  duplicate-free text passes through
  byte-identical (NOTES.md excerpt char
  counts preserved — an early version's
  lines() join broke three doctor/splash
  tests and was fixed with the passthrough).
  Test `lessons_excerpt_collapses_duplicate_reflections`
  RED->GREEN. Suites: 320 default / 348 http
  green (one transient http failure observed
  once, not reproduced in two reruns); release
  http build ok; mock bench with oracles OK
  then 0/2. Dogfood cycle 433 recorded: JSONL
  log analyzer CLI from scratch (tools 8,
  errors 0, tok 84833+66158, cached 54164) —
  PASS vs a hidden oracle (randomized logs and
  filter combos matched exactly; agent suite
  101 green; two checker-side bugs corrected
  openly first). Scorecard: 426/434 projects.
- Oracle verification honors per-task
  limits: mapped from ReAct (arXiv:2210.03629,
  fetched this cycle) — reasoning traces help
  handle exceptions; the evaluator-side
  exception was startup refusal. Cycle 427
  wired limits.json into agent/checker runs
  but verify_oracle's reference-solution run
  kept a fixed 120s timeout, so a compile-
  heavy task granted 900s could still false-
  refuse the cohort before any agent ran.
  The oracle run now uses the task's
  timeout_sec (caller timeout only as
  fallback), and the oracle-checker timeout
  message names its seconds like every other
  timeout refusal. Tests: 3 new
  VerifyOracleTests RED->GREEN (limit caps,
  limit extends past caller default, message
  contents); bench suites 22 green. Rust
  suites unchanged: 320 default / 348 http
  green; mock bench with oracles (incl.
  rust-bugfix under its 900s pilot limit) OK
  then 0/3. Dogfood cycle 434 recorded:
  file-sync planner CLI from scratch (tools
  7, errors 0, tok 43976+29484, cached 25772)
  — PASS vs a hidden oracle (15 randomized
  tree pairs; agent suite 23 green; one bogus
  checker assertion corrected openly).
  Scorecard: 427/435 projects.
- Grep zero-hit regex hint: mapped from
  function-calling best practices (frontier
  function-calling guide, fetched this cycle)
  — clear descriptions, examples/edge cases
  that rectify recurring failures, and least
  astonishment. Our grep description already
  says literal-not-regex, but a regex-shaped
  pattern ("foo|bar", "^ERROR") with zero
  literal hits returned a bare no-matches,
  inviting the false conclusion that the text
  is absent. Zero-hit regex-shaped queries now
  carry an actionable [hint:] marker naming
  the literal contract and the run_shell
  grep -E remedy; any literal hit suppresses
  it exactly, plain absent needles never get
  it, and real_hit_count excludes it. Test
  `grep_regex_shaped_zero_hits_gets_hint`
  RED->GREEN. Suites: 321 default / 349 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 435
  recorded: cron next-fire calculator from
  scratch (tools 8, errors 0, tok
  69374+17389, cached 54688) — PASS vs a
  brute-force minute oracle (dom/dow OR
  semantics, leap days, randomized
  expressions; agent suite 93 green).
  Scorecard: 428/436 projects.
- read_file refuses binary content: mapped
  from agent-interface guidance (provider
  engineering post on building effective
  agents, fetched this cycle; Appendix 2 —
  poka-yoke tools, obvious usage, invest in
  the agent-computer interface like the HCI).
  Reading a binary file returned lossy
  replacement-char garble for the model to
  reason over: wasted tokens inviting
  hallucination. read_file_probe now refuses
  NUL-in-window content (the same heuristic
  grep skips on) with an actionable message
  naming the run_shell remedy; invalid UTF-8
  without NULs stays lossy text exactly as
  before. Test
  `read_file_refuses_binary_content_actionably`
  RED->GREEN. Suites: 322 default / 350 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 436
  recorded: SQLite task tracker CLI from
  scratch (tools 9, errors 0, tok
  100056+26593, cached 72712) — PASS vs a
  hidden sequence oracle (ordering/stats/
  idempotence across processes; agent suite
  32 green; one checker expectation corrected
  openly). Scorecard: 429/437 projects.
- Trial-1 headline discloses infra-fails:
  mapped from evaluation best practices
  (frontier evals guide, fetched this cycle)
  — log everything, automate scoring, and
  don't let a metric hide what it counts.
  docs/OFFICIAL.md already disclosed setup
  infra-fails per cohort in prose, but the
  generated trial-1 headline in comparison.md
  silently folded them into the denominator.
  compare.py now extracts trial1_by_agent
  (last-record-wins dedupe, repeat trials
  excluded) counting deduped infra_fail per
  agent, and annotates the headline lines
  ("[3 setup infra-fail(s) included in the
  denominator; never graded]" for both agents
  on current data). Denominators, rates and
  Wilson CIs are unchanged — disclosure only,
  no methodology change. Tests: 4 new
  test_compare tests RED->GREEN; bench suites
  26 green; regenerated comparison.md diff is
  exactly the two headline lines. Rust suites
  unchanged: 322 default / 350 http green;
  mock bench with oracles OK then 0/2.
  Dogfood cycle 437 recorded: Rust CLI todo
  app from scratch (tools 9, errors 0, tok
  69369+25643, cached 44692) — PASS vs a
  hidden checker (seeded-store escapes,
  malformed shapes, id non-reuse; cargo test
  24 green). Scorecard: 430/438 projects.
- Direct exploratory runs don't arm verify:
  mapped from deterministic-check guidance
  (provider harness best-practices page,
  fetched this cycle) — a check the harness
  enforces should fire on changes, and the
  loop already distinguishes exploration
  from mutation (cycle 296). The direct
  grammar path added in cycle 429 armed the
  gate on ANY successful `run`, so
  `run cat a.txt` executed (and could fail)
  verify despite changing nothing. Direct
  runs now classify with the same
  is_exploratory_shell predicate: exploratory
  commands never arm, substantive runs still
  do. Test `direct_exploratory_run_does_not_arm_verify`
  RED->GREEN. Suites: 323 default / 351 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 438
  recorded: JSON structural diff CLI from
  scratch (tools 5, errors 0, tok
  39761+19878, cached 27320) — PASS vs a
  hidden recursive-differ oracle (cap counts,
  type categories, randomized pairs; two
  checker harness bugs corrected openly).
  Scorecard: 431/439 projects.
- Aggressive compaction resurfaces truncated
  recent reads: mapped from prefix-change
  guidance (frontier keep-prefix-unchanged
  guide, fetched this cycle) — custom
  compaction should place compacted material
  at the END of context, and reasoning items
  after a prefix change may be dropped.
  Cycle 430 resurfaced reads only on the
  deep-drop path; standalone aggressive
  compaction (the <=8-message and tail<=task
  deep paths funnel here) truncated every
  tool result over 160 chars with no survivor,
  losing just-read files. It now collects
  the last five read_file results over the
  truncation threshold before cutting and
  appends one shared bounded survivor at the
  end — guarded to never stack on repeat
  calls and never downgrade the deep path's
  fresher survivor. Test
  `aggressive_compaction_resurfaces_truncated_reads`
  RED->GREEN (one length pin updated). Suites:
  324 default / 352 http green; release http
  build ok; mock bench with oracles OK then
  0/2. Dogfood cycle 439 recorded: mini
  template engine CLI from scratch (tools 9,
  errors 0, tok 71898+24571, cached 45344) —
  PASS vs a hidden renderer oracle (truthiness
  table, nested loops/shadowing, malformed
  classes; agent suite 84 green). Scorecard:
  432/440 projects.
- Per-instance official eval timeout: mapped
  from Harbor task configuration (docs fetched
  this cycle) — verifier.timeout_sec is
  per-task (default 600) because suites vary
  wildly in runtime. Our official runner had
  only the global --eval-timeout (900s), so a
  heavy Django label set could false-timeout
  mid-verdict. Instances may now declare
  eval_timeout_sec, validated at load (exact
  int 1..86400, bool rejected, named refusal)
  and applied to both F2P and P2P-sample runs,
  recorded per result as eval_timeout_sec;
  absent means the global default, unchanged.
  Tests: 4 new InstanceEvalTimeoutTests
  RED->GREEN; bench suites 30 green. Rust
  suites unchanged: 324 default / 352 http
  green; mock bench with oracles OK then 0/2.
  Dogfood cycle 440 recorded: geohash
  encoder/decoder CLI from scratch (tools 8,
  errors 0, tok 46481+22287, cached 37036) —
  PASS vs an exact-rational oracle (120
  randomized coordinates; agent suite 22
  green; one checker miscount corrected
  openly). Scorecard: 433/441 projects.
- run_shell gains optional jailed cwd:
  mapped from tool-use guidance (provider
  tool-use overview, fetched this cycle) —
  client tools run in our application, so
  the harness owns making each call obvious
  and hard to misuse. Subdirectory work (per-
  crate cargo test) previously required
  `cd sub && cmd` string prefixes — the
  classic relative-path mistake class that
  fails far from its cause. run_shell now
  takes an optional cwd: a workspace-relative
  subdirectory resolved through the sandbox
  jail and validated as an existing directory
  before spawn (escapes, missing dirs, and
  files refused by name); typed and
  allowlisted on the agent and MCP surfaces,
  documented in the schema, default root
  unchanged. Tests
  `run_shell_in_validates_cwd_inside_workspace`
  + `run_shell_honors_cwd_argument` RED->GREEN.
  Suites: 326 default / 354 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 441
  recorded: Morse code translator CLI from
  scratch (tools 5, errors 0, tok
  28226+8802, cached 14392) — PASS vs a hidden
  ITU-table oracle (full charset, randomized
  round-trips; agent suite 29 green).
  Scorecard: 434/442 projects.
- Session append repairs torn tails: mapped
  from session-management guidance (provider
  sessions docs, fetched this cycle) —
  transcripts are saved continuously so a
  crash can resume without losing work. Our
  append wrote the next entry directly onto
  the file: after a crash-torn final line
  (no trailing newline) the new entry merged
  into the fragment — in RED it even half-
  parsed as a corrupt pseudo-entry
  ("unterminated{") — losing the new turn
  as well. Append now probes the last byte
  (bounded 1-byte read) and terminates an
  unterminated fragment before writing; clean
  files stay byte-identical. Test
  `append_repairs_torn_final_line` RED->GREEN.
  Suites: 327 default / 355 http green; release
  http build ok; mock bench with oracles OK
  then 0/2. Dogfood cycle 442 recorded: exact-
  decimal unit converter CLI from scratch
  (tools 11, errors 0, tok 90867+31487,
  cached 49544) — PASS vs a hidden Decimal
  oracle (80 randomized conversions; agent
  suite 22 green; one checker overreach
  corrected openly). Scorecard: 435/443
  projects.
- Lessons append repairs torn tails: mapped
  from harness hooks guidance (provider hooks
  reference, fetched this cycle) — hooks fire
  automatically at fixed lifecycle points,
  same everywhere; our append paths are such
  fixed points and must be robust at the
  point itself. Cycle 442 repaired the
  session store; the lessons append had the
  identical flaw: a hand-edited or crash-torn
  last line without a newline swallowed the
  next reflection into the fragment, where
  dedup (cycle 433) and injection could not
  see it as its own lesson. append_lesson now
  probes the last byte (bounded) and
  terminates an unterminated fragment first;
  clean files byte-identical. Test
  `lessons_append_repairs_torn_tail`
  RED->GREEN. Suites: 328 default / 356 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 443
  recorded: CSV query CLI from scratch (tools
  7, errors 0, tok 74915+31072, cached 57644)
  — PASS vs a hidden csv oracle (25 randomized
  tables; agent suite 92 green). Scorecard:
  436/444 projects.
- Record validators cover new fields: mapped
  from separate-verifier guidance (Harbor
  separate-verifier docs, fetched this cycle)
  — grading inputs are untrusted artifacts
  and must be sanitized at the boundary.
  Fields added in cycles 402/428/431/440
  (f2p/p2p verdicts, reasoning_tokens, patch
  text + truncation flag + patch_bytes,
  eval_timeout_sec) were type-checked by
  NEITHER reader: compare.load and merge
  validate_candidate both now refuse mistyped
  values by name, mirrored in both places
  (patch str, patch_truncated bool,
  eval_timeout_sec int 1..86400 bool-rejected,
  f2p/p2p bool-or-null, reasoning_tokens and
  patch_bytes int>=0). All 466 legacy records
  pass the tightened checks (regenerated
  comparison is byte-identical). Tests: new
  RecordFieldValidationTests + 
  test_merge_official.py RED->GREEN; bench
  suites 34 green. Rust suites unchanged: 328
  default / 356 http green; mock bench with
  oracles OK then 0/2. Dogfood cycle 444
  recorded: business-days calculator CLI from
  scratch (tools 10, errors 0, tok
  116802+27339, cached 100476) — PASS vs a
  hidden day-by-day oracle (120 randomized
  cases; agent suite 71 green). Scorecard:
  437/445 projects.
- Paged read refuses binary + tool
  descriptions completed: mapped from
  tool-definition guidance (provider
  define-tools docs, fetched this cycle) —
  descriptions should explain what a tool
  does, when (not) to use it, and what it
  returns, including caveats learned only by
  failing. Two findings: (1) cycle 436's
  binary refusal covered only the probe read
  path — the model-facing paged read
  (read_range_capped) still returned lossy
  garble page after page; it now probes the
  first window with the shared refusal at any
  offset. (2) list_files/read_file/
  write_file/run_shell descriptions omitted
  known returns and caveats (sorted output +
  cap markers + skipped dirs, binary refusal
  + continuation marker, approval + parent
  creation + atomic write, [exit N] footer);
  all four now state them. Tests
  `read_range_refuses_binary_content` +
  extended `tool_definitions_document_boundaries`
  RED->GREEN. Suites: 329 default / 357 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 445
  recorded: SemVer CLI from scratch (tools 6,
  errors 0, tok 45596+10769, cached 35884) —
  PASS vs a hidden precedence oracle (canonical
  chain all-pairs; agent suite 22 green).
  Scorecard: 438/446 projects.
- Edit refuses invalid UTF-8 actionably:
  mapped from agent guardrails guidance
  (provider practical guide to building
  agents, fetched this cycle) — safeguards
  are layered deterministic protections at
  the tool boundary, rated by reversibility;
  a write-capable tool must refuse safely
  by name. edit_replace already read via
  read_to_string (no silent corruption), but
  a latin-1 target surfaced an opaque
  "io error: stream did not contain valid
  UTF-8" naming neither problem nor remedy.
  Decode failures now map to a named refusal
  (convert with iconv via run_shell, or
  rewrite wholesale with write_file) with
  the file untouched; valid UTF-8 including
  NUL bytes still edits byte-exactly. Test
  `edit_refuses_invalid_utf8_actionably`
  RED->GREEN. Suites: 330 default / 358 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 446
  recorded: exact-cent expense splitter CLI
  from scratch (tools 7, errors 0, tok
  51454+15353, cached 41888) — PASS vs a
  hidden Fraction oracle (60 randomized
  splits; agent suite green). Scorecard:
  439/447 projects.
- Retrieval filename-field bonus: mapped
  from BM25 literature (Okapi BM25 reference,
  fetched this cycle) — BM25F extends BM25 to
  multiple weighted fields with per-field
  importance. Our retrieval scored line
  content only: identical lines in
  parse_value.rs and other.rs tied, and the
  alphabetical tie-break won. Salient tokens
  appearing term-bounded in a file's path now
  add a flat weight*2 bonus to that file's
  hits (same channel as the definition bonus),
  so the file named for the search target
  outranks identical content elsewhere. Test
  `relevant_context_filename_match_outranks`
  RED->GREEN. Suites: 331 default / 359 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 447
  recorded: duration parser/formatter CLI from
  scratch (tools 7, errors 0, tok
  50582+14600, cached 38700) — PASS vs a hidden
  Decimal oracle (80 randomized expressions;
  agent suite 23 green). Scorecard: 440/448
  projects.
- Compare results-array validation covers new
  fields: mapped from regrading guidance
  (Harbor regrade docs, fetched this cycle) —
  regrading reruns the verifier against
  recorded outputs without rerunning the
  agent, which requires recorded results to
  be complete and readable. Cycle 444
  tightened official-record validation; the
  run_bench results-array path still skipped
  reasoning_tokens (428), the cycle-427 limit
  fields, and the token/cost fields the
  detail table sums (a string prompt_tokens
  crashed that sum with a traceback). All are
  now refused by name at load (ints >= 0,
  cost finite >= 0, limits positive ints);
  existing latest.json passes and the
  regenerated comparison is byte-identical.
  Tests: ResultsFieldValidationTests
  RED->GREEN; bench suites 36 green. Rust
  suites unchanged: 331 default / 359 http
  green; mock bench with oracles OK then 0/2.
  Dogfood cycle 448 recorded: room booking
  scheduler CLI from scratch (tools 7, errors
  0, tok 65923+17371, cached 51232) — PASS vs
  a hidden greedy oracle (40 randomized
  instances; agent suite 34 green). Scorecard:
  441/449 projects.
- Steering copy parity for append_file:
  mapped from subagent/tool-selection
  guidance (provider subagents docs, fetched
  this cycle) — descriptions and steering
  decide what the model does next, and
  stale lists misdirect. append_file counts
  as a mutation everywhere budgets key
  (cycle 375) but the budget reminder,
  empty-reply nudge, verify-failure steering,
  and exploration-budget refusal named only
  edit_file/write_file, and the system
  prompt's tool guidance never mentioned
  append_file at all. All five sites now
  name edit/write/append consistently. Test
  `steering_messages_include_append_file`
  RED->GREEN (drives the real loop through
  budget + exhaustion steering and pins the
  prompt line). Suites: 332 default / 360 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 449
  recorded: Roman numeral converter CLI from
  scratch (tools 13, errors 0, tok
  62059+20839, cached 45948) — PASS vs a hidden
  greedy-table oracle (agent suite 13 green
  incl. exhaustive 1..3999 round-trips).
  Scorecard: 442/450 projects.
- run_bench --regrade: mapped from Harbor
  regrading (jobs/regrade docs, fetched this
  cycle) — rerun the verifier against
  recorded outputs without rerunning the
  agent, so checker changes validate cheaply
  against prior trials. run_bench had no
  equivalent: a checker fix meant rerunning
  whole agent cohorts. --regrade <results>
  reruns each record's checker (isolated,
  per-task limits honored) against its
  retained workspace (AUTOBUILD_BENCH_KEEP_WORKSPACE),
  printing was->now per record; records
  without an existing retained workspace are
  skipped by name, never silently re-passed;
  --strict exits 1 on any regrade failure.
  Ingest is bounded (256MiB) and shape-checked
  like compare.load. Tests: 3 new RegradeTests
  RED->GREEN; bench suites 39 green. Rust
  suites unchanged: 332 default / 360 http
  green; mock bench with oracles OK then 0/2,
  and --regrade itself smoke-run against the
  mock results (both skipped, exit 0). Dogfood
  cycle 450 recorded: seeded draw CLI from
  scratch (tools 9, errors 0, tok
  71147+17183, cached 61576) — PASS vs a hidden
  stdlib oracle (agent suite 37 green; one
  checker fixture bug corrected openly).
  Scorecard: 443/451 projects.
- Edited-files compaction survivor: mapped
  from context-window guidance (provider
  context-window docs, fetched this cycle) —
  after compaction the agent gets back up to
  five most recently read OR EDITED files.
  Cycles 430/439 resurfaced reads only; an
  edited file's stale pre-edit read could
  resurrect, or vanish entirely if it was
  written without being read this run. After
  empty-reply compaction the loop now also
  resurfaces the last five edited paths
  (edit/write/append calls) at CURRENT
  on-disk content, replaced in place rather
  than stacked, with vanished/unreadable
  files counted in the block. Test
  `edited_survivor_resurfaces_current_disk_content`
  RED->GREEN. Suites: 333 default / 361 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 451
  recorded: text justification CLI from
  scratch (tools 8, errors 0, tok
  72580+20285, cached 61844) — PASS vs a hidden
  wrapping oracle (60 randomized texts; agent
  suite 63 green; one checker overreach
  corrected openly). Scorecard: 444/452
  projects.
- run_bench --regrade-out writes publishable
  results: mapped from hooks guidance
  (provider hooks guide, fetched this cycle)
  — deterministic checks belong at fixed
  lifecycle points with structured outputs.
  Cycle 450's --regrade printed was->now
  lines only, so re-scored verdicts could not
  be aggregated or published without
  rerunning agents. Outcomes now carry
  measured checker seconds and the retained
  workspace, and --regrade-out writes a
  compare-consumable results file containing
  only graded records (skipped records are
  never written as failures), so a checker
  change can be re-scored and published
  through the normal comparison pipeline.
  Tests: test_regrade_out_writes_compare_consumable_results
  RED->GREEN (file shape, pass/fail mapping,
  strict exit); bench suites 39 green. Rust
  suites unchanged: 333 default / 361 http
  green; mock bench with oracles OK then 0/2.
  Dogfood cycle 452 recorded: word-frequency
  CLI from scratch (tools 14, errors 0, tok
  81114+33121, cached 64136) — PASS vs a hidden
  tokenizer oracle (50 randomized texts; agent
  suite 109 green). Scorecard: 445/453
  projects.
- Per-turn undo journal + REPL /undo: mapped
  from checkpointing guidance (provider
  checkpointing docs, fetched this cycle) —
  every prompt turn creates a checkpoint;
  rewind restores code/conversation, with the
  known limitation that Bash-only changes are
  untracked. Our edits had no recovery path
  short of version control. Each turn now
  snapshots before-bytes of files
  edit/write/append touch (first-touch wins,
  1MiB per-file bound, 20-frame cap, failed
  edits push no frame); /undo restores the
  newest frame exactly (created files
  removed, edited files byte-restored via a
  jailed atomic restore), reports each path,
  and honestly says nothing-to-undo when
  empty; /clear resets the journal. Shell
  changes stay untracked, by design parity.
  Tests `undo_restores_last_turn_edits` +
  `slash_undo_restores_last_turn` RED->GREEN.
  Suites: 335 default / 363 http green; release
  http build ok; mock bench with oracles OK
  then 0/2. Dogfood cycle 453 recorded: busy-
  interval merger CLI from scratch (tools 6,
  errors 0, tok 46425+14770, cached 33836) —
  PASS vs a hidden merge oracle (50 randomized
  sets; agent suite 88 green). Scorecard:
  446/454 projects.
- Loop edit results carry diff previews:
  mapped from sandboxing/ACI guidance
  (provider sandboxing docs, fetched this
  cycle) — agents should gain ground truth
  from the environment at each step, and
  tool results should return only high-signal
  information. Loop edit/write/append results
  were bare confirmations ("edited … (1
  replacement(s))") — the model never saw
  what its edit actually changed (direct
  grammar diffed only for the user). Successful
  loop mutations now append the bounded
  unified diff (existing render budgets) to
  the confirmation line; preview is skipped
  exactly when it would mislead (oversized,
  binary, or unreadable before/after images),
  leaving plain results byte-identical. Test
  `loop_edit_results_include_diff_preview`
  RED->GREEN. Suites: 336 default / 364 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 454
  recorded: smooth weighted round-robin
  scheduler CLI from scratch (tools 7, errors
  0, tok 50974+13748, cached 40224) — PASS vs
  a hidden oracle (80 randomized configs;
  agent suite 18 green). Scorecard: 447/455
  projects.
- MCP mutation results carry diff previews:
  mapped from task/verifier structure
  guidance (Harbor tasks overview, fetched
  this cycle) — tasks separate instruction,
  environment, and tests so results are
  inspectable artifacts. Cycle 454 added
  diff previews to agent-loop edit results;
  the MCP surface (autobuild_write/append/
  edit) still returned bare confirmations,
  so MCP client agents never saw what their
  mutations changed. The three MCP mutation
  handlers now share the agent's bounded
  preview helpers (now pub(crate)) and append
  the same diff; plain confirmations stay
  byte-identical when no preview applies.
  Test `mcp_edit_write_results_include_diff_preview`
  RED->GREEN. Suites: 337 default / 365 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 455
  recorded: maximum-cardinality interval
  scheduler CLI from scratch (tools 6, errors
  0, tok 38497+19878, cached 19268) — PASS vs
  a hidden greedy oracle verified against
  brute-force optima (agent suite 47 green).
  Scorecard: 448/456 projects.
- Undo journal persists across restarts:
  mapped from memory/checkpoint guidance
  (provider memory docs, fetched this cycle)
  — checkpoints are saved with the
  conversation so rewind works after resume,
  and machine-local notes persist per
  project. Cycle 453's undo stack was
  in-memory only: a REPL restart lost the
  ability to undo the last turn. Frames now
  append to .autobuild/undo.jsonl (snapshot
  lines + frame markers + pop lines, base64
  payloads, torn-tail repaired, sync per
  append), replay on Agent construction
  (bounded 16MiB tail load, malformed lines
  skipped), and /clear truncates the journal;
  symlinked/non-regular targets degrade to
  in-memory-only. Test
  `undo_journal_persists_across_agents`
  RED->GREEN (restart undo works, performed
  undo does not resurrect). Suites: 338
  default / 366 http green; release http build
  ok; mock bench with oracles OK then 0/2.
  Dogfood cycle 456 recorded: HOTP/TOTP
  authenticator CLI from scratch (tools 10,
  errors 0, tok 69220+30224, cached 37640) —
  PASS vs a hidden HMAC oracle (RFC vectors;
  agent suite 21 green; the agent correctly
  flagged four mis-listed expected values in
  the task prompt itself). Scorecard: 449/457
  projects.
- Undo journal compacts past its cap: mapped
  from verifier/retention guidance (Harbor
  verifier docs, fetched this cycle) —
  verification artifacts are bounded and
  retained deliberately, not accumulated.
  The cycle-456 journal appended forever:
  load tail-capped reads at 16MiB, but the
  on-disk file grew without bound in a
  long-lived workspace. Appending a frame
  past 16MiB now rewrites the journal from
  the tail-loaded live frames only (atomic
  temp+rename, best-effort), so replay
  semantics are unchanged while disk stays
  bounded; small journals are untouched.
  Test `undo_journal_compacts_past_cap`
  RED->GREEN. Suites: 339 default / 367 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 457
  recorded: grid connected-components CLI
  from scratch (tools 8, errors 0, tok
  68550+24738, cached 45728) — PASS vs a
  hidden flood-fill oracle (50 randomized
  grids; agent suite 65 green). Scorecard:
  450/458 projects.
- Doctor/splash surface undo depth: mapped
  from context-window guidance (provider
  context-window docs, fetched this cycle)
  — what survives and what state exists
  should be visible at startup (/context
  parity). The persisted undo journal
  (cycle 456) was invisible until /undo was
  typed: doctor now appends a presence-only
  undo=N segment and the splash prints an
  undo line when a journal exists (bounded
  tail load, absent journal silent like
  notes/sessions). Tests
  `doctor_shows_undo_state` +
  `splash_shows_undo_state` RED->GREEN.
  Suites: 341 default / 369 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 458
  recorded: invoice calculator CLI from
  scratch (tools 7, errors 0, tok
  63686+28090, cached 49068) — PASS vs a
  hidden Fraction oracle (60 randomized
  invoices; agent suite 46 green). Scorecard:
  451/459 projects.
- Counted rewind /undo N: mapped from
  permission/checkpoint guidance (provider
  permissions docs, fetched this cycle) —
  fine-grained, user-controlled depth: the
  rewind menu selects a point, not just one
  step. /undo popped exactly one frame;
/undo N now rewinds up to N turns (bounded
  1..20, invalid counts refused by name
  instead of the generic takes-no-arguments
  branch), stopping at journal exhaustion.
  Help text updated. Test
  `slash_undo_count_rewinds_multiple_turns`
  RED->GREEN. Suites: 342 default / 370 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 459
  recorded: Levenshtein distance/alignment CLI
  from scratch (tools 20, errors 0, tok
  143329+46542, cached 81984) — PASS vs a
  hidden DP oracle (agent suite 37 green).
  Scorecard: 452/460 projects.
- Proactive compaction hands back reads+edits:
  mapped from how-claude-code-works guidance
  (provider docs, fetched this cycle) — the
  loop gathers context, acts, verifies, and
  compaction hands back recently read/edited
  files. Our survivors were pushed only on
  empty-reply aggressive/deep paths; the
  proactive per-turn truncation
  (compact_messages) silently cut older read
  results and edit results with no hand-back.
  When proactive compaction actually truncates,
  pre-cut read results now resurface in the
  shared bounded survivor (only when none
  exists yet, so no per-turn churn) and edited
  files resurface at current on-disk content;
  non-truncating turns are untouched. Test
  `proactive_compaction_resurfaces_reads_and_edits`
  RED->GREEN (loop-level through the stub
  provider). Suites: 343 default / 371 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 460
  recorded: prime factorization CLI from
  scratch (tools 7, errors 0, tok
  45415+9407, cached 32300) — PASS vs a hidden
  trial-division oracle (agent suite 36 green).
  Scorecard: 453/461 projects.
- Session /usage totals: mapped from cost
  guidance (provider costs docs, fetched
  this cycle) — /usage shows session token
  totals, cache share, and estimated cost,
  resetting on /clear. Our perf lines were
  per-turn only; nothing aggregated a
  session. The Agent now accumulates
  prompt/completion/cached/reasoning/cost
  and turn count across run() turns
  (saturating, direct turns count with zero
  provider tokens, /clear resets), and REPL
  /usage renders them with cache share of
  prompt tokens. Tests
  `usage_totals_accumulate_across_turns` +
  `slash_usage_shows_session_totals`
  RED->GREEN. Suites: 345 default / 373 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 461
  recorded: shipping-rate calculator CLI from
  scratch (tools 8, errors 0, tok
  60036+14200, cached 50452) — PASS vs a hidden
  tier-table oracle (50 randomized parcel
  lists; agent suite 35 green). Scorecard:
  454/462 projects.
- One-shot undo discoverability: mapped
  from interactive-mode guidance (provider
  docs, fetched this cycle) — recovery
  affordances must be visible where the user
  is. The undo journal persists on disk, but
  one-shot runs exited silently, so journaled
  edits looked gone once the process ended.
  `Agent::undo_depth()` now exposes the
  journaled turn count, and one-shot mode
  prints a stderr note when depth > 0:
  `note: N turn(s) of edits are undoable
  from an interactive session (/undo)`.
  Test `undo_depth_tracks_journal`
  RED->GREEN; the note itself was verified
  live in the dogfood log (`note: 3 turn(s)
  ...`). Suites: 346 default / 374 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 462
  recorded: student grade calculator CLI
  from scratch (tools 7, errors 0, tok
  59686+19384, cached 40108) — PASS vs a
  hidden Fraction oracle (agent suite 42
  green). Scorecard: 455/463 projects.
- Provider adapts to max_tokens rejection:
  mapped from primary chat-completions API
  docs (fetched this cycle) — `max_tokens`
  is deprecated in favor of
  `max_completion_tokens` and is incompatible
  with some model families. Our payload
  always sent `max_tokens`, and a 400 naming
  it failed fast by design, killing the turn
  deterministically. Now a 400 (HTTP status
  or embedded 200-body error) that names
  `max_tokens` triggers exactly one resend
  with `max_completion_tokens` instead,
  preserving the reasoning flag and the
  length-retry payload shape; endpoints that
  accept the historical field keep it, so
  default payloads are unchanged. Test
  `max_tokens_rejection_retries_with_max_completion_tokens`
  RED->GREEN against a local two-response
  server. Suites: 346 default / 375 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 463
  recorded: in-memory HTTP JSON API server
  from scratch (tools 19, errors 0, tok
  237201+39026, cached 173480) — PASS vs a
  hidden real-HTTP checker (agent suite 34
  green; one contradictory checker assertion
  corrected and rerun). Scorecard: 456/464
  projects.
- Proactive reads survivor stays fresh:
  mapped from context-engineering guidance
  (engineering post, fetched this cycle) —
  compaction should continue with compressed
  context plus the five most recently
  accessed files. Our proactive path pushed
  a reads survivor only when none existed,
  so in a long healthy run the first
  survivor froze in place while newer reads
  truncated silently (only the deep path
  refreshed). Now every truncating proactive
  turn replaces the survivor with the
  pre-cut recent-reads block at the end of
  context (never stacked; untouched on
  non-truncating turns; kept when no read
  qualifies), mirroring the edited-files
  survivor. Test
  `proactive_compaction_refreshes_reads_survivor`
  RED under the old logic -> GREEN (final
  context's most recent survivor entry tracks
  the newer file). Suites: 347 default / 376
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 464 recorded: multi-file ledger
  bugfix in a synthetic repo (tools 21,
  errors 0, tok 174581+24222, cached 60468)
  — PASS vs a hidden checker (baseline 6/8
  tests failing; agent suite 26 green).
  Scorecard: 457/465 projects.
- Lessons dedup keeps the most recent copy:
  mapped from episodic-reflection guidance
  (primary paper, fetched this cycle) —
  agents store reflective text in episodic
  memory to improve later trials. Our
  injection dedup folded repeated reflections
  to their FIRST occurrence before the
  head+tail excerpt, so a failure that
  recurred recently could vanish entirely
  (first copy elided in the middle, recent
  copy dropped as a duplicate). Dedup now
  retains the most recent occurrence with
  the same honest `(×N)` count, in both
  excerpt paths (the deep-path window dedup
  shares the helper); duplicate-free text
  stays byte-identical and the file remains
  append-only. Test
  `lessons_dedup_keeps_most_recent_occurrence`
  RED->GREEN. Suites: 348 default / 377 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 465
  recorded: markdown static-site generator
  from scratch (tools 5, errors 0, tok
  39260+19166, cached 30648) — PASS vs a
  hidden exact-HTML checker (agent suite 30
  green). Scorecard: 458/466 projects.
- Bench oracles gain a negative control:
  mapped from task-verifier integrity
  guidance (primary task-format docs,
  fetched this cycle) — a task is an
  instruction plus a verifier test script
  plus a reference solution, and the
  verifier defines completion. Our
  `--verify-oracles` proved a checker
  ACCEPTS the reference solution but never
  that it REJECTS the untouched input, so a
  trivially-passing checker would verify
  cleanly and inflate every agent score.
  `verify_oracle` now first runs the checker
  on a pristine scratch copy of the input
  and refuses by name when it passes there
  (a timeout there counts as rejection; the
  positive oracle control still refuses
  always-timeout checkers). All 9 real tasks
  were verified to reject pristine input and
  accept their oracle. Test
  `test_checker_passing_on_unmodified_input_refused`
  RED->GREEN (one fixture checker that only
  tested import isolation was strengthened to
  assert the solution state). Suites: 348
  default / 377 http green; bench unit tests
  41 green; mock bench with oracles OK then
  0/2. Dogfood cycle 466 recorded: log
  analysis CLI from scratch (tools 7,
  errors 0, tok 58895+19491, cached 48928)
  — PASS vs a hidden oracle checker (agent
  suite 26 green). Scorecard: 459/467
  projects.
- list_files can narrow by path: mapped
  from tool-design guidance (engineering
  post, fetched this cycle) — tools should
  offer pagination/filtering/range selection
  and steer agents with actionable
  instructions. Our listing's skip marker
  and description both advised narrowing
  the listing, but `list_files` had no path
  argument to narrow with. It now accepts an
  optional workspace-relative directory
  `path` on both the agent and MCP surfaces
  (shared `resolve_list_root` helper):
  escapes, files, missing dirs, and
  wrong-type values are refused by name,
  listing the workspace root remains the
  default, and the closed schema plus tool
  description advertise the argument.
  Test `list_tool_honors_path_argument`
  RED->GREEN. Suites: 349 default / 378 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 467
  recorded: README generated from an existing
  codebase (tools 12, errors 0, tok
  59559+8598, cached 28168) — PASS vs a hidden
  checker (code hashes unchanged, mandated
  examples exact, no invented features).
  Scorecard: 460/468 projects.
- grep can narrow by path: mapped from
  tool-use guidance (primary tool-use docs,
  fetched this cycle) — the model chooses
  tools from their descriptions and schemas,
  so parameters must be explicit and
  steering must be followable. `grep`
  searched the whole workspace only; it now
  accepts an optional workspace-relative
  subdirectory `path` on both the agent and
  MCP surfaces, confining the scan and its
  hits to that subtree (the listing helper
  was generalized to `resolve_dir_in_workspace`
  and now backs both surfaces). Escapes,
  files, missing dirs, and wrong-type values
  refuse by name; whole-workspace search
  remains the default; closed schemas and
  the description advertise the argument.
  Test `grep_tool_honors_path_argument`
  RED->GREEN. Suites: 350 default / 379 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 468
  recorded: terminal diagnosis of a broken
  shell+python pipeline (tools 11, errors 0,
  tok 57425+16217, cached 25376) — PASS vs a
  hidden checker (agent suite 13 green;
  spaced paths, float-trap prices, and
  randomized CSVs exact). Scorecard: 461/469
  projects.
- Direct `list <path>` scopes the listing:
  mapped from tool-definition guidance
  (primary tool-use docs, fetched this
  cycle) — descriptions and parameters must
  explain behavior so every surface steers
  consistently. The model/MCP `list_files`
  gained a narrowing `path`, but the typed
  direct grammar only understood bare
  `list` for the whole workspace; `list src`
  fell through to a model round-trip. Now
  `list <path>` / `ls <path>` with a single
  path-like token lists just that jailed
  subtree direct (Directory-scoped summary,
  empty-directory body), while missing/file/
  escape targets fail by name as
  `List failed:` and record a lesson like
  other direct failures. Bare-word and
  natural-language requests still fall
  through to the model. Test
  `direct_list_with_path_scopes_listing`
  RED->GREEN. Suites: 351 default / 380 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 469
  recorded: Rust word-frequency CLI from
  scratch (tools 13, errors 0, tok
  129204+38105, cached 77272) — PASS vs a
  hidden checker (agent suite 45 green; one
  checker-harness argv bug corrected and
  rerun). Scorecard: 462/470 projects.
- Direct `grep <needle> in <path>` scopes
  the search: mapped from tool-interface
  guidance (primary MCP tools docs, fetched
  this cycle) — tools are model-controlled
  via declared schemas, servers must
  validate inputs, and execution errors
  should be actionable so callers can
  self-correct. The model/MCP `grep` gained
  a narrowing `path`, but the typed direct
  grammar searched the whole workspace for
  the entire rest string. Now a trailing
  ` in <path>` (single path-like token or
  existing in-workspace directory after the
  last ` in `) scopes the direct search to
  that jailed subtree with the plan line
  naming the scope; missing/file/escape
  scopes fail by name as `Search failed:`,
  and unscoped/phrase needles behave as
  before. Test
  `direct_grep_with_path_scopes_search`
  RED->GREEN. Suites: 352 default / 381 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 470
  recorded: CSV column-statistics CLI from
  scratch (tools 8, errors 0, tok
  58359+19528, cached 44704) — PASS vs a
  hidden Fraction oracle (agent suite 24
  green; one checker-harness argv bug
  corrected and rerun). Scorecard: 463/471
  projects.
- Direct `list src` scopes by bare word:
  mapped from reasoning-and-acting guidance
  (primary paper, fetched this cycle) —
  interleaving reasoning with actions on
  the environment benefits when the action
  forms match how users actually phrase
  them. Direct `list <path>` required a
  slash/dot-bearing token, so the most
  natural typed form (`list src`) fell
  through to a model round-trip. The rest
  token now also qualifies when it names an
  existing in-workspace directory (checked
  through the same jailed resolver), while
  non-directory bare words and natural
  phrases still reach the model loop.
  Test additions in
  `direct_list_with_path_scopes_listing`
  RED->GREEN. Suites: 352 default / 381 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 471
  recorded: stateful expense-tracker package
  + CLI from scratch (tools 11, errors 0, tok
  92733+35696, cached 63008) — PASS vs a
  hidden checker (agent suite 61 green; one
  checker-harness argument-order bug
  corrected and rerun). Scorecard: 464/472
  projects.
- Doctor shows session usage: mapped from
  cost-transparency guidance (primary
  cost-management docs; session totals are
  a first-class status surface). `/usage`
  existed, but `/doctor` — the line
  operators check for provider/model/gate
  health — carried no spend state, forcing
  a second command. The REPL doctor now
  appends `usage=N turn(s) tok P+C ($X)
  (/usage)` from the Agent's accumulated
  totals via an internal
  `doctor_with_usage` variant (public
  `doctor()` unchanged for other callers);
  the segment is presence-only like undo=
  (absent before the first turn, so a fresh
  session's doctor line is unchanged).
  Test `slash_doctor_shows_session_usage`
  RED->GREEN. Suites: 353 default / 382 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 472
  recorded: focus-block task scheduler CLI
  from scratch (tools 5, errors 0, tok
  42754+21786, cached 20164) — PASS vs a
  hidden oracle checker (agent suite 37
  green). Scorecard: 465/473 projects.
- TUI status bar shows true turns + usage:
  mapped from status-line guidance (primary
  status-line docs, fetched this cycle) —
  the status bar is the persistent
  at-a-glance surface for session cost and
  context. Ours showed `turns` from
  retained-history length, which freezes at
  the 6-pair retention cap, and no token or
  cost segment at all. Both TUI call sites
  now pass `agent.session_turns()` (new
  `seeded_total` field: retained seeded
  pairs + run() turns, reset by clear())
  instead of `history.len()`, and the
  post-turn frame appends accumulated
  `tok P+C $X` via `status_bar_with_usage`
  (segment-free at the splash). Tests
  `tui_status_bar_counts_true_session_turns_and_usage`
  + `status_bar_with_usage_appends_tokens_and_cost`
  RED->GREEN. Suites: 355 default / 384 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 473
  recorded: unified-diff CLI with hand-written
  LCS DP from scratch (tools 6, errors 0, tok
  42619+27833, cached 33580) — PASS vs a
  hidden oracle checker (agent suite 36
  green; one checker fixture encoding bug
  corrected and rerun). Scorecard: 466/474
  projects.
- Provider adapts to temperature rejection:
  mapped from primary reasoning-model docs
  (fetched this cycle) — parameter support
  is model-dependent, and our payload always
  sent `temperature: 0.2`. Endpoints that
  reject a non-default temperature by name
  answer a deterministic 400, which failed
  fast exactly like the `max_tokens` class
  from cycle 463. Now a 400 (HTTP status or
  embedded 200-body error) naming
  `temperature` triggers exactly one resend
  without the field, preserving the swapped
  completion-limit field and reasoning flag
  (and carried into the length-retry
  payload); accepting endpoints keep the
  historical payload. Test
  `temperature_rejection_retries_without_temperature`
  RED->GREEN against a local two-response
  server. Suites: 355 default / 385 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 474
  recorded: text-wrapping CLI from scratch
  (tools 7, errors 0, tok 59516+22641, cached
  49952) — PASS vs a hidden oracle checker
  (agent suite 51 green; one oracle
  line-splitting artifact corrected and
  rerun). Scorecard: 467/475 projects.
- Filtered replies abort or disclose:
  mapped from primary chat-completions
  docs (fetched this cycle) — `finish_reason`
  includes `content_filter`, but the loop
  only special-cased `length`. An empty
  filtered reply was treated as a generic
  empty glitch and nudged up to six times
  (re-filtering each time) before a
  mislabeled empty-replies abort, and a
  partial filtered answer finished as plain
  `completed`. Now an empty
  `content_filter` reply aborts immediately
  with a named Stopped summary and an
  `incomplete(content_filtered)` lesson; a
  non-empty filtered answer finishes with
  an explicit `[provider stopped:
  content_filter]` disclosure and the same
  lesson kind. Tests
  `content_filtered_empty_reply_aborts_immediately`
  + `content_filtered_partial_answer_is_disclosed`
  RED->GREEN. Suites: 357 default / 387 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 475
  recorded: markdown table-of-contents
  generator from scratch (tools 6, errors 0,
  tok 46989+31279, cached 28728) — PASS vs a
  hidden oracle checker (agent suite 43
  green). Scorecard: 468/476 projects.
- Legacy function calls parse correctly:
  mapped from primary function-calling
  guidance (fetched this cycle) — a function
  call entry carries a name and JSON-encoded
  arguments that the application must execute
  and answer with an output referencing the
  call. Older chat endpoints still answer
  with the deprecated single
  `message.function_call` and
  `finish_reason=function_call`; our parser
  read only `tool_calls`, so those replies
  looked like empty text. The parser now
  accepts the legacy shape (string or object
  arguments) when no modern calls parsed,
  with an empty id that send-side
  sanitization replaces; modern calls win
  when both are present and nameless legacy
  calls drop like nameless tool calls. Test
  `parse_accepts_legacy_function_call`
  RED->GREEN. Suites: 357 default / 388 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 476
  recorded: Pomodoro focus-timer CLI from
  scratch (tools 10, errors 0, tok
  96311+42785, cached 79380) — PASS vs a
  hidden checker (agent suite 46 green; one
  checker-harness path bug corrected and
  rerun). Scorecard: 469/477 projects.
- Refusals map to content_filter: mapped
  from tool-result/error handling guidance
  (primary tool-call handling docs, fetched
  this cycle) — errors should be instructive
  and loops should bound retries. A refusal
  arrives as `message.refusal` or a refusal
  content part with empty content and
  `finish_reason=stop`; our parser ignored
  both, so the loop saw a generic empty
  reply and nudged it repeatedly. The parser
  now surfaces refusal text as content and
  marks `finish_reason=content_filter` when
  no tool calls are present (so cycle 475's
  abort/disclose handling applies), while
  refusals alongside real tool calls keep
  their finish reason. Test
  `parse_maps_refusal_to_content_filter`
  RED->GREEN. Suites: 357 default / 389 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 477
  recorded: flashcard quiz CLI from scratch
  (tools 9, errors 0, tok 85831+23033, cached
  73492) — PASS vs a hidden checker (agent
  suite 87 green; two checker-harness bugs
  corrected across reruns). Scorecard: 470/478
  projects.
- Custom tool calls parse correctly:
  mapped from primary function-calling
  guidance (fetched this cycle) — custom
  tools pass an arbitrary string input back
  to the application, and a custom tool call
  entry carries its name, input, and call
  id. Our parser required
  `function{name,arguments}`, so custom
  calls (chat `custom{name,input}` or
  Responses-style top-level
  `name`/`input`/`call_id`) dropped as
  nameless. They now parse into the same
  ToolCall shape (id from `id` or
  `call_id`, existing dedup applies;
  nameless custom calls still drop). Test
  `parse_accepts_custom_tool_calls`
  RED->GREEN. Suites: 357 default / 390 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 478
  recorded: deep-merge JSON CLI from scratch
  (tools 6, errors 0, tok 51249+17491, cached
  39980) — PASS vs a hidden oracle checker
  (agent suite 56 green). Scorecard: 471/479
  projects.
- Notes excerpt surfaces the elided next
  item: mapped from memory guidance
  (primary memory docs, fetched this cycle)
  — persistent notes carry knowledge across
  sessions, loaded bounded at session start.
  Our NOTES.md excerpt is head+tail over
  6,000 chars, so the first unchecked
  checklist item could fall in the elided
  middle while a later item survived in the
  tail: a fresh session (and doctor) would
  name the wrong next item or none.
  `load_notes_excerpt` now appends an
  explicit `[next unchecked from elided
  middle]` checklist line (item clipped to
  120 chars) whenever the true first
  unchecked item is not already in the
  excerpt; small notes stay byte-identical.
  Test `notes_excerpt_surfaces_first_unchecked_from_elided_middle`
  RED->GREEN. Suites: 358 default / 391 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 479
  recorded: .env diff CLI from scratch
  (tools 6, errors 0, tok 54795+18144, cached
  31928) — PASS vs a hidden oracle checker
  (agent suite 47 green). Scorecard: 472/480
  projects.
- Official evaluator parses namespaced
  JUnit: mapped from evaluation guidance
  (primary evaluation docs, fetched this
  cycle) — a patch is resolved only when
  the required tests pass, with errors and
  incomplete runs counted distinctly. Our
  per-test JUnit parser iterated the bare
  `testcase` tag, so a default-namespace
  report yielded zero statuses and silently
  fell back to suite exit codes (the
  all-skipped-resolves bug class per-test
  verdicts exist to prevent). Testcase
  lookup now matches by local tag name.
  Test `test_namespaced_junit_statuses_parse`
  RED->GREEN. Suites: 358 default / 391 http
  green (unchanged); bench unit tests 42
  green; mock bench with oracles OK then 0/2.
  Dogfood cycle 480 recorded: phone-number
  normalizer CLI from scratch (tools 8,
  errors 0, tok 72495+21939, cached 61716)
  — PASS vs a hidden oracle checker (agent
  suite 51 green; several checker fixture
  bugs corrected across reruns, agent correct
  per spec). Scorecard: 473/481 projects.
- Bare test ids resolve completely: mapped
  from test-discovery guidance (primary
  pytest docs, fetched this cycle) — files
  named `test_*.py` or `*_test.py`, node ids
  `file::Class::method`. Our official
  runner's bare-id resolver only matched
  module-level `def` in `test_*.py` files,
  so class methods, async defs, and
  `*_test.py` files fell back to bare names
  pytest cannot collect (false unresolved).
  Resolution now covers async defs, methods
  via indentation-tracked class context,
  both filename patterns, and deterministic
  sorted candidate order. Tests
  `ResolveBareIdsTests` RED->GREEN. Suites:
  358 default / 391 http green (unchanged);
  bench unit tests 44 green; mock bench with
  oracles OK then 0/2. Dogfood cycle 481
  recorded: library lending CLI from scratch
  (tools 6, errors 0, tok 81233+37661, cached
  58168) — PASS vs a hidden checker (agent
  suite 34 green). Scorecard: 474/482
  projects.
- Grep windows long lines around the match:
  mapped from tool-reference guidance
  (primary tools docs, fetched this cycle)
  — search tools return matching lines for
  the model to act on. Our 500-char hit-line
  cap clipped at the line head, so a match
  past char 500 (minified bundles, log
  blobs) was clipped invisible: the model
  saw a hit whose visible text never matched
  and wasted turns re-reading. Long hit
  lines now window around the first needle
  occurrence (150 chars of lead-in, leading
  ellipsis when past the head) with identical
  elision accounting (500 kept, rest counted
  in the suffix marker); short lines are
  unchanged. Test
  `grep_long_line_windows_around_match`
  RED->GREEN. Suites: 359 default / 392 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 482
  recorded: command-timing wrapper CLI from
  scratch (tools 6, errors 0, tok
  31949+9841, cached 24120) — PASS vs a hidden
  checker (agent suite 14 green; one checker
  expectation corrected — a command literally
  named `--` is a missing executable, not a
  usage error). Scorecard: 475/483 projects.
- Retrieval windows long lines at the
  salient token: mapped from context-window
  guidance (primary context-window docs,
  fetched this cycle) — context rot makes
  curation quality matter, so retrieved
  lines must carry their salient evidence.
  Pre-retrieval hit lines used the same
  head-clip as grep once did (cycle 482):
  a salient token past char 500 was clipped
  invisible, leaving excerpts that never
  showed why a line was retrieved. Hits now
  window around the first task token
  matching the line (anchor-stable across
  per-token scoring, so hit dedup by line
  string still merges), with identical
  quantified elision accounting. Test
  `relevant_context_windows_long_lines_around_salient_token`
  RED->GREEN. Suites: 360 default / 393 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 483
  recorded: whitespace/style checker CLI
  from scratch (tools 6, errors 0, tok
  53159+29079, cached 31404) — PASS vs a
  hidden oracle checker (agent suite 42
  green; one checker expectation corrected).
  Scorecard: 476/484 projects.
- Decisive compaction segment prioritizes
  strong signals: mapped from compaction
  guidance (primary compaction docs, fetched
  this cycle) — compaction must preserve
  the critical details a later turn needs.
  Our decisive-middle segment filled its
  small cap in line order, so weak markers
  (todo/fixme/unresolved, which also fire
  inside unrelated words) early in the
  elided middle could crowd out a real
  ERROR line later in the middle. Picking is
  now tiered: strong signals
  (error/fail/panic/exception/traceback/
  assert/denied) claim the cap first, weak
  markers fill what remains — for every
  `compact_head_tail` consumer, including
  shell readback excerpts. Test
  `compaction_decisive_segment_prioritizes_strong_signals`
  RED->GREEN. Suites: 361 default / 394 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 484
  recorded: hand-written Base64 codec CLI
  from scratch (tools 8, errors 0, tok
  64863+23699, cached 39572) — PASS vs a
  hidden checker (agent suite 33 green).
  Scorecard: 477/485 projects.
- Weak decisive markers need token
  boundaries: mapped from context-editing
  guidance (primary context-editing docs,
  fetched this cycle) — context is finite,
  so curation must spend it on high-signal
  content. The weak tier added in cycle 484
  matched `todo`/`fixme` as substrings, so
  words like `todolist` counted as action
  markers and could fill the decisive
  segment with irrelevant lines when no
  strong signal exists. Weak markers must
  now stand as tokens (non-letter neighbors
  on both sides); standalone `TODO:` markers
  still earn the segment. Test
  `compaction_weak_markers_require_token_boundaries`
  RED->GREEN (its first fixture word,
  "methodology", was corrected to `todolist`
  after discovering it contains no `todo`
  substring). Suites: 362 default / 395 http
  green (one unrelated transient http
  failure on first run, green on targeted
  and full reruns); release http build ok;
  mock bench with oracles OK then 0/2.
  Dogfood cycle 485 recorded: ISBN
  validator/converter CLI from scratch
  (tools 6, errors 0, tok 42972+21319, cached
  23980) — PASS vs a hidden oracle checker
  (agent suite 87 green). Scorecard: 478/486
  projects.
- Strong decisive markers need token
  boundaries: mapped from context-editing
  guidance (primary context-editing docs,
  fetched this cycle) — curation must spend
  finite context on high-signal content.
  The strong tier from cycle 484 matched
  substrings, so benign lines like
  "failsafe mode engaged" (contains `fail`)
  early in the elided middle could fill the
  segment cap and crowd out a real ERROR
  line later. `error`/`fail`/`exception`/
  `traceback`/`denied` now require token
  boundaries (non-letter before; non-letter,
  plural `s`, or `ed`/`ing` ending after —
  so `FAILED` and `errors:` count but
  `failsafe`/`errorless` do not), while
  `panic`/`assert` stay substring-based so
  `panicked` and `AssertionError` lines
  still count. The first cut regressed the
  shell-readback decisive excerpt (`FAILED`
  verb form), caught by its existing test
  and fixed via the `ed`/`ing` allowances.
  Test `compaction_strong_markers_require_token_boundaries`
  RED->GREEN. Suites: 363 default / 396 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 486
  recorded: hex-dump formatter CLI from
  scratch (tools 6, errors 0, tok
  36304+14091, cached 29484) — PASS vs a
  hidden oracle checker (agent suite 28
  green). Scorecard: 479/487 projects.
- Verify outcome line prefers strong tiers:
  mapped from context-editing guidance
  (primary context-editing docs, fetched
  this cycle) — actively curating what
  enters context beats clearing by volume.
  The outcome line feeds transcripts, the
  cached-failure signature, and lesson
  detail, but it picked the first substring
  decisive line, so a benign "failsafe mode
  engaged" preamble masked the real FAILED
  line below it. The tier machinery
  (cycles 484-486) is now hoisted to a
  shared `decisive_marker_tier`, and
  `verify_outcome_line` scans strong tier
  before weak, falling back to the first
  line exactly as before. Test
  `verify_outcome_line_prefers_strong_over_benign_mentions`
  RED->GREEN. Suites: 364 default / 397 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 487
  recorded: Roman-numeral converter CLI from
  scratch (tools 6, errors 0, tok
  36168+12073, cached 24492) — PASS vs a
  hidden oracle checker (agent suite 18
  green). Scorecard: 480/488 projects.
- Verify outcome fallback skips blanks:
  mapped from compaction guidance (primary
  compaction docs, fetched this cycle) —
  summaries must retain what later turns
  need, and an empty placeholder retains
  nothing. When no decisive line exists,
  `verify_outcome_line` fell back to the
  literal first line, so blank-leading
  verify output produced an empty outcome
  in transcripts, cached-failure
  signatures, and lessons. The fallback is
  now the first non-blank line (all-blank
  output still yields empty). Assertions
  added to
  `verify_outcome_line_picks_decisive_failure_line`
  RED->GREEN. Suites: 364 default / 397 http
  green (unchanged counts); release http
  build ok; mock bench with oracles OK then
  0/2. Dogfood cycle 488 recorded: calendar
  month printer CLI from scratch (tools 14,
  errors 0, tok 158702+30057, cached 88408)
  — PASS vs a hidden oracle checker (agent
  suite 29 green). Scorecard: 481/489
  projects.
- Display summaries skip blank first lines:
  mapped from compaction guidance (primary
  compaction docs, fetched this cycle) —
  summaries must retain what later turns
  need. `first_line` took the literal first
  line, so blank-leading shell/tool output
  produced empty transcript entries and
  empty lesson-detail snippets everywhere
  it is used. It now returns the first
  non-blank line (same 200-char quantified
  cap; all-blank input still yields empty).
  Assertions added to
  `first_line_caps_long_lines` RED->GREEN.
  Suites: 364 default / 397 http green
  (unchanged counts); release http build
  ok; mock bench with oracles OK then 0/2.
  Dogfood cycle 489 recorded: unit-conversion
  CLI from scratch (tools 12, errors 0, tok
  115006+33321, cached 64776) — PASS vs a
  hidden Fraction oracle checker (agent
  suite 32 green). Scorecard: 482/490
  projects.
- Oversized decisive lines window at the
  marker: mapped from compaction guidance
  (primary compaction docs, fetched this
  cycle) — summaries must retain what later
  turns need. A decisive line longer than
  the segment cap kept only its prefix, so
  long JSON/log lines with the marker deep
  inside showed none of it. The kept segment
  now windows around the first marker
  occurrence (cap/4 lead-in, clamped to the
  line), with identical cap and elision
  accounting; applies to every
  `decisive_middle_segment` consumer
  including shell readbacks. Test
  `compaction_oversized_decisive_line_windows_around_marker`
  RED->GREEN. Suites: 365 default / 398 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 490
  recorded: readability-metrics CLI from
  scratch (tools 10, errors 0, tok
  96481+25666, cached 47100) — PASS vs a
  hidden Fraction oracle checker (agent
  suite 24 green). Scorecard: 483/491
  projects.
- Oversized windows anchor by tier: mapped
  from compaction guidance (primary
  compaction docs, fetched this cycle) —
  summaries must retain what later turns
  need. The oversized-line window from
  cycle 490 anchored at the earliest
  marker substring of any tier, so a
  `todolist` mention early in a long line
  could pull the kept window away from the
  real ERROR marker deep in the same line.
  Marker search now returns positions from
  the same tier machinery (`decisive_marker_pos`:
  earliest strong-token occurrence wins,
  weak tokens only when no strong marker
  exists), shared by segment picking and
  verify outcome selection. Test
  `compaction_oversized_line_windows_at_strong_marker_not_weak`
  RED->GREEN. Suites: 366 default / 399 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 491
  recorded: Morse-code translator CLI from
  scratch (tools 5, errors 0, tok
  32687+14797, cached 17860) — PASS vs a
  hidden oracle checker (agent suite 44
  green; one oracle table typo corrected and
  rerun). Scorecard: 484/492 projects.
- Decisive sub-tiers rank panic/assert last:
  mapped from compaction guidance (primary
  compaction docs, fetched this cycle) —
  summaries must retain what later turns
  need. Within the strong tier,
  `panic`/`assert` matched as substrings, so
  benign preamble lines ("assertions
  enabled") ranked beside real `ERROR:`
  token lines and could mask them in both
  segment picking and verify outcome
  selection. Tiers are now 3 (strong token)
  > 2 (panic/assert substring) > 1 (weak),
  and `decisive_marker_pos` mirrors that
  order for oversized-line windows.
  Assertions added to
  `compaction_decisive_segment_prioritizes_strong_signals`
  and `verify_outcome_line_prefers_strong_over_benign_mentions`
  RED->GREEN. Suites: 366 default / 399 http
  green (unchanged counts); release http
  build ok; mock bench with oracles OK then
  0/2. Dogfood cycle 492 recorded: seeded
  dice-notation roller CLI from scratch
  (tools 18, errors 2, tok 228441+38608,
  cached 121372) — PASS vs a hidden oracle
  checker (agent suite 31 green).
  Scorecard: 485/493 projects.
- Notes unchecked counts the full read: mapped
  from long-running harness guidance
  (primary engineering post, fetched this
  cycle) — a fresh session reads the feature
  list to choose the highest-priority
  remaining work, so the remaining count
  must be true. The checklist count was
  taken on the head+tail excerpt, so
  unchecked items elided in the middle
  vanished (only the first was surfaced),
  understating remaining work in the resume
  plan, the finish deferral, and doctor.
  Counts now come from the full capped read
  via shared `load_notes`; a read truncated
  at the 256KiB cap is a stated lower bound
  (`N+` in plan/doctor, `at least N` in the
  deferral). Test
  `notes_unchecked_count_includes_elided_middle_items`
  RED->GREEN. Suites: 367 default / 400 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 493
  recorded: Roman-numeral converter CLI from
  scratch (tools 7, errors 0, tok
  58324+18891, cached 49184) — PASS vs a
  hidden oracle checker (agent suite 17
  green). Scorecard: 486/494 projects.
- README excerpt preserves the tail: mapped
  from context-engineering guidance (primary
  engineering post, fetched this cycle) —
  compaction should maximize recall of what
  later turns need. The workspace-map README
  excerpt was a 2,000-byte head-only read
  plus head truncate, so a long README's
  tail (often usage/setup detail) never
  reached the first context at all. The
  README is now read through a bounded
  32KiB probe window and excerpted
  head+tail within the same 2,000-char
  budget; reads past the window are marked
  (`read capped at 32768 bytes`) instead of
  presenting the window's tail as the
  file's tail, and the final 6,000-char
  orientation cap is head+tail too so it
  cannot slice the preserved tail back off.
  Test `workspace_map_readme_excerpt_preserves_tail`
  RED->GREEN. Suites: 368 default / 401 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 494
  recorded: ISBN validator/converter CLI from
  scratch (tools 8, errors 0, tok
  60363+14071, cached 51476) — PASS vs a
  hidden oracle checker (agent suite 28
  green). Scorecard: 487/495 projects.
- Paged reads disclose past-EOF pages:
  mapped from tool-design guidance (primary
  agent-engineering post, fetched this
  cycle) — tools should be poka-yoke: hard
  to misuse and unambiguous. An empty paged
  read at offset>0 returned a bare empty
  string, indistinguishable from an empty
  file, so the model could loop paging an
  empty result. Both read surfaces now
  return a shared `read_page_eof_marker`
  (no characters at offset=N; file empty or
  offset at/past end; re-read with
  offset=0), stating only what the page
  proves. Assertions extended in
  `read_pages_disclose_more_available` and
  `tools_call_executes_readonly_and_gates_mutations`
  RED->GREEN. Suites: 368 default / 401 http
  green (unchanged counts); release http
  build ok; mock bench with oracles OK then
  0/2. Dogfood cycle 495 recorded:
  hand-rolled base64 codec CLI (no
  base64/binascii import, AST-verified)
  from scratch (tools 14, errors 0, tok
  121947+18371, cached 92376) — PASS vs a
  hidden oracle checker (agent suite 25
  green; two checker bugs corrected and
  rerun, agent correct). Scorecard: 488/496
  projects.
- Resume plan states lessons-unloaded state:
  mapped from Reflexion (arXiv:2303.11366,
  fetched this cycle) — reflective text
  only helps later trials if it is actually
  carried into them. Doctor already
  distinguished missing / empty /
  jailed-out configured lessons, but the
  run plan was silent when configured
  lessons yielded nothing, so the operator
  believed episodic memory was active when
  it was not. The plan now states
  `Lessons configured but nothing loaded:
  <path> (<state>)`, with the classification
  extracted to shared `lessons_unloaded_state`
  used by both surfaces; lessons-off stays
  silent and loaded lessons keep their line.
  Test `resume_plan_states_lessons_unloaded_state`
  RED->GREEN. Suites: 369 default / 402 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 496
  recorded: multi-file bugfix in a synthetic
  repo (tools 9, errors 0, tok 31224+3348,
  cached 20652) — PASS vs hidden oracles
  (visible suite 5 failures to 10/10 green,
  tests untouched). Scorecard: 489/497
  projects.
- Identical failures get a counted steer:
  mapped from ReAct (arXiv:2210.03629,
  fetched this cycle) — reasoning traces
  help the agent handle exceptions instead
  of repeating calls. Autobuild advised
  "change approach on ERROR" in prose only:
  the loop would re-execute the exact same
  failing call turn after turn with no
  programmatic signal. When the identical
  name+arguments call ERRORs again, the
  result now appends a hint stating it has
  now failed N times with the same
  arguments and to change approach; the
  first failure is unchanged, a success
  with the same signature clears the count,
  and the steer is feedback only (never a
  refusal, so state-changing retries still
  run). Test `identical_failing_calls_get_repeat_steer`
  RED->GREEN. Suites: 370 default / 403 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 497
  recorded: terminal diagnosis of a broken
  reporting pipeline (tools 8, errors 0, tok
  23127+2885, cached 19884) — PASS vs a
  hidden checker (wrapper exit 127 and wrong
  totals diagnosed; both invocation modes
  verified). Scorecard: 490/498 projects.
- Django verdicts are last-match-wins:
  mapped from SWE-bench (arXiv:2310.06770,
  fetched this cycle) — resolution is judged
  by per-test FAIL_TO_PASS/PASS_TO_PASS
  verdicts in an execution environment, so
  verdict extraction must not let stale
  entries outvote final ones. JUnit parsing
  already documents last-entry-wins for
  repeated testcases, but the Django label
  check took the FIRST regex match: a
  duplicated or rerun label whose final
  verdict was FAIL still passed on an
  earlier ok. `django_labels_all_passed`
  now takes the final verdict per label.
  Test `test_repeated_label_last_verdict_wins`
  RED->GREEN; bench unit tests 44 -> 45
  green. Rust suites: 370 default / 403 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 498
  recorded: stdlib HTTP JSON API server from
  scratch (tools 9, errors 0, tok
  78002+17736, cached 66196) — PASS vs a
  hidden checker over real HTTP (agent suite
  40 green). Scorecard: 491/499 projects.
- Shell readback labels the stderr section:
  mapped from Terminal-Bench (task-suite
  README, fetched this cycle) — agents work
  in real terminal environments where
  stdout/stderr provenance matters. Autobuild
  merged stdout and stderr captures raw:
  with no trailing newline on stdout, stderr
  glued onto the last stdout line, and
  either way the model could not tell which
  lines were diagnostics. The merged result
  now inserts a `[stderr]` marker line
  (newline-separated) before stderr content;
  stdout-only results are byte-unchanged.
  Test `shell_readback_labels_stderr_section`
  RED->GREEN. Suites: 371 default / 404 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 499
  recorded: strict CSV statistics CLI from
  scratch (tools 5, errors 0, tok
  29492+17765, cached 23608) — PASS vs a
  hidden oracle checker (agent suite 22
  green). Scorecard: 492/500 projects.
- Failure-threshold guardrail refuses the
  4th identical failure: mapped from
  guardrail guidance (primary agents guide,
  fetched this cycle) — layered safeguards
  include tool risk ratings and human
  intervention when failure thresholds are
  exceeded. The counted repeat steer
  (cycle 497) warned at failures 2-3 but
  the loop kept executing the identical
  call forever, burning turns and repeating
  shell side effects. Once the exact
  name+arguments signature has failed 3
  times, further identical calls are refused
  (not executed) with the remedy named;
  any successful edit/write/append or
  non-exploratory shell run clears the
  counts, so a legitimate retry after the
  state changed still executes. Test
  `identical_call_refused_after_three_failures_until_state_changes`
  RED->GREEN. Suites: 372 default / 405 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 500
  recorded: Markdown-to-HTML static-site
  generator from scratch (tools 5, errors 0,
  tok 37567+14359, cached 29496) — PASS vs a
  hidden oracle checker (agent suite 26
  green). Scorecard: 493/501 projects.
- Headline discloses repeat consistency:
  mapped from eval guidance (primary evals
  post, fetched this cycle) — pass@1 alone
  hides run-to-run variance; pass@k and
  pass^k diverge as trials accumulate. The
  official headline showed only trial-1
  rates, with repeat trials buried in the
  per-record table. `repeat_consistency_by_agent`
  now aggregates deduped (last-wins per
  trial) repeat trials per agent — instances
  with >1 trial, all-pass and any-pass
  counts as raw counts (trials per instance
  vary, so no fixed-k rate is claimed) —
  appended to each headline line. Real data:
  autobuild all-pass 11/32, any-pass 19/32;
  frontier CLI 7/32 and 28/32; trial-1 rates
  unchanged (58/176 vs 58/175).
  `comparison.md` regenerated (2-line diff).
  Tests RED->GREEN; bench unit tests 45 ->
  47 green. Rust suites: 372 default / 405
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 501 recorded: README generated from
  code (tools 5, errors 0, tok 31197+8071,
  cached 24760) — PASS vs a hidden checker
  (source hash unchanged, all fenced examples
  executed). Scorecard: 494/502 projects.
- Compaction never grows a result: mapped
  from context-editing guidance (primary
  provider docs, fetched this cycle) —
  tool-result clearing replaces old results
  with placeholders to free context, and a
  minimum-clearing threshold keeps edits
  worthwhile. Autobuild's proactive
  compaction compacted any older result
  over 240 chars to a 240 budget, but the
  quantified elision marker adds ~30 chars,
  so a 250-char result came out larger than
  the original — clearing that grows
  context. `compact_messages` now keeps the
  candidate only when strictly smaller;
  large results still compact. Test
  `proactive_compaction_never_grows_a_tool_result`
  RED->GREEN. Suites: 373 default / 406 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 502
  recorded: JSON path extraction CLI from
  scratch (tools 10, errors 0, tok
  81330+23986, cached 40072) — PASS vs a
  hidden oracle checker (agent suite 57
  green; two checker fixture bugs corrected
  and rerun). Scorecard: 495/503 projects.
- Tool descriptions document current
  contracts: mapped from tool-use guidance
  (primary provider docs, fetched this
  cycle) — the model chooses tools from
  descriptions, so boundaries and result
  shapes must be stated there. Three had
  drifted: `edit_file` never stated its
  approval requirement (write/append did),
  `run_shell` did not mention the `[stderr]`
  section marker (cycle 499), and
  `read_file` did not mention the past-end
  no-characters marker (cycle 495). All
  three descriptions now state them; the MCP
  tool list inherits the same text.
  Assertions extended in
  `tool_definitions_document_boundaries`
  RED->GREEN. Suites: 373 default / 406 http
  green (unchanged counts); release http
  build ok; mock bench with oracles OK then
  0/2. Dogfood cycle 503 recorded: typed
  INI-to-JSON converter CLI from scratch
  (tools 7, errors 0, tok 47818+12643,
  cached 39200) — PASS vs a hidden oracle
  checker (agent suite 24 green).
  Scorecard: 496/504 projects.
- Verification reminder scales with budget:
  mapped from Plan-and-Solve (arXiv:2305.04091,
  fetched this cycle) — dividing work into
  planned subtasks addresses missing-step
  errors; steering must actually fire at
  every budget scale. The mid-run
  verification reminder was gated on absolute
  turn 12, so under small budgets (bench runs
  use 10 turns) it never fired at all. It now
  fires once at turn min(12, max_turns/2),
  only outside the final-verification window;
  the default 50-turn behavior is unchanged.
  Scenario extended in
  `budget_and_final_phase_nudges_fire_once`
  RED->GREEN. Suites: 373 default / 406 http
  green (unchanged counts); release http build
  ok; mock bench with oracles OK then 0/2.
  Dogfood cycle 504 recorded: human-duration
  parser/formatter CLI from scratch (tools 13,
  errors 0, tok 73558+20437, cached 37140) —
  PASS vs a hidden Fraction oracle checker
  (agent suite 20 green). Scorecard: 497/505
  projects.
- Resume discloses unanswered turns:
  mapped from harness best-practices
  (primary provider docs, fetched this
  cycle) — fresh sessions must know what
  the previous session could not see,
  including work that never got an answer.
  A stored session ending mid-turn leaves
  an unpaired trailing user entry that
  pairing dropped silently; the resume
  label counted only entries beyond the
  load window. `seed_history` now counts
  user entries no assistant reply followed
  into `seeded_dropped_unanswered` (reset by
  `/clear`), rendered in both the
  model-facing resume label and the plan
  line. Test
  `resume_discloses_unanswered_trailing_user_turn`
  RED->GREEN. Suites: 374 default / 407 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 505
  recorded: focus-session planner CLI from
  scratch (tools 5, errors 0, tok
  35149+12361, cached 24388) — PASS vs a
  hidden oracle checker (agent suite 37
  green; one checker syntax typo corrected
  and rerun). Scorecard: 498/506 projects.
- Compaction waits for worthwhile savings:
  mapped from context-editing guidance
  (primary provider docs, fetched this
  cycle) — clearing should meet a minimum
  saving so cache invalidation is paid for.
  Proactive compaction mutated earlier tool
  results whenever any elder exceeded 240
  chars, even when the total saving was a
  few dozen chars — churn that breaks stable
  prompt prefixes for almost no gain.
  `compact_messages` now computes shrink
  candidates first and applies them
  all-at-once only when cumulative savings
  reach 512 chars; below the bar messages are
  untouched and clearing retries next turn
  with more elders. Deep/aggressive paths
  (acute context pressure) are unchanged.
  Test `proactive_compaction_waits_for_worthwhile_savings`
  RED->GREEN. Suites: 375 default / 408 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 506
  recorded: leveled log-filter CLI from
  scratch (tools 7, errors 0, tok
  63331+22992, cached 52768) — PASS vs a
  hidden oracle checker (agent suite 58
  green; one checker harness bug corrected
  and rerun). Scorecard: 499/507 projects.
- MCP instructions name append gating:
  mapped from MCP tool guidance (primary
  protocol docs, fetched this cycle) — tool
  lists must describe behavior faithfully
  and deterministically. The initialize
  `instructions` still said "Write/edit
  require the server auto_approve config":
  append (added cycle 375) is gated
  identically and tools/list already
  disclosed all three, but the server-level
  guidance lagged. It now reads
  "Write/edit/append require...". Assertions
  extended in
  `initialize_includes_server_title_and_instructions`
  and `tools_list_discloses_mcp_gating`
  (exactly 3 auto_approve disclosures)
  RED->GREEN. Suites: 375 default / 408 http
  green (unchanged counts); release http
  build ok; mock bench with oracles OK then
  0/2. Dogfood cycle 507 recorded: greedy
  word-wrap CLI from scratch (tools 5,
  errors 0, tok 33379+15393, cached 24504) —
  PASS vs a hidden oracle checker (agent
  suite 75 green). Scorecard: 500/508
  projects.
- OpenRouter sticky session_id: mapped
  from provider caching docs (primary
  provider docs, fetched this cycle) — a
  stable session_id pins multi-turn
  requests to one upstream provider so
  prefix caches stay warm, instead of
  relying on opening-message hashing (and
  sticky routing only activating after a
  cache hit). The http payload now sends a
  per-process session_id only when the
  endpoint host parses to exactly
  openrouter.ai (userinfo/port aware);
  lookalike hosts and every other endpoint
  keep the historical payload byte-identical.
  Test `openrouter_session_id_is_host_gated_and_stable`
  RED->GREEN, plus a capture assertion that
  localhost payloads carry no session_id.
  Suites: 376 default / 409 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 508
  recorded: exact-rational temperature
  converter CLI from scratch (tools 5,
  errors 0, tok 35625+15690, cached 22596) —
  PASS vs a hidden Fraction oracle checker
  (agent suite 22 green). Scorecard: 501/509
  projects.
- Undo reports skipped restores by name:
  mapped from checkpointing guidance
  (primary provider docs, fetched this
  cycle) — restores warn "restored, but
  skipped N files" for paths they cannot
  restore. Autobuild's undo silently
  dropped failed restores from the restored
  list, and an all-failed frame read as
  "nothing to undo". New
  `undo_last_turn_report` returns
  (restored, skipped) with the legacy
  `undo_last_turn` delegating; REPL `/undo`
  and counted `/undo N` print the skipped
  warning (names clipped at 200 chars).
  Test `undo_report_names_skipped_restores`
  RED->GREEN. Suites: 377 default / 410 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 509
  recorded: Rust Caesar-cipher CLI from
  scratch (tools 9, errors 0, tok
  78590+38310, cached 50068) — PASS vs a
  hidden oracle checker (cargo test 15
  green). Scorecard: 502/510 projects.
- Effectively-empty checkers refuse at
  startup: mapped from task-format guidance
  (primary task-framework docs, fetched
  this cycle) — a task is instruction +
  environment + test script, and the test
  script must actually test. Startup already
  refused zero-byte check.py, but a
  whitespace/comment-only or docstring-only
  checker (size > 0) exits 0 in Python and
  would pass every agent vacuously.
  `checker_effectively_empty` AST-parses the
  checker and refuses those forms by name at
  startup; unparseable files keep the old
  fail-at-checker-stage behavior. New
  `CheckerEmptinessTests` RED->GREEN; bench
  unit tests 47 -> 51 green. Rust suites:
  377 default / 410 http green; mock bench
  with oracles OK then 0/2. Dogfood cycle 510
  recorded: exact-decimal grade calculator
  CLI from scratch (tools 6, errors 0, tok
  41821+13358, cached 32684) — PASS vs a
  hidden Fraction oracle checker (agent
  suite 33 green). Scorecard: 503/511
  projects.
- Every schema property is described:
  mapped from define-tools guidance
  (primary provider docs, fetched this
  cycle) — the good-example tool describes
  every parameter; undescribed ones leave
  the model guessing. Three properties were
  bare: `edit_file.path`, `edit_file.replace`,
  and `grep.pattern`. They now carry
  descriptions (workspace-relative path;
  text substituted for the found text;
  literal case-sensitive string, not a
  regex), inherited by the MCP tool list
  from the same definitions. Assertions
  extended in `tool_definitions_document_boundaries`
  RED->GREEN. Suites: 377 default / 410 http
  green (unchanged counts); release http
  build ok; mock bench with oracles OK then
  0/2. Dogfood cycle 511 recorded:
  deterministic Hangman CLI from scratch
  (tools 5, errors 0, tok 27236+9018, cached
  20664) — PASS vs a hidden oracle checker
  (agent suite 27 green; one checker bracket
  typo corrected and rerun). Scorecard:
  504/512 projects.
- Resume discloses orphan replies: mapped
  from session-management guidance (primary
  provider docs, fetched this cycle) — a
  resumed session restores conversation
  state, so what pairing drops should be
  visible. Cycle 505 disclosed unanswered
  trailing user turns; the mirror case —
  assistant entries dropped because no user
  prompt preceded them (window-start
  artifacts, foreign transcripts) — vanished
  silently. `seed_history` now counts them
  into `seeded_dropped_orphans` (reset by
  `/clear`), rendered in the resume label
  and plan line. Test
  `resume_discloses_orphan_assistant_entries`
  RED->GREEN. Suites: 378 default / 411 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 512
  recorded: stateful inventory ledger CLI
  from scratch (tools 7, errors 0, tok
  56876+13432, cached 38572) — PASS vs a
  hidden stateful oracle checker (agent
  suite 50 green; two checker state bugs
  corrected and rerun). Scorecard: 505/513
  projects.
- Eval refuses verifier tamper surface:
  mapped from verifier guidance (primary
  task-framework docs, fetched this cycle)
  — verification should run in a separate
  environment the agent's filesystem cannot
  reach into. The official runner resets
  test-patch files before eval, but an agent
  patch ADDING a new auto-executed hook file
  (`conftest.py`, `sitecustomize.py`,
  `usercustomize.py`) not touched by the
  test patch survived into pytest and could
  monkeypatch the verifier itself. Such
  patches are now recorded unresolved with
  reason `verifier_tamper_surface` and the
  `tamper_files` list, skipping eval;
  hook files the test patch itself touches
  are exempt (reset and re-applied from the
  test patch). `tamper_files` is type-checked
  in both record validators like other
  fields. Tests RED->GREEN
  (`TamperSurfaceTests` + validator cases);
  bench unit tests 51 -> 54 green. Rust
  suites: 378 default / 411 http green; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 513 recorded: exact-cents loan
  amortization CLI from scratch (tools 8,
  errors 0, tok 64569+18779, cached 53908) —
  PASS vs a hidden Fraction oracle checker
  (agent suite 15 green). Scorecard: 506/514
  projects.
- Retrieval queries a dozen salient tokens:
  mapped from full-text ranking guidance
  (primary FTS5 docs, fetched this cycle)
  — BM25-style ranking only helps terms the
  query actually includes. `salient_tokens`
  capped at 6, so a precise identifier
  mentioned 7th or later in a long prompt
  was never queried at all (the late-token
  loss the cap-4 fix targeted, just moved).
  The cap is now 12; the scan stays
  single-pass and the 3,000-char output
  budget plus top-lines ranking still bound
  the result. Test
  `relevant_context_queries_tokens_beyond_the_sixth`
  RED->GREEN. Suites: 379 default / 412 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 514
  recorded: anagram solver CLI from scratch
  (tools 7, errors 0, tok 54786+13036, cached
  44192) — PASS vs a hidden Counter oracle
  checker (agent suite 24 green).
  Scorecard: 507/515 projects.
- Verification reminder survives a late
  first edit: mapped from deliberate
  problem-solving guidance (primary
  arXiv:2305.10601, fetched this cycle) —
  scheduled steering must fire when its
  precondition first holds, not only on one
  exact turn. The scaled reminder (cycle
  504) gated on turn equality, so a first
  mutation landing after the scheduled turn
  lost the reminder entirely. It now fires
  once at the first turn at/after
  min(12, max_turns/2) with a mutation,
  outside the final-verification window.
  Scenario extended in
  `budget_and_final_phase_nudges_fire_once`
  RED->GREEN. Suites: 379 default / 412 http
  green (unchanged counts); release http
  build ok; mock bench with oracles OK then
  0/2. Dogfood cycle 515 recorded:
  tic-tac-toe CLI from scratch (tools 5,
  errors 0, tok 31929+11999, cached 23736) —
  PASS vs a hidden board oracle checker
  (agent suite 32 green). Scorecard: 508/516
  projects.
- Empty results are explicit: mapped from
  tool-writing guidance (primary engineering
  post, fetched this cycle) — return only
  meaningful context, with token-bounded,
  clearly-signalled responses. `grep`
  already answered "(no matches)", but an
  empty listing returned a bare empty string
  and reading an empty file at offset 0
  returned "" — both indistinguishable from
  a failed or no-op call. Both surfaces now
  answer explicitly: `(no entries)` for an
  empty listing and a shared
  `read_empty_file_marker` ("file is empty
  (0 characters)") for an empty read.
  Test `empty_list_and_read_results_are_explicit`
  plus MCP assertions RED->GREEN. Suites:
  380 default / 413 http green; release http
  build ok; mock bench with oracles OK then
  0/2. Dogfood cycle 516 recorded:
  password-strength CLI from scratch (tools
  7, errors 0, tok 49151+14887, cached 40096)
  — PASS vs a hidden oracle checker (agent
  suite 38 green). Scorecard: 509/517
  projects.
- Effectively-empty oracles refuse by name:
  mapped from task-configuration guidance
  (primary task-framework docs, fetched
  this cycle) — a task package's components
  must be valid, not merely present. Cycle
  510 refused effectively-empty checkers at
  startup; the mirror defect remained in
  `verify_oracle`: a whitespace/comment-only
  `oracle.py` is_file()-passes, does nothing,
  and surfaces misleadingly as "oracle
  solution failed its checker" after burning
  the negative/positive checker runs. It now
  refuses by name (`oracle.py is effectively
  empty`) before either control. Test
  `test_effectively_empty_oracle_refused_by_name`
  RED->GREEN; bench unit tests 54 -> 55
  green. Rust suites: 380 default / 413 http
  green; mock bench with oracles OK then
  0/2. Dogfood cycle 517 recorded:
  Mastermind scoring CLI from scratch (tools
  5, errors 0, tok 34407+11086, cached 25528)
  — PASS vs a hidden oracle checker (agent
  suite 31 green; one checker pool bug
  corrected and rerun). Scorecard: 510/518
  projects.
- Retry-After parses asctime dates: mapped
  from provider error guidance (primary
  provider docs, fetched this cycle) —
  follow Retry-After when present, with
  exponential backoff only as fallback.
  `parse_retry_after` handled delay-seconds,
  fractional seconds, IMF-fixdate and
  RFC 850 dates, but not the third RFC 9110
  HTTP-date form (asctime: `Sun Nov  6
  08:51:07 1994`, space-padded day, no GMT
  suffix): such headers silently fell back
  to 2s/8s exponential, often retrying far
  earlier than the server asked. The parser
  now handles asctime with separator,
  weekday, month, and exact-length
  validation. Assertions extended in
  `retry_after_parses_seconds_fraction_and_http_dates`
  RED->GREEN (one expected value corrected
  during development: Nov 16 is +864000s
  from the test's Nov 6 "now"). Suites: 380
  default / 413 http green (unchanged
  counts); release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 518
  recorded: run-length codec CLI from
  scratch (tools 6, errors 0, tok
  38340+12280, cached 29484) — PASS vs a
  hidden oracle checker (agent suite 32
  green). Scorecard: 511/519 projects.
- Empty results aggregate to zero: mapped
  from multi-step reward guidance (primary
  task-framework docs, fetched this cycle)
  — missing/empty verifier results count as
  zero, never as the stored claim.
  `compare.py` recomputes aggregates from
  records, but an explicitly empty `results`
  list was falsy and fell back to trusting
  stored summary fields wholesale. Extracted
  `aggregate_results(data)`: present-but-empty
  aggregates to zero; only absent `results`
  (legacy files) uses the summary fallback.
  Tests RED->GREEN (`AggregateResultsTests`);
  bench unit tests 55 -> 58 green; comparison
  regenerated byte-identical. Rust suites:
  380 default / 413 http green; mock bench
  with oracles OK then 0/2. Dogfood cycle 519
  recorded as FAIL (tools 5, errors 0, tok
  36550+12682, cached 26680): blackjack CLI
  matched the hidden oracle on all hand
  valuation behavior, but its invalid-card
  message interpolates the offending token
  instead of the spec's literal
  `invalid value: card` — sole deviation,
  recorded honestly. Scorecard: 511/520
  projects.
- Reads survivor dedupes by file, named:
  mapped from context-window guidance
  (primary provider docs, fetched this
  cycle) — after compaction the most recent
  files come back by name, as text or path
  reference. Autobuild's reads survivor
  deduped by content and carried no
  filenames: two pages of one file wasted
  two of five slots, and resurfaced text was
  unattributed. `recent_reads_block` now
  correlates results to their `read_file`
  call via tool_call_id, keeps only the most
  recent result per normalized path, and
  headers each entry `--- <path>` like the
  edited-files survivor (unmapped results
  keep content dedupe). Test
  `recent_reads_survivor_dedupes_by_file_and_names_paths`
  RED->GREEN (survivor-refresh test updated
  to the named-header separator). Suites:
  381 default / 414 http green; release http
  build ok; mock bench with oracles OK then
  0/2. Dogfood cycle 520 recorded: Sudoku
  validator CLI from scratch (tools 5,
  errors 0, tok 30037+11628, cached 16184) —
  PASS vs a hidden oracle checker (agent
  suite 23 green). Scorecard: 512/521
  projects.
- Read-only tools say non-destructive:
  mapped from the MCP tools specification
  (primary protocol docs, fetched this
  cycle) — annotations drive client
  confirmation UX, and omitted hints take
  spec defaults (destructive=true,
  idempotent=false). The read-only tools
  (list/read/grep) omitted both, so clients
  could prompt-confirm read-only calls as
  destructive. They now carry
  `destructiveHint:false` and
  `idempotentHint:true` explicitly; counts
  in `tools_list_carries_behavior_annotations`
  updated RED->GREEN. Suites: 381 default /
  414 http green (unchanged counts); release
  http build ok; mock bench with oracles OK
  then 0/2. Dogfood cycle 521 recorded:
  ten-pin bowling scorer CLI from scratch
  (tools 10, errors 0, tok 79989+26165,
  cached 68104) — PASS vs a hidden oracle
  checker (agent suite 24 green; one invalid
  handcrafted checker case corrected and
  rerun). Scorecard: 513/522 projects.
- Plan surfaces the hypothesis line: mapped
  from Self-Refine (arXiv:2303.17651,
  fetched this cycle) — iterative refinement
  needs the feedback/hypothesis visible in
  the trace. The visible plan showed only
  the first content line of each tool-call
  reply, so a preamble line ("Looking at
  the parser now.") displaced the actual
  hypothesis the prompt asks for. The Plan
  entry now prefers the first line that
  mentions a hypothesis (bounded by the
  existing 200-char quantified first-line
  cap); replies without one keep first-line
  behavior. Test
  `stated_hypothesis_on_later_line_appears_in_plan`
  RED->GREEN. Suites: 382 default / 415 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 522
  recorded: Yahtzee category scorer CLI from
  scratch (tools 8, errors 0, tok
  62471+12605, cached 50848) — PASS vs a
  hidden oracle checker (agent suite 27
  green). Scorecard: 514/523 projects.
- Records carry the P2P denominator:
  mapped from evaluation best practices
  (primary provider docs, fetched this
  cycle) — define success criteria and
  metrics up front, logged reproducibly.
  Official records stored `p2p_sampled`
  (the first <=10 PASS_TO_PASS tests run)
  but not the PASS_TO_PASS total, so the
  sampled fraction behind every resolved
  verdict was unrecoverable from published
  records. `run_official` now records
  `p2p_total` (via `p2p_total_for`) beside
  the sampled count, and both record
  validators type-check it (int >= 0) like
  other fields; legacy records without it
  still load (field optional). Tests
  RED->GREEN; bench unit tests 58 -> 59
  green; comparison regenerated
  byte-identical. Rust suites: 382 default /
  415 http green; mock bench with oracles OK
  then 0/2. Dogfood cycle 523 recorded:
  Wordle feedback CLI from scratch (tools 6,
  errors 0, tok 41297+20333, cached 32812) —
  PASS vs a hidden oracle checker (agent
  suite 21 green). Scorecard: 515/524
  projects.
- Lesson detail bounded at the sink:
  mapped from memory guidance (primary
  provider docs, fetched this cycle) —
  memory loaded every session must stay
  concise; index writes near the limit get
  reminders because past-limit content is
  dropped on load. `append_lesson`
  truncated the task field at the sink
  (120 chars) but left detail unbounded —
  call sites happen to truncate, the sink
  itself did not, so one long detail could
  bloat every future excerpt. Detail is now
  capped at 320 chars at the sink (after
  key-scrubbing) with a quantified
  single-line marker. Test
  `append_lesson_bounds_detail_at_sink`
  RED->GREEN. Suites: 383 default / 416 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 524
  recorded: hexdump formatter CLI from
  scratch (tools 7, errors 0, tok
  44355+8903, cached 29228) — PASS vs a
  hidden oracle checker (agent suite 18
  green). Scorecard: 516/525 projects.
- Eval refuses agent-created symlinks:
  mapped from separate-verifier guidance
  (primary task-framework docs, fetched
  this cycle) — artifacts are sanitized:
  setuid bits cleared and symlinks skipping
  outside-pointing links blocked, because
  an uploaded symlink can make the verifier
  compare a reference against itself.
  `tamper_surface_files` now also flags
  patch files CREATED as symlinks (new file
  mode 120000) not touched by the test
  patch, recorded unresolved with reason
  `verifier_tamper_surface` beside hook
  files; order-preserving dedupe across both
  classes. Tests
  `test_new_symlink_files_flagged` and
  `test_symlink_in_test_patch_exempt`
  RED->GREEN; bench unit tests 59 -> 61
  green; comparison regenerated
  byte-identical. Rust suites: 383 default /
  416 http green; mock bench with oracles OK
  then 0/2. Dogfood cycle 525 recorded:
  Lights-Out toggle CLI from scratch (tools
  6, errors 0, tok 35766+8858, cached 28460)
  — PASS vs a hidden oracle checker (agent
  suite 26 green). Scorecard: 517/526
  projects.
- Budget reminder scales with budget:
  mapped from least-to-most decomposition
  guidance (arXiv:2205.10625, fetched this
  cycle) — decomposed subtasks are solved
  in sequence, so steering checkpoints must
  scale with the sequence length. The
  "edit before more exploration" reminder
  gated on absolute turn >= 4, so under
  max_turns <= 4 it never fired. It now
  fires at min(4, max_turns/2), never on the
  final turn or a 1-turn run; default and
  long-budget timing (turn 4) unchanged.
  Tiny-budget scenario added to
  `budget_and_final_phase_nudges_fire_once`
  RED->GREEN. Suites: 383 default / 416 http
  green (one transient http billing-pair
  failure on the first full run, green
  targeted and on full rerun); release http
  build ok; mock bench with oracles OK then
  0/2. Dogfood cycle 526 recorded: Connect
  Four evaluator CLI from scratch (tools 5,
  errors 0, tok 30709+16088, cached 22968) —
  PASS vs a hidden oracle checker (agent
  suite 18 green). Scorecard: 518/527
  projects.
- Retrieval matches case-insensitively:
  mapped from full-text search guidance
  (primary FTS5 docs) — FTS5 searches are
  case-independent by default; Autobuild
  retrieval prefetch was case-sensitive and
  its plain-token eligibility required
  all-alphabetic tokens. Prompt `oauth2`
  therefore missed `def OAuth2()`, and
  digit-bearing identifiers (`oauth2`,
  `html5parser`) were never salient at all.
  `token_occurrences` and `definition_bonus`
  now match on lowercased line/token, and
  plain eligibility accepts letter-starting
  alphanumeric tokens; term-boundary rules
  are unchanged (`oauth2` inside
  `OAuth2Login` still does not match), and
  the grep tool stays case-sensitive.
  Test `relevant_context_matches_tokens_case_insensitively_and_with_digits`
  RED->GREEN (fixture expectation corrected
  during development: term-boundary
  rejection of the suffixed identifier is by
  design). Suites: 384 default / 417 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle 527
  recorded: Vigenere cipher CLI from scratch
  (tools 11, errors 0, tok 80035+15982,
  cached 58760) — PASS vs a hidden oracle
  checker (agent suite 21 green).
  Scorecard: 519/528 projects.
- Incoherent bench flags refuse by name:
  mapped from regrade guidance (primary
  task-framework docs, fetched this cycle)
  — regrading reruns only the verifier
  against recorded outputs, with named
  requirements. `--regrade-out` without
  `--regrade` was silently ignored (main
  fell through to a normal cohort run and
  wrote nothing to the requested path), and
  `--verify-oracles` combined with
  `--regrade` was silently ignored (the
  regrade branch returns first), implying
  oracle checks that never happened. Both
  now raise named SystemExits at startup.
  Tests `test_regrade_out_without_regrade_refused`
  and `test_verify_oracles_with_regrade_refused`
  RED->GREEN; bench unit tests 61 -> 63
  green. Rust suites: 384 default / 417 http
  green; mock bench with oracles OK then
  0/2. Dogfood cycle 528 recorded:
  Battleship fleet validator CLI from
  scratch (tools 8, errors 0, tok
  59990+18689, cached 39468) — PASS vs a
  hidden oracle checker (agent suite 31
  green). Scorecard: 520/529 projects.
- Grep/retrieval disclose pruned dirs:
  mapped from cursor pagination guidance
  (primary protocol docs, fetched this
  cycle) — a page must account for what
  the result set excludes, or clients infer
  completeness. The workspace walk prunes
  `target/`, `.git/`, `__pycache__/`, and
  `.autobuild/`, but that was the one
  exclusion with no accounting: a needle
  living only under `target/` reported a
  clean no-matches. `walk_files_capped`
  now returns a pruned-entry count; grep
  appends a `[skipped N pruned entrie(s)…]`
  marker and retrieval mirrors it in its
  head skip accounting, naming the remedy
  (pass an explicit path). Tests
  `grep_marks_pruned_directories` and
  `relevant_context_discloses_pruned_dirs`
  RED->GREEN. Suites: 386 default / 419 http
  green (one transient http billing failure
  on the first full run, green targeted and
  on full rerun); release http build ok;
  mock bench with oracles OK then 0/2.
  Dogfood cycle 529 recorded: EAN-13
  barcode CLI from scratch (tools 6,
  errors 0, tok 32603+12573, cached 24120) —
  PASS vs a hidden oracle checker (agent
  suite 19 green). Scorecard: 521/530
  projects.
- `--tasks` refuses to combine with
  `--regrade`: mapped from the SWE-bench
  harness docs (primary repo README,
  fetched this cycle) — results are keyed
  by run/instance identity and cache reuse
  is explicit, never silently broadened.
  Regrade covers every record in the
  results file, so a `--tasks` selection
  combined with `--regrade` was silently
  ignored: an operator expecting a scoped
  regrade regraded the whole file. It now
  refuses by name beside the cycle-528
  guards. (The audit hypothesis that
  duplicate `--tasks` ids were accepted
  was checked and disproved — already
  refused.) Test
  `test_tasks_with_regrade_refused`
  RED->GREEN; bench unit tests 63 -> 64
  green. Rust suites unchanged: 386
  default / 419 http green; release http
  build ok; mock bench with oracles OK
  then 0/2. Dogfood cycle 530 recorded:
  CSV column-stats CLI from scratch
  (tools 7, errors 0, tok 54987+21116,
  cached 33952) — PASS vs a hidden oracle
  checker (agent suite 29 green).
  Scorecard: 522/531 projects.
- Grep gains opt-in `case_insensitive`:
  mapped from the primary ripgrep user
  guide (fetched this cycle), which lists
  `-i/--ignore-case` among the common
  search options. Retrieval prefetch
  already matched case-insensitively
  (cycle 527, FTS5-style), but the exact
  grep tool was case-sensitive only, so a
  model hunting `oauth2` for `def OAuth2`
  had to fall back to shell grep with its
  approval cost and no skip accounting.
  `grep_capped` now takes a
  `case_insensitive` flag (default false
  everywhere it already existed; the
  direct grammar stays case-sensitive);
  matching lowercases needle and line,
  and long-line windowing anchors on the
  case-shifted match via a char-position
  mapping that survives lowercasing
  expansions (U+0130). Strict
  `invalid_bool_arg` validation and
  closed-schema allowlists on the agent
  and MCP dispatchers; schema property
  and tool description updated. Tests
  `grep_case_insensitive_option`,
  `grep_tool_case_insensitive_argument`,
  and `grep_case_insensitive_tool`
  RED->GREEN. (Five audit hypotheses
  checked and disproved this cycle:
  append_file symlink following, provider
  object-form arguments, untrusted
  max_turns bounds, TUI wide-char width,
  dangling seeded tool calls.) Suites:
  389 default / 422 http green; release
  http build ok; mock bench with oracles
  OK then 0/2. Dogfood cycle 531
  recorded: SemVer CLI from scratch
  (tools 6, errors 0, tok 59712+27557,
  cached 47276) — PASS vs a hidden oracle
  checker (agent suite 30 green).
  Scorecard: 523/532 projects.
- Edit refuses no-op replaces: mapped
  from agent-computer-interface design
  guidance (SWE-agent paper, arXiv:
  2405.15793, fetched this cycle) —
  interface feedback should be truthful
  ground-truth signal, not false progress.
  An edit with `find == replace` changed
  nothing yet reported success, rewrote
  the file atomically, armed the verify
  gate, pushed an undo frame, and reset
  identical-failure counters. It is now
  refused by name before touching the
  filesystem (single and `replace_all`
  alike) at the shared `edit_replace`
  seam, covering agent dispatch, MCP
  edit, and the direct grammar; the file
  stays byte-identical. Test
  `edit_rejects_noop_replace` RED->GREEN.
  (Audit hypothesis checked and disproved
  this cycle: a blank `--verify` passing
  vacuously — `set()` trims it to empty
  and the gate checks `is_empty()`.)
  Suites: 390 default / 423 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 532
  recorded: HTTP JSON key-value server
  from scratch (tools 8, errors 0, tok
  73846+22242, cached 52000) — PASS vs a
  hidden live checker (agent suite 31
  green; checker-side fixture bug
  corrected with rerun). Scorecard:
  524/533 projects.
- `run_shell` gains per-call `timeout`:
  mapped from agent guidance (primary
  vendor engineering post on building
  effective agents, fetched this cycle) —
  agents need ground truth at each step
  with stopping conditions, and tools
  should be poka-yoked so mistakes are
  hard. The shell timeout existed only as
  a config knob, so a quick probe of a
  hanging command waited out the full
  configured 180s before ground truth
  arrived. Agent and MCP `run` now accept
  an optional `timeout` (seconds), strict-
  validated like other numeric args and
  clamped 1..=600 via the shared
  `shell_timeout_effective` helper (absent
  -> configured timeout; 0 clamps to 1,
  never unbounded). Schema property and
  tool description updated; the direct
  grammar keeps the config timeout. Tests
  `shell_timeout_effective_clamps`,
  `run_shell_tool_honors_timeout_argument`,
  and `run_honors_timeout_argument`
  RED->GREEN. Suites: 393 default / 426
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 533 recorded: cron next-fire
  evaluator CLI from scratch (tools 6,
  errors 0, tok 44636+25458, cached
  32824) — PASS vs a hidden brute-force
  oracle checker (agent suite 21 green).
  Scorecard: 525/534 projects.
- No-op write/append refusals: mapped
  from ACI design guidance (SWE-agent
  paper full text, fetched this cycle) —
  guardrails that discard invalid edits
  and give truthful per-turn feedback
  measurably hasten recovery (lint-
  guardrailed edits: 15.0 -> 18.0 resolve
  rate; repeated same-snippet edits are a
  named failure mode). Cycle 532 refused
  no-op edits; its siblings still
  reported false progress: `write_file`
  rewriting byte-identical content and
  `append_file` appending nothing both
  rewrote/created files, armed verify,
  pushed undo frames, and reset
  identical-failure counters. `write_file`
  now refuses when a regular target
  already contains exactly the content
  (equal-length gate, then byte compare;
  compare-read failures fall through to
  the real write), and `append_file`
  refuses empty content by name before
  creating anything — at the shared tools
  seam, covering agent dispatch, MCP, and
  direct grammar. Test
  `write_and_append_reject_noops`
  RED->GREEN (no existing test relied on
  identical rewrites). Suites: 394
  default / 427 http green; release http
  build ok; mock bench with oracles OK
  then 0/2. Dogfood cycle 534 recorded:
  Markdown-subset to HTML converter from
  scratch (tools 7, errors 0, tok
  88152+95365, cached 62076) — PASS vs a
  hidden oracle checker (agent suite 55
  green; checker-oracle italic-closer
  semantics corrected during development
  to the prompt-stated mechanical
  consequence — agent followed the stated
  example throughout). Scorecard:
  526/535 projects.
- Compare headline discloses agents with
  no trial-1 records: mapped from
  evaluation-reporting integrity (official
  harness identity-keyed results, cycles
  437/501/519 arc) — every evaluated
  identity in the record set must be
  accounted for in the headline. The
  headline loop iterated only
  `trial1_by_agent` keys, so an agent
  present in `official.json` solely via
  repeat trials (trial >= 2) vanished
  from the published comparison silently
  — no crash (`wilson` guards n=0), just
  a missing line in the denominator story.
  The loop now iterates every agent in
  the records and emits an explicit
  `no trial-1 records` disclosure line
  (repeat-trial consistency segment kept
  when applicable). Test
  `test_agent_without_trial1_disclosed_in_headline`
  RED->GREEN; bench unit tests 64 -> 65
  green; regenerating the real comparison
  is byte-identical (both current agents
  have trial-1 records). Rust suites
  unchanged: 394 default / 427 http
  green; mock bench with oracles OK then
  0/2. Dogfood cycle 535 recorded: JSON
  Pointer evaluator CLI from scratch
  (tools 17, errors 0, tok 195804+20378,
  cached 131392) — PASS vs a hidden RFC
  6901 oracle checker (agent suite 34
  green). Scorecard: 527/536 projects.
- `read_file` gains line-windowed reads:
  mapped from agent-computer-interface
  design (SWE-agent paper, fetched cycles
  532-534) — its file viewer presents a
  window of at most 100 lines and moves
  with scroll/goto line commands, because
  agents localize by line, not by counting
  characters through a file. Autobuild's
  paged read only offered char offsets, so
  reaching line 400 meant reading (and
  paying for) everything before it. Agent
  and MCP `read` now accept `line`
  (1-based): the streaming decoder was
  generalized behind a `WindowStart`
  enum (Chars/Lines) with char-offset
  behavior preserved bit-for-bit; past-end
  lines return a quantified marker (`no
  line N (file has T lines)`, T exact from
  the EOF scan); continuation markers
  suggest the next line; `offset>0`+`line`
  refuses by name; strict u64 validation;
  line reads bypass the offset-keyed read
  cache. Schema property added. Tests
  `read_line_range_windows_by_line`,
  `read_file_line_window_argument`, and
  `read_line_window_tool` RED->GREEN.
  Suites: 397 default / 430 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 536
  recorded: strict Base64 codec CLI from
  scratch (tools 8, errors 0, tok
  56697+22982, cached 45344) — PASS vs a
  hidden oracle checker (agent suite 29
  green; checker-side fixture bug
  corrected with rerun). Scorecard:
  528/537 projects.
- `grep` gains context lines: mapped from
  search-interface guidance (primary
  search-tool user guide lists
  `--context` among common options;
  agent-search designs show matches with
  surrounding lines, fetched cycles
  531-534) — inspecting a hit meant a
  follow-up read round-trip for its
  surroundings, and edit anchors need
  those lines anyway. Agent and MCP grep
  accept `context` (default 0 = historical
  matches-only, clamped 0..=10 via
  `grep_context_effective`): matches keep
  `path:line:` style, context lines take
  `path-line-` separators with head-capped
  content, overlapping windows emit each
  line once, and `grep_capped` now returns
  the exact match count so context lines
  never inflate the cap marker (the cap
  truncates by matches with the same probe
  disclosure; a cap-suppressed match
  inside a shown window displays as
  context, disclosed by the marker). Tests
  `grep_context_windows`,
  `grep_tool_context_argument`, and
  `grep_context_tool` RED->GREEN. Suites:
  400 default / 433 http green; release
  http build ok; mock bench with oracles
  OK then 0/2. Dogfood cycle 537
  recorded: IP address classifier CLI
  from scratch (tools 8, errors 0, tok
  85080+31682, cached 60692) — PASS vs a
  hidden oracle checker (agent suite 18
  green; checker-oracle range-constant bug
  corrected with rerun — agent correct).
  Scorecard: 529/538 projects.
- Direct grep grammar gains `-i`/`-C`
  flags: mapped from the primary grep
  manual (fetched this cycle) — `-i,
  --ignore-case` and `-C NUM,
  --context=NUM` are the canonical
  spellings. Cycles 531/537 added
  case-insensitivity and context to the
  model tool surfaces but explicitly left
  the REPL direct grammar case-sensitive
  with no context, so the typed-command
  surface lagged the tools. Leading `-i`
  and `-C<n>`/`-C <n>` tokens before the
  needle now apply both (anything else
  stops flag parsing, so dash-led needles
  like `-insulated` stay literal), wired
  into the direct `grep_capped` call; the
  `/tools` syntax fragment now reads
  `grep [-i] [-C<n>] <term> [in <path>]`.
  Test `direct_grep_flags_i_and_context`
  RED->GREEN. Suites: 401 default / 434
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 538 recorded: RFC 3986 URI
  parser/resolver CLI from scratch (tools
  5, errors 0, tok 52620+27068, cached
  38840) — PASS vs a hidden oracle checker
  (agent suite 40 green; every RFC 3986
  section 5.4.1/5.4.2 example matched).
  Scorecard: 530/539 projects.
- Direct read grammar gains `line=<n>`:
  mapped from the same file-viewer
  guidance as cycle 536 (SWE-agent paper,
  fetched cycles 532-534: line-windowed
  navigation with goto). Cycle 536 added
  line-windowed reads to the tool surfaces
  only; the REPL direct `read` still read
  a 16KiB probe from the file start with
  no way to jump to a line. A trailing
  `line=<number>` token now reads via
  `read_line_range_capped` (quantified
  no-line marker, line continuation
  marker, summary names the line);
  malformed values fail by name instead
  of being swallowed into the path guess;
  spaced paths still work with the token;
  normal-mode truncation guidance mentions
  offset or line; `/tools` syntax reads
  `read <path> [line=N]`. Test
  `direct_read_line_window` RED->GREEN.
  Suites: 402 default / 435 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 539
  recorded: ISO 8601 duration CLI from
  scratch (tools 6, errors 0, tok
  56876+15475, cached 44972) — PASS vs a
  hidden oracle checker (agent suite 21
  green; two checker-oracle anchoring bugs
  corrected with reruns — agent correct).
  Scorecard: 531/540 projects.
- `list_files` gains shallow mode: mapped
  from navigation-by-level guidance (the
  fetched agent-computer-interface paper
  navigates hierarchies level by level
  with open/scroll/goto, cycles 532-534).
  Listing was recursive-only, so in a
  large tree one listing either flooded
  context or truncated at the walk cap
  before reaching the relevant level.
  Agent and MCP list now accept
  `recursive` (default true,
  presence-aware strict bool validation)
  backed by `tools::list_files_shallow`:
  single-level `read_dir`, pruned names
  excluded, exact-cap truncation,
  unreadable-entry count, same sorted
  display contract. Schema property and
  description updated; the direct `list`
  grammar stays recursive. Tests
  `list_files_shallow_top_level_only`,
  `list_files_recursive_argument`, and
  `list_recursive_tool` RED->GREEN.
  Suites: 405 default / 438 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 540
  recorded: UUID CLI from scratch (tools
  14, errors 0, tok 155302+29856, cached
  105560) — PASS vs a hidden oracle
  checker (agent suite 28 green; the
  prompt-side v5 test vector was itself
  wrong — an MD5/v3 example with a swapped
  nibble — the agent proved it via hashlib
  and followed the specified SHA-1
  algorithm; checker variant-range bug
  also corrected, agent correct both
  times). Scorecard: 532/541 projects.
- Empty shell commands refused: mapped
  from the same guardrail principle as
  cycles 532/534 (fetched agent-interface
  paper: invalid actions are discarded
  with feedback, never reported as
  success). An empty or whitespace-only
  shell command exited 0 vacuously —
  counted as shell progress, reset
  identical-failure counters, and armed
  the verify gate, the last vacuous-
  success path in the no-op family.
  `run_shell_status_in` now refuses it by
  name before any spawn, covering agent
  dispatch, MCP run, the direct `run`
  grammar, and making a whitespace verify
  command fail closed instead of passing.
  (Audit hypothesis checked and disproved
  this cycle: retry gaps for transient
  statuses — the catch-all branch already
  retries 408/409/425/5xx.) Tests
  `run_shell_rejects_empty_command`,
  `run_shell_empty_command_refused`, and
  `run_empty_command_tool_error`
  RED->GREEN. Suites: 408 default / 441
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 541 recorded: Roman numeral
  converter CLI from scratch (tools 8,
  errors 0, tok 61009+13901, cached
  51092) — PASS vs a hidden oracle checker
  (agent suite 17 green). Scorecard:
  533/542 projects.
- `grep` gains whole-word matching:
  mapped from the primary grep manual
  (fetched cycle 538) — `-w,
  --word-regexp` selects only lines whose
  matches form whole words (neighbors
  must not be word constituents:
  letters, digits, underscore). Substring
  grep found `cat` inside `catalog` and
  `scatter`, forcing extra verification
  reads; retrieval already matched on
  token boundaries while the exact tool
  could not. Agent and MCP grep now
  accept `word` (default false, strict
  bool validation), the direct grammar
  accepts a leading `-w` token, and
  long-line windows anchor on the first
  boundary-valid occurrence (case-
  insensitive anchoring reuses the
  per-char lowercase-width mapping from
  cycle 531). Schema property and
  `/tools` syntax updated. Tests
  `grep_word_boundary_option`,
  `grep_tool_word_argument`,
  `grep_word_tool`, and
  `direct_grep_word_flag` RED->GREEN
  (shared fixture corrected during
  development: a standalone valid
  occurrence in the fixture line). Suites:
  412 default / 445 http green; release
  http build ok; mock bench with oracles
  OK then 0/2. Dogfood cycle 542
  recorded: unified-diff patch applier
  CLI from scratch (tools 16, errors 0,
  tok 194321+30146, cached 131264) —
  PASS vs a hidden difflib-ground-truth
  checker (agent suite 47 green).
  Scorecard: 534/543 projects.
- Depth-limited listing on all list
  surfaces: mapped from the same
  level-by-level navigation guidance as
  cycle 540 (fetched agent-interface
  paper). Cycle 540's shallow mode was a
  second, single-level implementation;
  the walk now carries an optional depth
  cap (`walk_files_depth`: root entries
  are level 1, descent only below the
  cap, non-descent by design is not
  truncation) and shallow listing
  delegates to depth=1, retiring the
  duplicate code path. Agent and MCP
  list accept `depth` (>=1; `recursive`
  and `depth` together refuse by name,
  mirroring offset/line), and the direct
  grammar accepts a trailing `depth=<n>`
  token (malformed values fail by name).
  Regression caught in the first full
  run: the walk's cap check counted
  pruned-only remainders as truncation
  once shallow delegated to it; fixed by
  scanning the remainder for non-pruned
  entries so exact-cap listings stay
  honest. Tests
  `list_files_capped_depth_levels`,
  `list_files_depth_argument`,
  `list_depth_tool`, and
  `direct_list_depth_token` RED->GREEN.
  Suites: 416 default / 449 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 543
  recorded: path glob matcher CLI from
  scratch (tools 5, errors 0, tok
  47092+28193, cached 23608) — PASS vs a
  hidden oracle checker (agent suite 23
  green). Scorecard: 535/544 projects.
- Unreadable session stores are blocked,
  not empty: mapped from the display-
  honesty arc (cycles 336/387: blocked
  stores must be named, never reported as
  a misleading zero). `blocked()` covered
  symlinked and non-regular paths, but a
  permission-denied regular file slipped
  past it — doctor counted 0 entries like
  a fresh workspace, `/traces` exported
  empty, and resume seeded nothing, all
  indistinguishable from a missing store.
  `blocked()` now also covers existing
  files that cannot be opened, evaluated
  only after the symlink/non-regular
  checks so a FIFO can never block on
  open; doctor, splash, and traces export
  name it blocked via the existing seams.
  Test `unreadable_store_is_blocked_not_empty`
  RED->GREEN (privileged-root skip mirrors
  the existing unreadable tests). Suites:
  417 default / 450 http green; release
  http build ok; mock bench with oracles
  OK then 0/2. Dogfood cycle 544 recorded:
  HOTP/TOTP generator CLI from scratch
  (tools 10, errors 0, tok 86517+14552,
  cached 74748) — PASS vs a hidden oracle
  checker (agent suite 21 green; prompt
  hedge derivation corrected by the agent
  against its oracle, expected value
  itself correct). Scorecard: 536/545
  projects.
- `grep` gains invert matching: mapped
  from the primary grep manual (fetched
  cycle 538) — `-v, --invert-match`
  selects non-matching lines, the
  complement every `-i`/`-w`/`-C` spelling
  family presupposes. Finding lines
  WITHOUT a marker (unported TODOs,
  missing error handling) previously
  forced shell fallbacks. Agent and MCP
  grep now accept `invert` (default
  false, strict bool validation) and the
  direct grammar accepts a leading `-v`
  token; inverted selection composes with
  word/case-insensitive/context, selected
  lines take the plain head window (no
  occurrence to anchor on), the regex-
  shaped zero-hit hint stays suppressed
  under invert where its remedy would
  mislead, and counts/cap markers count
  selected lines exactly as before. Tests
  `grep_invert_option`,
  `grep_tool_invert_argument`,
  `grep_invert_tool`, and
  `direct_grep_invert_flag` RED->GREEN
  (fixture counts corrected during
  development). Suites: 421 default / 454
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 545 recorded: JSONPath-lite
  evaluator CLI from scratch (tools 8,
  errors 0, tok 74623+23709, cached
  60832) — PASS vs a hidden oracle checker
  (agent suite 41 green). Scorecard:
  537/546 projects.
- `grep` gains files-only mode: mapped
  from the primary grep manual (fetched
  cycle 538) — `-l, --files-with-matches`
  prints only names of files with selected
  lines, the orientation step before
  narrowing a search. Agent and MCP grep
  now accept `files_only` and the direct
  grammar a leading `-l` token: one path
  per file with at least one selected
  line (compositional with invert — files
  with non-matching lines), the cap counts
  files with the same probe disclosure
  and files wording in markers, and
  `files_only`+`context` refuses by name
  at the tools seam. Tests
  `grep_files_only_option`,
  `grep_tool_files_only_argument`,
  `grep_files_only_tool`, and
  `direct_grep_files_only_flag`
  RED->GREEN (inverted-semantics
  expectations corrected during
  development from a `-L` reading to the
  compositional one). Suites: 425 default
  / 458 http green; release http build ok;
  mock bench with oracles OK then 0/2.
  Dogfood cycle 546 recorded: robots.txt
  evaluator CLI from scratch (tools 16,
  errors 0, tok 238195+54406, cached
  205248) — PASS vs a hidden oracle checker
  (agent suite 45 green; prompt pinned
  usage exit 2 but left invalid-value exit
  codes unpinned — agent used uniform 2,
  accepted either with the note recorded).
  Scorecard: 538/547 projects.
- Unreadable undo journals are blocked,
  not absent: mapped from the cycle-544
  session-store fix — the same silent-
  zero class lived in the undo journal.
  `undo_journal_blocked` covered symlinked
  and non-regular paths, but a permission-
  denied regular journal read as "no
  journal": doctor omitted the undo
  segment and the splash stayed silent,
  indistinguishable from a workspace that
  never journaled. The predicate now also
  covers existing files that cannot be
  opened (evaluated only after the
  symlink/non-regular checks, so a FIFO
  can never block on open), doctor gains
  an `undo: blocked (journal unreadable)`
  segment, and the splash a matching line;
  loading still degrades to empty frames,
  now named instead of silent. Tests
  `undo_journal_unreadable_is_blocked`,
  `doctor_marks_blocked_undo_journal`,
  and `splash_marks_blocked_undo_journal`
  RED->GREEN. Suites: 428 default / 461
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 547 recorded: JWT HS256 CLI from
  scratch (tools 5, errors 0, tok
  47290+21302, cached 34872) — PASS vs a
  hidden oracle checker (agent suite 18
  green; a hedged derivation line in the
  prompt conflated an 8-digit value — the
  expected 6-digit code was correct and
  the agent verified it against its
  oracle). Scorecard: 539/548 projects.
- Listing surfaces disclose pruned dirs:
  mapped from the cycle-529 grep fix —
  search disclosed walk-pruned entries,
  but listing silently omitted `target/`
  and friends entirely (verified live:
  unscoped `list` showed no trace of the
  directory). `list_files_capped` (and
  shallow/depth variants) now return the
  pruned-entry count; agent and MCP list
  append a `[skipped N pruned entrie(s)…;
  pass an explicit path to list inside
  one]` marker, the direct list appends
  the same, and the workspace map gains a
  matching pruned-skip line so startup
  context never reads as complete when
  pruned dirs exist. The promised remedy
  is pinned by tests: explicit `path`
  into `target/` lists its contents
  (recursive and shallow). Tests
  `list_files_discloses_pruned_and_scopes_into_them`,
  `list_pruned_tool`, and
  `direct_list_discloses_pruned`
  RED->GREEN. Suites: 431 default / 464
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 548 recorded: quoted-printable
  codec CLI from scratch (tools 5, errors
  0, tok 47086+25978, cached 35000) —
  PASS vs a hidden oracle checker (agent
  suite 25 green). Scorecard: 540/549
  projects.
- Blocked-cause wording completed: mapped
  from the cycle-544/547 predicate fixes —
  those cycles widened `blocked()` to
  include permission-denied files, but the
  user-facing labels still claimed blocked
  meant only "symlinked or non-regular
  path". The splash session-store label,
  the REPL `/traces` refusal, and the CLI
  `autobuild traces` refusal now say
  "blocked (symlinked, non-regular, or
  unreadable path)", and stale comments
  match. Test
  `splash_marks_unreadable_session_store`
  RED->GREEN (existing blocked tests pin
  the unchanged symlinked/non-regular
  fixtures). Suites: 432 default / 465
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 549 recorded: HTTP-date
  parser/formatter CLI from scratch
  (tools 7, errors 0, tok 72109+21359,
  cached 42540) — PASS vs a hidden oracle
  checker (agent suite 33 green).
  Scorecard: 541/550 projects.
- Blocked-cause wording made cause-neutral
  for undo surfaces: mapped from the
  preceding cycle's wording fix — cycle
  547's doctor/splash undo labels said
  "(journal unreadable)" even when
  `blocked()` was true via a symlinked or
  non-regular journal, over-specifying the
  cause the predicate actually covers.
  Both now say "(journal unavailable)",
  matching the predicate exactly (the
  unreadable-cause test from 547 still
  passes: blocked text unchanged in kind).
  Test `blocked_undo_labels_are_cause_neutral`
  RED->GREEN (symlinked-journal fixture
  asserting no "unreadable" claim on either
  surface). Suites: 433 default / 466 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle
  550 recorded: gitignore-style matcher
  CLI from scratch (tools 9, errors 0,
  tok 153066+227009, cached 124432) —
  PASS vs a hidden oracle checker (agent
  suite 57 green; prompt again left
  invalid-value exit codes unpinned —
  agent uniform 2 accepted either with
  the note recorded, second recurrence).
  Scorecard: 542/551 projects.
- Direct read grammar gains `offset=<n>`:
  mapped from the same file-viewer paging
  guidance as cycles 536/539 (fetched
  agent-interface paper: windowed
  navigation is the primitive). The direct
  `read` could jump by line (539) but had
  no character paging — its truncation
  guidance pointed at the tool for
  continuation. Trailing `offset=<n>` and
  `line=<n>` tokens now parse together in
  any order (both present refuses by name,
  mirroring the tool's offset-or-line
  contract; malformed values fail by name
  instead of being swallowed into the path
  guess), offset reads go through
  `read_range_capped` with the shared
  page/EOF/empty markers, and `/tools`
  syntax reads `read <path>
  [offset=<n>|line=<n>]`. Test
  `direct_read_offset_token` RED->GREEN.
  Suites: 434 default / 467 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 551
  recorded: LEB128 varint codec CLI from
  scratch (tools 5, errors 0, tok
  38712+14036, cached 20792) — PASS vs a
  hidden oracle checker (agent suite 19
  green). Scorecard: 543/552 projects.
- `grep` gains per-file match cap: mapped
  from the primary grep manual (fetched
  cycle 538) — `-m NUM, --max-count=NUM`
  stops reading a file after NUM matching
  lines. Orientation searches ("first hit
  per file across the repo") previously
  flooded the global limit with one
  chatty file's matches. Agent and MCP
  grep now accept `max_per_file` (default
  0 = unlimited, clamped 0..=500 via
  `grep_max_per_file_effective`) and the
  direct grammar `-m<n>`/`-m <n>` tokens:
  shown matches per file are capped while
  the global limit still applies (its
  truncation probe is unchanged — per-file
  suppression alone never marks global
  truncation), suppression is disclosed by
  a `[per-file cap: …]` marker line, and
  `files_only`+`max_per_file` refuses by
  name at the tools seam. Tests
  `grep_max_per_file_option`,
  `grep_tool_max_per_file_argument`,
  `grep_max_per_file_tool`, and
  `direct_grep_max_per_file_flag`
  RED->GREEN. Suites: 438 default / 471
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 552 recorded: TOML-subset parser
  CLI from scratch (tools 22, errors 3,
  tok 186509+8021, cached 110864) —
  PASS vs a hidden oracle checker (agent
  suite 45 green; first run timed out at
  1200s with buffered output lost and was
  completed by a continuation run in the
  same workspace — metrics recorded are
  the completion run's, checker AoT
  oracle bug corrected with rerun).
  Scorecard: 544/553 projects.
- `grep` gains asymmetric context: mapped
  from the primary grep manual (fetched
  cycle 538) — `-B`/`-A` bound leading and
  trailing context independently, the
  per-side refinement of cycle 537's
  symmetric `-C`. Agent and MCP grep now
  accept `context_before`/`context_after`
  (default 0, clamped 0..=10) and the
  direct grammar `-B<n>`/`-A<n>` tokens
  (attached or separate); symmetric
  `context` combined with either side
  refuses by name at the tools seam
  (mirroring offset/line), and
  `files_only` refuses with any context
  style (its message now names all three).
  Schema properties and `/tools` syntax
  updated. Tests
  `grep_asymmetric_context_option`,
  `grep_tool_asymmetric_context_argument`,
  `grep_asymmetric_context_tool`, and
  `direct_grep_asymmetric_context_flags`
  RED->GREEN. Suites: 442 default / 475
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 553 recorded: ELF header parser
  CLI from scratch (tools 5, errors 0,
  tok 46765+18047, cached 23224) — PASS
  vs a hidden oracle checker (agent suite
  32 green; checker generator u16-range
  bug corrected with rerun, real
  `/bin/ls` classified identically).
  Scorecard: 545/554 projects.
- `grep` gains count-only mode: mapped
  from the primary grep manual (fetched
  cycle 538) — `-c` prints per-file
  matching-line counts instead of the
  matching lines. Agent and MCP grep now
  accept `count_only` (default false) and
  the direct grammar `-c` token: one
  `path:count` line per file with at least
  one selected line, the global cap
  counting files, `max_per_file` capping
  the shown count (the `-m`/`-c`
  composition) with per-file suppression
  disclosed by its marker and never
  marking global truncation, and
  `files_only`/`context` combinations
  refusing by name at the tools seam.
  Schema property and `/tools` syntax
  updated. Tests `grep_count_only_option`,
  `grep_tool_count_only_argument`,
  `grep_count_only_tool`, and
  `direct_grep_count_flag` RED->GREEN.
  Suites: 446 default / 479 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 554
  recorded: vCard parser CLI from scratch
  (tools 13, errors 0, tok 153978+21528,
  cached 132068) — PASS vs a hidden
  oracle checker (agent suite 51 green;
  checker call-signature typo corrected
  with rerun, agent correct).
  Scorecard: 546/555 projects.
- `grep` gains only-matching mode: mapped
  from FreeBSD grep(1) (`-o`,
  `--only-matching`: "Prints only the
  matching part of the lines") and
  verified against local GNU grep (-o
  prints each match on its own line, -i
  preserves source case, -w filters
  occurrences). Agent and MCP grep now
  accept `only_matching` (default false)
  and the direct grammar `-o` token: one
  occurrence per output line in original
  case, with the global limit and
  `max_per_file` counting occurrences
  (collection bounded at max(room,
  per-file cap)+1 so both cap flags stay
  exact), `word`/`case_insensitive`
  composing, and
  `files_only`/`count_only`/`context`/
  `invert` combinations refusing by name
  at the tools seam. Schema property and
  `/tools` syntax updated. Tests
  `grep_only_matching_option`,
  `grep_tool_only_matching_argument`,
  `grep_only_matching_tool`, and
  `direct_grep_only_matching_flag`
  RED->GREEN. Suites: 450 default / 483
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 555 recorded: HTTP JSON items API
  server from scratch (tools 8, errors 0,
  tok 64011+19610, cached 52000) — PASS
  vs a hidden live checker (agent suite
  32 green; checker latin-1 body-encoding
  bug corrected with rerun, agent
  correct).
  Scorecard: 547/556 projects.
- `grep` gains files-without-match mode:
  mapped from GNU grep(1) (man7.org) —
  `-L, --files-without-match` prints "the
  name of each input file from which no
  output would normally have been printed"
  (verified locally: empty files listed;
  `-Lv` lists all-matching files). Agent
  and MCP grep now accept
  `files_without_match` (default false) and
  the direct grammar `-L` token: actually
  searched files with no selected lines
  are listed by path, so files missing a
  needle (no license header, no TODO) can
  be found directly — something
  `invert`+`files_only` cannot express.
  The cap counts files (probed past the
  cap); skipped large/binary/symlinked/
  unreadable files are never listed
  (unsearched is not matched-nothing) and
  stay disclosed by skip markers;
  `files_only`/`count_only`/
  `only_matching`/`invert`/`context`/
  `max_per_file` combinations refuse by
  name at the tools seam. Schema property
  and `/tools` syntax updated. Tests
  `grep_files_without_match_option`,
  `grep_tool_files_without_match_argument`,
  `grep_files_without_match_tool`, and
  `direct_grep_files_without_match_flag`
  RED->GREEN (first GREEN attempt caught
  matched files falling through to normal
  emission — fixed). Suites: 454 default /
  487 http green; release http build ok;
  mock bench with oracles OK then 0/2.
  Dogfood cycle 556 recorded: CSV
  profiler CLI from scratch (tools 12,
  errors 0, tok 105746+27822, cached
  72572) — PASS vs a hidden oracle checker
  (agent suite 36 green; checker
  delimiter-expectation bug corrected with
  rerun, agent correct).
  Scorecard: 548/557 projects.
- `grep` gains whole-line selection: mapped
  from POSIX grep(1p) (man7.org) — `-x`
  considers "only input lines that use all
  characters in the line excluding the
  terminating <newline> to match an entire
  fixed string" (verified locally: `-x`,
  `-xi`, `-xv`; GNU lets `-x` override
  `-w`). Agent and MCP grep now accept
  `whole_line` (default false) and the
  direct grammar `-x` token: only lines
  exactly equal to the pattern are
  selected (case-insensitively after
  lowering when requested; space-padded
  lines do not qualify), `invert` selects
  non-exact lines, and count/files/
  only-matching modes compose on the
  exact-line selection. `word` refuses by
  name at the tools seam (whole-line
  already anchors both ends). Schema
  property and `/tools` syntax updated.
  Tests `grep_whole_line_option`,
  `grep_tool_whole_line_argument`,
  `grep_whole_line_tool`, and
  `direct_grep_whole_line_flag`
  RED->GREEN. Suites: 458 default / 491
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 557 recorded: diagnose-and-repair
  of a seeded broken inventory CLI (tools
  8, errors 0, tok 46208+1322, cached
  29740) — PASS vs a hidden checker
  (visible suite 12 green after fixing 3
  seeded bugs behind 4 failures, test file
  byte-identical by sha256, independent
  spec matrix with fresh values).
  Scorecard: 549/558 projects.
- `grep` gains binary-as-text mode: mapped
  from GNU grep(1) (man7.org, fetched cycle
  556) — `-a, --text` processes a binary
  file "as if it were text" (verified
  locally against a NUL-containing probe:
  matching lines after the NUL print under
  `-a`). Agent and MCP grep now accept
  `binary_as_text` (default false) and the
  direct grammar `-a` token: NUL-containing
  files are searched as lossy UTF-8 lines
  (the decoding grep already uses) instead
  of being skipped, so they also count as
  searched for `files_without_match`; by
  default they stay skipped with the
  disclosed `[skipped N binary file(s)]`
  marker. Schema property and `/tools`
  syntax updated. Tests
  `grep_binary_as_text_option`,
  `grep_tool_binary_as_text_argument`,
  `grep_binary_as_text_tool`, and
  `direct_grep_binary_as_text_flag`
  RED->GREEN. Suites: 462 default / 495
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 558 recorded: README generated
  from an existing package's code (tools
  11, errors 0, tok 45601+6286, cached
  25132) — PASS vs a hidden checker (all
  .py sources byte-identical by sha256,
  every public function/default/error case
  documented, mandated examples verbatim;
  checker exit-code phrasing variants too
  narrow — widened with rerun, agent
  correct).
  Scorecard: 550/559 projects.
- `grep` gains existence-only mode: mapped
  from POSIX grep(1p) `-q` (nothing written,
  zero status if a line is selected;
  verified locally: found=0, absent=1,
  `-qv` composes). Agent and MCP grep now
  accept `exists_only` (default false) and
  the direct grammar `-q` token: the scan
  stops at the first selected line and the
  answer is `found` / `(no matches)` with
  no line content (count 1/0 at the core).
  Skip markers accumulated before the stop
  still append, so a found answer never
  implies a complete search and an absent
  answer discloses skipped files instead of
  a bare no-matches. `word`/`whole_line`/
  `invert`/`binary_as_text` compose;
  `files_only`/`count_only`/
  `only_matching`/`files_without_match`/
  `context`/`max_per_file` refuse by name
  at the tools seam. Schema property and
  `/tools` syntax updated; direct summary
  answers Match found / No matches. Tests
  `grep_exists_only_option`,
  `grep_tool_exists_only_argument`,
  `grep_exists_only_tool`, and
  `direct_grep_exists_flag` RED->GREEN.
  Suites: 466 default / 499 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 559
  recorded: static-site generator CLI from
  scratch (tools 29, errors 7 genuine —
  repeated pattern-less grep calls hitting
  the identical-failure refusal, recovered;
  tok 439647+69921, cached 293832) — PASS
  vs a hidden oracle checker (agent suite
  37 green; byte-exact site trees incl. 40
  randomized sites, error classes with
  out-dir-not-created assertions).
  Scorecard: 551/560 projects.
- `grep` gains include-glob filter: mapped
  from GNU grep(1) (man7.org, fetched cycle
  556) — `--include=GLOB` searches only
  files whose base name matches the glob
  (verified locally: `*.rs` reaches nested
  files, `sub/*.rs` matches nothing,
  matching is case-sensitive; GNU silently
  matches nothing for empty/unterminated
  patterns). Agent and MCP grep now accept
  `include` (default none) and the direct
  grammar a leading `include=<glob>` token:
  only files whose name matches are
  searched (`*` any run, `?` one char,
  `[seq]` classes with ranges and `!`
  negation, matched by a small DP matcher
  in tools.rs), exclusions are disclosed by
  a `[skipped N file(s) not matching include
  pattern ...]` marker, excluded files are
  not searched (so `files_without_match`
  never lists them), and empty or
  unterminated-class patterns refuse by
  name at the seam. Schema property and
  `/tools` syntax updated. Tests
  `grep_include_option`,
  `grep_tool_include_argument`,
  `grep_include_tool`, and
  `direct_grep_include_token` RED->GREEN.
  Suites: 470 default / 503 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 560
  recorded: diagnose-and-repair of a seeded
  broken multi-module shop package (tools
  11, errors 0, tok 25932+1311, cached
  11984) — PASS vs a hidden checker
  (visible suite 17 green after fixing 4
  seeded bugs behind 5 failures across
  pricing/cart/stock, test files
  byte-identical by sha256, independent
  spec matrix with fresh values).
  Scorecard: 552/561 projects.
- `grep` gains exclude-glob filter: mapped
  from GNU grep(1) (man7.org, fetched cycle
  556) — `--exclude=GLOB` skips files whose
  base name matches the glob (verified
  locally). Agent and MCP grep now accept
  `exclude` (default none) and the direct
  grammar a leading `exclude=<glob>` token:
  name-matching files are not searched,
  disclosed by their own marker, with
  fixed precedence (include first, then
  exclude) where GNU lets rule order flip
  the outcome — deterministic beats
  order-sensitive; empty/unterminated
  patterns refuse by name where GNU
  silently matches nothing. Schema property
  and `/tools` syntax updated. Tests
  `grep_exclude_option`,
  `grep_tool_exclude_argument`,
  `grep_exclude_tool`, and
  `direct_grep_exclude_token` RED->GREEN.
  Suites: 474 default / 507 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 561
  recorded: strict JSON formatter CLI from
  scratch (tools 5, errors 0, tok
  42424+14210, cached 22212) — PASS vs a
  hidden oracle checker (agent suite 67
  green; byte-exact output across modes on
  hand documents and 60 randomized values,
  error taxonomy exact).
  Scorecard: 553/562 projects.
- `grep` gains byte-offset mode: mapped
  from GNU grep(1) (man7.org, fetched cycle
  556) — `-b` prints "the 0-based byte
  offset within the input file before each
  line of output", and with `-o` the offset
  of the matching part (field order and
  CRLF line starts verified locally: GNU
  prints line:offset:content). Agent and
  MCP grep now accept `byte_offset`
  (default false) and the direct grammar
  `-b` token: output lines become
  `path:line:offset: content` (context
  lines `path-line-offset- content`;
  only-matching uses the part offset).
  Grep now splits raw bytes into owned
  lines with exact byte starts (trailing
  CR stripped per line, mirroring
  `str::lines`), so line offsets are exact
  file offsets while the lossy
  searched-text model is unchanged (part
  offsets are in that decoded text —
  identical to file offsets for valid
  UTF-8, disclosed in the schema).
  Line-less shapes (`files_only`/
  `count_only`/`files_without_match`/
  `exists_only`) refuse by name. Schema
  property and `/tools` syntax updated.
  Tests `grep_byte_offset_option`,
  `grep_tool_byte_offset_argument`,
  `grep_byte_offset_tool`, and
  `direct_grep_byte_offset_flag`
  RED->GREEN. Suites: 478 default / 511
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 562 recorded: unified-diff CLI
  from scratch with hand-rolled LCS DP
  (tools 28, errors 0, tok 337896+78373,
  cached 265116) — PASS vs a hidden
  oracle checker (agent suite 46 green;
  byte-exact diffs incl. 70 randomized
  repetitive-line pairs, no difflib).
  Scorecard: 554/563 projects.
- `grep` gains exclude-dir filter: mapped
  from GNU grep(1) (man7.org, fetched cycle
  556) — `--exclude-dir=GLOB` excludes
  directories matching the glob during
  recursive search (verified locally:
  basename matching at any depth). Agent
  and MCP grep now accept `exclude_dir`
  (default none) and the direct grammar a
  leading `exclude_dir=<glob>` token: a
  file is out of scope when any ancestor
  directory name relative to the search
  root (the root itself excluded) matches
  the glob, applied after the include and
  exclude file filters and disclosed by
  its own marker; excluded files are never
  searched (so `files_without_match` never
  lists them), and empty/unterminated
  patterns refuse by name. Schema property
  and `/tools` syntax updated. Tests
  `grep_exclude_dir_option`,
  `grep_tool_exclude_dir_argument`,
  `grep_exclude_dir_tool`, and
  `direct_grep_exclude_dir_token`
  RED->GREEN. Suites: 482 default / 515
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 563 recorded: cron next-fire
  calculator CLI from scratch (tools 5,
  errors 0, tok 46599+20874, cached
  29496) — PASS vs a hidden oracle checker
  (agent suite 21 green; exact fire-time
  lists incl. OR-rule/starred-step/Feb-29
  edges and 60 randomized expressions).
  Scorecard: 555/564 projects.
- `list_files` gains include-glob filter:
  mapped from the GNU grep `--include`
  basename-glob semantics (man7.org, fetched
  cycle 556; basename matching also verified
  locally against `find -name`). Agent and
  MCP list now accept `include` and the
  direct grammar a trailing `include=<glob>`
  token (either order with `depth=`): only
  entries whose NAME matches the glob are
  listed (files and directories alike, via
  the new `list_files_capped_filtered` seam
  that the unfiltered capped/shallow listings
  now delegate to unchanged), exclusions are
  disclosed by a marker naming the pattern,
  and empty/unterminated patterns refuse by
  name. Schema property, description, and
  `/tools` syntax updated. Tests
  `list_include_option`,
  `list_files_include_argument`,
  `list_include_tool`, and
  `direct_list_include_token` RED->GREEN.
  Suites: 486 default / 519 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 564
  recorded: duration parser/formatter CLI
  from scratch (tools 7, errors 0, tok
  64890+48065, cached 39968) — PASS vs a
  hidden oracle checker (agent suite 15
  green; exact outputs across compact/ISO
  dialects incl. randomized round-trips and
  mutation-invalid cases).
  Scorecard: 556/565 projects.
- `list_files` gains exclude-glob filter:
  mapped from the GNU `--exclude` basename
  glob (man7.org, fetched cycle 556;
  name-exclusion listing also verified
  locally against `find ! -name`). Agent
  and MCP list now accept `exclude` and the
  direct grammar a trailing `exclude=<glob>`
  token (any order with `depth=`/`include=`):
  entries whose NAME matches are skipped
  after include filtering (fixed precedence
  mirroring grep, extending
  `list_files_capped_filtered` with a sixth
  exact count), disclosed by their own
  marker, with empty/unterminated patterns
  refusing by name. Schema property,
  description, and `/tools` syntax updated.
  Tests `list_exclude_option`,
  `list_files_exclude_argument`,
  `list_exclude_tool`, and
  `direct_list_exclude_token` RED->GREEN
  (one assertion corrected where the marker
  legitimately names the excluded pattern).
  Suites: 490 default / 523 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 565
  recorded: SemVer CLI from scratch against
  the fetched semver.org 2.0.0 spec (tools
  9, errors 0, tok 95813+29984, cached
  77832) — PASS vs a hidden oracle checker
  (agent suite 23 green; canonical
  precedence chain pairwise, build-equality,
  validity edges incl. 80 randomized valid
  versions and 150 mutations).
  Scorecard: 557/566 projects.
- `list_files` gains exclude-dir filter:
  mapped from GNU grep(1)'s `--exclude-dir`
  (man7.org, fetched cycle 556; basename
  directory matching at any depth verified
  locally in cycle 563). Agent and MCP list
  now accept `exclude_dir` and the direct
  grammar a trailing `exclude_dir=<glob>`
  token (any order with `depth=`/`include=`/
  `exclude=`): entries under any ancestor
  directory matching the glob relative to
  the listing root are skipped — a directory
  entry matching itself is also skipped —
  applied after include and exclude with a
  seventh exact count in
  `list_files_capped_filtered`, disclosed by
  its own marker, with empty/unterminated
  patterns refusing by name. Schema
  property, description, and `/tools`
  syntax updated. Tests
  `list_exclude_dir_option`,
  `list_files_exclude_dir_argument`,
  `list_exclude_dir_tool`, and
  `direct_list_exclude_dir_token`
  RED->GREEN (two expectations corrected to
  the fixed include-first precedence).
  Suites: 494 default / 527 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 566
  recorded: ustar tar archiver CLI written
  directly in the 512-byte format (tools
  10, errors 4 genuine — repeated
  pattern-less grep calls, recovered; tok
  96115+17751, cached 70408) — PASS vs a
  hidden checker (agent suite 41 green;
  tarfile cross-reads both directions,
  malformed-archive refusals exact;
  checker tarfile-substring assertion
  widened to import lines with rerun).
  Scorecard: 558/567 projects.
- `grep` gains multi-pattern OR: mapped
  from GNU grep(1)'s multiple `-e` patterns
  (man7.org, fetched cycle 556; OR selection,
  `-v` complement and position-ordered
  non-overlapping `-o` output verified
  locally). Agent and MCP grep now accept a
  `patterns` string array (new
  `string_list_arg` helper with full JSON
  string decoding including surrogate pairs;
  wrong types refuse by name) and the direct
  grammar leading `-e <pat>`/`-e<pat>`
  tokens: additional patterns OR with the
  primary in every mode (selection,
  whole-line, word, case-insensitive,
  invert), with first-matching-needle
  anchoring for line windowing and
  only-matching merging occurrences across
  needles sorted by (start, needle order)
  keeping greedily non-overlapping ones.
  Empty entries and more than 16 total
  patterns refuse by name at the seam.
  Schema property and `/tools` syntax
  updated. Tests `grep_multi_pattern_option`,
  `grep_tool_multi_pattern_argument`,
  `grep_multi_pattern_tool`, and
  `direct_grep_multi_pattern_flag`
  RED->GREEN (two expectations corrected:
  OR counts selected lines; overlap case
  isolated from stray occurrences). Suites:
  498 default / 531 http green; release
  http build ok; mock bench with oracles OK
  then 0/2. Dogfood cycle 567 recorded:
  Wavefront OBJ validator CLI from scratch
  (tools 8, errors 0, tok 107222+24914,
  cached 73876) — PASS vs a hidden oracle
  checker (agent suite 64 green; exact
  counts and first-error line numbers incl.
  60 randomized valid documents and 150
  mutations).
  Scorecard: 559/568 projects.
- `grep` gains pattern-file loading: mapped
  from GNU grep(1)'s `-f` (man7.org, fetched
  cycle 556; local probe confirmed one
  pattern per line, an empty line matching
  everything, and an empty file matching
  nothing — the empty-line semantics we
  deliberately refuse instead of silently
  matching all lines). Agent and MCP grep
  now accept `pattern_file` (a shared
  `load_pattern_file` helper: jailed
  resolution against the workspace root,
  bounded 1MiB probe read with truncation
  refusal, invalid-UTF-8 refusal via
  replacement-char detection, CRLF-tolerant
  splitting with interior blank lines refused
  by the core validation) and the direct
  grammar repeated leading `-f <file>` /
  `-f<file>` tokens (loaded in order against
  the workspace root, appended after `-e`
  extras; load failures fail the search by
  name). File patterns append after the
  `patterns` array under the same 16-total
  cap. Schema property, description, and
  `/tools` syntax updated. Tests
  `grep_tool_pattern_file_argument`,
  `grep_pattern_file_tool`, and
  `direct_grep_pattern_file_flag`
  RED->GREEN. Suites: 501 default / 534
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 568 recorded: HTTP fetch CLI from
  scratch (tools 6, errors 0, tok
  52638+26975, cached 36396) — PASS vs a
  hidden checker (agent suite 22 green;
  status/body/headers/url exact across
  redirects, timeouts, binary bodies and
  the URL-validation matrix against an
  independent local fixture server).
  Scorecard: 560/569 projects.
- `grep` gains filename suppression: mapped
  from GNU grep(1)'s `-h` (man7.org, fetched
  cycle 556; verified locally: `-h` prints
  lines with numbers only). Agent and MCP
  grep now accept `suppress_filename`
  (default false) and the direct grammar
  `-h` token: output lines drop the file
  path prefix (`line: content`; context
  `line- content`; only-matching part
  offsets and byte offsets compose at all
  three emission sites), while the
  path-shaped outputs (`files_only`,
  `count_only`, `files_without_match`,
  `exists_only`) refuse by name. Schema
  property, description, and `/tools`
  syntax updated. Tests
  `grep_suppress_filename_option`,
  `grep_tool_suppress_filename_argument`,
  `grep_suppress_filename_tool`, and
  `direct_grep_suppress_filename_flag`
  RED->GREEN (assertions corrected from
  path:line to line-only forms in the new
  tests). Suites: 505 default / 538 http
  green; release http build ok; mock bench
  with oracles OK then 0/2. Dogfood cycle
  569 recorded: JWT HS256 decode/verify CLI
  from scratch (tools 15, errors 0, tok
  174221+44079, cached 96600) — PASS vs a
  hidden oracle checker (agent suite 48
  green; canonical-base64url/HMAC/temporal
  verdicts exact incl. 60 randomized tokens;
  two checker comparison bugs corrected with
  reruns, agent correct).
  Scorecard: 561/570 projects.
- `list_files` gains sort order: mapped from
  the classic `ls -S`/`ls -t` senses
  (verified locally: size and time sorts).
  Agent and MCP list now accept `sort`
  (`name` default | `size` | `mtime`) and
  the direct grammar a trailing
  `sort=<key>` token (any order with
  `depth=`/`include=`/`exclude=`/
  `exclude_dir=`; the token loop now handles
  five kinds): entries order by descending
  byte size (directories count as 0) or
  descending modification time with
  ascending-path tie-breaks, via
  symlink_metadata so targets are never
  followed, applied over the walked window
  with the usual truncation disclosure.
  Invalid sort values refuse by name.
  Schema property, description, and
  `/tools` syntax updated. Tests
  `list_sort_option`, `list_files_sort_argument`,
  `list_sort_tool`, and
  `direct_list_sort_token` RED->GREEN
  (three expectations corrected:
  basename-vs-path ordering, include-first
  counting, subdir mtime pinning). Suites:
  509 default / 542 http green; release
  http build ok; mock bench with oracles OK
  then 0/2. Dogfood cycle 570 recorded:
  Brainfuck interpreter CLI from scratch
  (tools 14, errors 0, tok 173514+30074,
  cached 115288) — PASS vs a hidden oracle
  checker (agent suite 65 green; exact
  stdout/exit behavior incl. 190 randomized
  and mutated programs; checker fixture
  expectation corrected with rerun).
  Scorecard: 562/571 projects.
- `list_files` gains reverse ordering:
  mapped from the classic `ls -r` sense
  (verified locally: `-r` reverses the
  comparison result entirely). Agent and
  MCP list now accept `reverse` (default
  false) and the direct grammar a trailing
  bare `reverse` or `reverse=true|false`
  token (any order with the five existing
  list tokens; malformed values fail by
  name in the list arm): the final sorted
  order flips for any sort key, tie-breaks
  included. Schema property, description,
  and `/tools` syntax updated. Tests
  `list_reverse_option`,
  `list_files_reverse_argument`,
  `list_reverse_tool`, and
  `direct_list_reverse_token` RED->GREEN.
  Suites: 513 default / 546 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 571
  recorded: strict Roman numeral converter
  CLI from scratch (tools 10, errors 0,
  tok 86461+17432, cached 74632) — PASS vs
  a hidden oracle checker (agent suite 20
  green and full 1..3999 self-check;
  canonical-only acceptance exact incl.
  250 sampled integers both directions and
  350 randomized/mutated strings).
  Scorecard: 563/572 projects.
- `write_file` gains create-only mode:
  mapped from the atomic-create concern in
  the write seam's existing design (temp +
  fsync + rename around a jailed target).
  Agent and MCP write now accept
  `create_only` (default false; both
  allowlists split from the shared
  write/append lists so append is unchanged,
  and the direct grammar keeps overwrite
  behavior): an existing target in any form
  (including a dangling symlink) refuses by
  name before any parent creation, and the
  write itself is enforced atomically by
  hard-linking the synced temp file into
  place (AlreadyExists maps to the same
  refusal) instead of renaming over.
  `write_atomic` gained a create-only branch
  (`restore_bytes`/edit keep rename
  semantics). Schema property, description,
  and closed-schema enforcement updated.
  Tests `write_create_only_refuses_existing`,
  `write_file_create_only_argument`, and
  `write_create_only_tool` RED->GREEN.
  Suites: 516 default / 549 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 572
  recorded: URL parser/normalizer CLI from
  scratch without urllib.parse in product
  code (tools 9, errors 1 genuine — one
  write_file call missing its path argument,
  retried; tok 114994+37569, cached 92424)
  — PASS vs a hidden oracle checker (agent
  suite 46 green; exact parse JSON and
  normalized URLs incl. 120 randomized URLs
  and 120 mutations).
  Scorecard: 564/573 projects.
- `edit_file` gains nth-occurrence
  replacement: mapped from GNU sed's
  `s///k` sense (verified locally: `s/a/X/2`
  replaces only the second `a`; a
  non-existent second `aa` in `aaa` leaves
  the line unchanged). Agent and MCP edit
  now accept `occurrence` (1-based,
  non-overlapping counting): only the k-th
  match is spliced, out-of-range requests
  refuse by name with the exact match count
  and the file untouched, and
  `occurrence`+`replace_all` / `occurrence=0`
  refuse by name at both dispatch and core
  layers. The returned replacement count is
  corrected to actual replacements made (it
  previously reported total matches,
  coinciding only in the old unique/
  replace-all modes). Direct grammar keeps
  unique/replace-all behavior. Schema
  property and description updated. Tests
  `edit_occurrence_replaces_only_nth_match`,
  `edit_file_occurrence_argument`, and
  `edit_occurrence_tool` RED->GREEN (two
  expectations plus integration-test arity
  corrected during development). Suites:
  519 default / 552 http green; release
  http build ok; mock bench with oracles OK
  then 0/2. Dogfood cycle 573 recorded:
  Sudoku solver CLI from scratch (tools 7,
  errors 0, tok 67817+22716, cached 44704)
  — PASS vs a hidden oracle checker (agent
  suite 24 green; known puzzle exact in
  four formats, six generated unique puzzles
  exact, Inkala hard puzzle matched;
  checker whitespace-normalization bug
  corrected with rerun).
  Scorecard: 565/574 projects.
- `read_file` gains tail windows: mapped
  from the classic `tail -n` sense
  (verified locally: last N lines, `0`
  prints nothing, oversized N prints the
  whole file). Negative `line` values now
  read the last N lines on agent, MCP, and
  the direct grammar (`line=-<n>`), via new
  signed-token helpers (`arg_i64`/
  `invalid_i64_arg`, strict boundaries;
  `line=0` still clamps to 1) and a new
  `read_line_tail_capped` seam (streaming
  byte-scan line count, then the existing
  line-window read at the computed start,
  returning exact total and start line so
  page/EOF markers stay truthful);
  offset+line refusal unchanged. Schema
  and description updated. Tests
  `read_line_tail_option`,
  `read_file_tail_argument`, `read_tail_tool`,
  and `direct_read_tail_token` RED->GREEN.
  Suites: 523 default / 556 http green;
  release http build ok; mock bench with
  oracles OK then 0/2. Dogfood cycle 574
  recorded: hexdump-style formatter CLI
  from scratch (tools 5, errors 0, tok
  44562+24258, cached 33208) — PASS vs a
  hidden oracle checker (agent suite 35
  green; byte-exact output incl. 80
  randomized inputs across widths/orders).
  Scorecard: 566/575 projects.
- New `stat_file` metadata tool: mapped
  from the classic `stat` field set
  (verified locally: size/mtime/mode/type,
  symlink reported as itself without `-L`).
  A jailed `stat_file` seam reports type
  (file/directory/symlink/other), byte size
  and line count for regular files up to
  16MiB that are non-binary in their first
  8KiB (streaming count, undisclosed
  otherwise), modification time (epoch
  seconds), and permission mode, via
  symlink_metadata so symlinks are never
  followed. Exposed on agent and MCP
  surfaces (title, read-only annotations,
  KNOWN_TOOLS gate, allowlists, and the
  session splash/syntax/doctor parity
  surfaces now count 8 tools) plus direct
  `stat <path>` grammar with sentence
  fall-through. Schema and description
  added. Tests `stat_file_metadata`,
  `stat_file_argument`, `stat_tool`, and
  `direct_stat_token` RED->GREEN (parity
  counts and syntax fragments updated for
  the eighth tool). Suites: 527 default /
  560 http green; release http build ok;
  mock bench with oracles OK then 0/2.
  Dogfood cycle 575 recorded:
  shortest-path weighted-graph CLI from
  scratch (tools 5, errors 0, tok
  42639+19546, cached 32440) — PASS vs a
  hidden oracle checker (agent suite 41
  green; exact distance/path incl.
  lexicographic ties and 70 randomized
  graphs).
  Scorecard: 567/576 projects.
- `run_bench` gains parallel cohort
  execution: mapped from the classic
  `make -j`/`xargs -P` lesson (verified
  locally: two 2s sleeps take 4.0s
  sequentially, 2.0s at -P2). `--jobs N`
  (bounded 1..32 at parse time, default 1 =
  the historical sequential loop unchanged)
  runs independent per-task subprocess work
  on a thread pool with the existing
  per-task exception isolation, incremental
  persistence after each completion on the
  main thread, final results re-sorted into
  task order so the summary shape is
  identical, and KeyboardInterrupt cancelling
  pending futures. `--jobs` with `--regrade`
  refuses by name in the incoherent-flag
  family. Tests `JobsTests` (range refusals,
  regrade combination, parallel order/thread
  use with an elapsed bound, jobs=1 on the
  calling thread) RED->GREEN; bench unit
  suite 69 tests OK and a real `--jobs 3`
  mock cohort verified ordered results.
  Dogfood cycle 576 recorded: Pomodoro
  timer CLI from scratch (tools 5, errors
  0, tok 50338+21291, cached 38072) — PASS
  vs a hidden oracle checker (agent suite
  35 green; exact stdout/state over 25
  randomized command sequences, corrupt-state
  refusals leave files untouched).
  Scorecard: 568/577 projects.
- `run_official` gains parallel cohort
  execution: mapped from cycle 576's
  `run_bench --jobs` (the `make -j` lesson).
  `--jobs N` (bounded 1..32, default 1 = the
  historical sequential loop unchanged)
  runs independent per-instance work
  (unique work dirs, subprocess-bound
  agent/eval) on a thread pool with the
  existing per-instance exception isolation
  to infra_fail records, incremental
  persistence and prune-work handling on
  the main thread per completion, final
  records re-sorted into instance order,
  and KeyboardInterrupt cancelling pending
  futures. Tests `JobsTests` (range
  refusals, parallel order/thread use with
  an elapsed bound, jobs=1 on the calling
  thread) RED->GREEN; bench unit suite 72
  tests OK and a real `--jobs 3` smoke run
  (stub binary, fabricated instances)
  verified ordered infra_fail records
  end-to-end. Dogfood cycle 577 recorded
  as FAIL (not a product-code failure):
  three attempts at the change-making CLI
  produced no files — two aborted on
  empty-reply streaks after 1 tool call
  (~197k reasoning tokens each) and the
  third hit the 1400s timeout with no perf
  line; metrics are the second attempt's;
  the empty-reply abort path behaved as
  designed (named Stopped summary, no
  partial files).
  Scorecard: 568/578 projects.
- `list_files` gains size-range filter:
  mapped from `find -size` with the `c`
  (exact byte) unit (verified locally:
  `+49c` selects >=50-byte files, `-51c`
  selects <=50-byte files). Agent and MCP
  list now accept `min_size`/`max_size`
  (inclusive byte bounds, directories count
  as 0 matching sort) and the direct grammar
  trailing `min_size=<bytes>` /
  `max_size=<bytes>` tokens (any order with
  the existing list tokens; malformed values
  fail by name): entries outside the range
  are skipped after include/exclude/
  exclude_dir with an eighth exact count in
  `list_files_capped_filtered` and a shared
  `list_size_marker` disclosure; inverted
  ranges refuse by name. Schema properties,
  description, and `/tools` syntax updated.
  Tests `list_size_option`,
  `list_files_size_argument`, `list_size_tool`,
  and `direct_list_size_token` RED->GREEN
  (three expectations corrected during
  development). Suites: 531 default / 564
  http green; release http build ok; mock
  bench with oracles OK then 0/2. Dogfood
  cycle 578 recorded: Morse translator CLI
  from scratch (tools 9, errors 0, tok
  85599+15716, cached 71828) — PASS vs a
  hidden oracle checker (agent suite 48
  green; exact outputs incl. 240 randomized
  cases and 100 mutations; the cycle-577
  change-making task was abandoned after
  repeated provider empty-reply aborts
  specific to that prompt — a trivial-task
  probe proved the provider healthy — and
  replaced by this build).
  Scorecard: 569/579 projects.
- `stat_file` line counts uncapped: the
  former 16MiB gate removed so line counting
  streams the whole file in bounded memory
  at any size (the `wc -l` sense; verified
  locally on an 18MB file counted at
  9,000,000 lines). Binary detection
  unchanged (NUL in the first 8KiB yields
  undisclosed lines); schema description
  updated to match. Test
  `stat_lines_counted_beyond_16mib`
  RED->GREEN. Suites: 532 default / 565
  http green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 579
  recorded: unit converter CLI from scratch
  (tools 8, errors 0, tok 79854+35243,
  cached 57248) — PASS vs a hidden oracle
  checker (agent suite 27 green; exact
  conversions/formatting incl. 150
  randomized in-category cases and 80
  cross-category/invalid cases; one checker
  expectation corrected to the prompt
  reading on dash-letter tokens).
  Scorecard: 570/580 projects.
- `list_files` gains type filter: mapped
  from `find -type` (verified locally:
  `-type f` selects files, `-type d`
  selects directories). Agent and MCP list
  now accept `files_only`/`dirs_only` and
  the direct grammar bare or `=true|false`
  trailing tokens (any order with the
  existing list tokens; malformed values
  fail by name): entries of the other kind
  are skipped after the size range with a
  ninth exact count in
  `list_files_capped_filtered` and a shared
  `list_type_marker` disclosure; setting
  both refuses by name. Schema properties,
  description, and `/tools` syntax updated.
  Tests `list_type_option`,
  `list_files_type_argument`, `list_type_tool`,
  and `direct_list_type_token` RED->GREEN
  (one expectation corrected: loose bool
  parsing accepts quoted `true` by design).
  Suites: 536 default / 569 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 580 recorded:
  Base64 CLI from scratch (tools 8, errors
  0, tok 71677+15258, cached 57632) — PASS
  vs a hidden oracle checker (agent suite
  21 green; RFC 4648 vectors, unicode,
  120 randomized round-trips, 250
  mutated/random decode strings with
  oracle-decided validity).
  Scorecard: 571/581 projects.
- `list_files` gains mtime-range filter:
  mapped from `find -newermt` (verified
  locally; ours uses inclusive epoch-second
  bounds on both ends, like the size range).
  Agent and MCP list now accept
  `min_mtime`/`max_mtime` and the direct
  grammar trailing `min_mtime=<sec>` /
  `max_mtime=<sec>` tokens (any order with
  the existing list tokens; malformed
  values fail by name): entries modified
  outside the range are skipped after the
  type filter with a tenth exact count in
  `list_files_capped_filtered` and a shared
  `list_mtime_marker` disclosure; inverted
  ranges refuse by name; metadata is fetched
  whenever mtime bounds are present, even
  under name sort. Schema properties,
  description, and `/tools` syntax updated.
  Tests `list_mtime_option`,
  `list_files_mtime_argument`, `list_mtime_tool`,
  and `direct_list_mtime_token` RED->GREEN
  (one test-helper fix: directory mtime via
  read-only fd fallback). Suites: 540
  default / 573 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 581 recorded: word-frequency
  CLI from scratch (tools 8, errors 0, tok
  64725+18588, cached 53536) — PASS vs a
  hidden oracle checker (agent suite 39
  green; exact output incl. 110 randomized
  texts with random --top values).
  Scorecard: 572/582 projects.
- `list_files` gains empty filter: mapped
  from `find -empty` (verified locally).
  Agent and MCP list now accept
  `empty_only` and the direct grammar a bare
  or `=true|false` trailing token (any
  order with the existing list tokens;
  malformed values fail by name): non-empty
  entries are skipped after the mtime range
  with an eleventh exact count in
  `list_files_capped_filtered` and a shared
  `list_empty_marker` disclosure. Emptiness
  is zero-byte regular files and entry-less
  directories via `symlink_metadata`
  (symlinks never followed, never empty).
  Schema property, description, and `/tools`
  syntax updated. Tests `list_empty_option`,
  `list_files_empty_argument`, `list_empty_tool`,
  and `direct_list_empty_token` RED->GREEN.
  Suites: 544 default / 577 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 582 recorded:
  IPv4 subnet calculator from scratch
  (tools 6, errors 0, tok 53939+17576,
  cached 39096) — PASS vs a hidden oracle
  checker (agent suite 24 green; exact
  output incl. 120 randomized CIDRs, all
  33 prefixes, 150 mutations).
  Scorecard: 573/583 projects.
- `list_files` gains executable filter:
  mapped from `find -perm /111` (verified
  locally). Agent and MCP list now accept
  `executable_only` and the direct grammar a
  bare or `=true|false` trailing token (any
  order with the existing list tokens;
  malformed values fail by name):
  non-executable entries are skipped after
  the empty filter with a twelfth exact
  count in `list_files_capped_filtered` and
  a shared `list_exec_marker` disclosure.
  Executability is any execute bit in the
  entry's own `symlink_metadata` mode
  (directories count; symlinks report their
  own mode like `stat`). Schema property,
  description, and `/tools` syntax updated.
  Tests `list_exec_option`,
  `list_files_exec_argument`, `list_exec_tool`,
  and `direct_list_exec_token` RED->GREEN.
  Suites: 548 default / 581 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 583 recorded:
  MD5 checksums CLI from scratch (tools 7,
  errors 0, tok 75061+17146, cached 51360)
  — PASS vs a hidden oracle checker (agent
  suite 38 green; exact output incl. 60
  randomized check scenarios).
  Scorecard: 574/584 projects.
- Provider reasoning drop is now sticky
  across turns: mapped from the OpenRouter
  Parameters docs (max_tokens covers
  reasoning + visible output together, so a
  small budget can be consumed entirely by
  reasoning, returning finish=length with
  empty content) and live logs from cycles
  577/578, where a reasoning-trapped model
  returned empty replies turn after turn,
  each re-requesting reasoning and burning
  ~32k reasoning tokens (~197k per aborted
  attempt). `HttpProvider` gains a
  `drop_reasoning` AtomicBool: once a
  reasoning-sent reply returns empty
  (length-exhausted - the existing per-call
  retry case - or a silent stop with
  reasoning tokens spent), later `chat()`
  calls on the same provider omit the
  reasoning request entirely. max_tokens
  headroom behavior unchanged; non-reasoning
  models untouched. Test
  `reasoning_drop_is_sticky_across_turns`
  RED->GREEN (both triggers; payload-capture
  assertions across two chat() calls on one
  provider; all 30 HttpProvider literals
  updated for the new field). Suites: 548
  default / 582 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 584 recorded: Caesar cipher
  CLI from scratch (tools 7, errors 0, tok
  64411+20463, cached 53664) — PASS vs a
  hidden oracle checker (agent suite 39
  green; exact output incl. 150 randomized
  cases with huge/negative shifts).
  Scorecard: 575/585 projects.
- `list_files` gains hardlink-count
  filter: mapped from `find -links`
  (verified locally). Agent and MCP list
  now accept `min_links` and the direct
  grammar a trailing `min_links=<n>`
  token (any order with the existing
  list tokens; malformed values fail by
  name): entries below the bound are
  skipped after the executable filter
  with a thirteenth exact count in
  `list_files_capped_filtered` and a
  shared `list_links_marker` disclosure.
  Link count comes from the entry's own
  `symlink_metadata` (directories are
  typically >= 2). Schema property,
  description, and `/tools` syntax
  updated. Tests `list_links_option`,
  `list_files_links_argument`,
  `list_links_tool`, and
  `direct_list_links_token` RED->GREEN;
  the 13-tuple return exceeds the std
  `Debug` arity (12), so ten test
  `unwrap_err` sites moved to
  `err().expect(...)`. Suites: 552
  default / 586 http green (one
  transient http failure on the first
  full run, green targeted and on full
  rerun); release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 585
  recorded: HOTP CLI from scratch
  (tools 8, errors 0, tok 76233+15132,
  cached 54932) — PASS vs a hidden
  oracle checker (agent suite 20 green;
  computed codes incl. 80 randomized
  cases; the prompt's RFC vectors for
  counters 3/4 were transposed and the
  agent correctly followed the
  algorithm instead).
  Scorecard: 576/586 projects.
- `list_files` gains exact-permission
  filter: mapped from `find -perm`
  (verified locally). Agent and MCP list
  now accept `mode` (a 3-4 digit octal
  string parsed by the shared
  `parse_octal_mode` and validated by the
  agent-side `mode_arg` helper with typed-
  string checking) and the direct grammar
  a trailing `mode=<octal>` token (any
  order with the existing list tokens;
  malformed values fail by name): entries
  whose permission bits (mask 0o7777 of
  the entry's own `symlink_metadata`,
  directories included) differ are skipped
  after the hardlink filter with a
  fourteenth exact count in
  `list_files_capped_filtered` and a
  shared `list_mode_marker` disclosure
  (`0oNNN` rendering). Schema property,
  description, and `/tools` syntax
  updated. Tests `list_mode_option`,
  `list_files_mode_argument`,
  `list_mode_tool`, and
  `direct_list_mode_token` RED->GREEN.
  Suites: 556 default / 590 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 586 recorded:
  UUIDv5 CLI from scratch (tools 13,
  errors 0, tok 140312+16181, cached
  119256) — PASS vs a hidden oracle
  checker (agent suite 19 green; exact
  values incl. 100 randomized cases).
  Scorecard: 577/587 projects.
- Doctor surfaces the sticky reasoning-
  drop state: follow-up to cycle 584,
  whose degraded mode was invisible in
  long sessions. The `Provider` trait
  gains a default `reasoning_dropped()`
  (false), `HttpProvider` overrides it
  from the `drop_reasoning` AtomicBool,
  `Agent::provider_reasoning_dropped`
  exposes it, and the REPL `/doctor` line
  appends a presence-only
  `reasoning=dropped (sticky after empty
  replies)` segment via
  `doctor_with_usage` when set (like the
  undo=/usage= segments). Tests:
  trait-readback asserts added to
  `reasoning_drop_is_sticky_across_turns`
  (both triggers) and new
  `doctor_shows_reasoning_dropped_state`,
  RED->GREEN. Suites: 557 default / 591
  http green; release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 587 recorded: printable-strings
  extractor CLI from scratch (tools 6,
  errors 0, tok 56927+12446, cached
  35128) — PASS vs a hidden oracle
  checker (agent suite 45 green; exact
  output incl. 80 randomized blobs).
  Scorecard: 578/588 projects.
- `/model` surfaces the sticky reasoning-
  drop state: doctor marks it since cycle
  587; the `/model` handler rendering was
  extracted into
  `model_line(cfg, effective_name,
  reasoning_dropped)` (preserving the
  cycle 121/126 unknown-provider and
  unused-endpoint marks) and now appends
  the same presence-only
  `reasoning=dropped (sticky after empty
  replies)` suffix when
  `Agent::provider_reasoning_dropped` is
  set. Test `model_line_marks_reasoning_dropped`
  RED->GREEN; existing `/model` tests
  unchanged green. Suites: 558 default /
  592 http green; release http build ok;
  mock oracles OK then 0/2. Dogfood cycle
  588 recorded: TOTP CLI from scratch
  (tools 14, errors 0, tok 138575+24142,
  cached 99428) — PASS vs a hidden oracle
  checker (agent suite 27 green; computed
  codes incl. 80 randomized cases; three
  prompt vectors were SHA-256-column
  values and the agent correctly followed
  the specified SHA-1 algorithm instead).
  Scorecard: 579/589 projects.
- `/clear` resets the sticky reasoning
  drop: the cycle-584 drop otherwise
  persisted for the provider's whole
  lifetime, including across fresh
  conversations. `Provider` gains a
  default `reset_reasoning_drop()`
  (no-op), `HttpProvider` clears its
  AtomicBool, and `Agent::clear` calls
  it — a re-trap in the new conversation
  simply re-drops it then. Tests:
  `reasoning_drop_is_sticky_across_turns`
  extended (reset, then a third chat
  re-requesting reasoning, payload-
  captured) and new
  `clear_resets_provider_reasoning_drop`
  (stub-provider wiring through
  `Agent::clear`), RED->GREEN. Suites:
  559 default / 593 http green; release
  http build ok; mock oracles OK then
  0/2. Dogfood cycle 589 recorded:
  disk-usage CLI from scratch (tools 8,
  errors 0, tok 77512+16096, cached
  65812) — PASS vs a hidden oracle
  checker (agent suite 30 green; exact
  totals incl. 50 randomized trees; two
  initial checker failures were a
  checker argv-unpacking bug, diagnosed
  by manual reproduction).
  Scorecard: 580/590 projects.
- One-shot runs note a sticky reasoning
  drop: interactive users see the degraded
  mode via `/doctor` (587) and `/model`
  (588), but unattended one-shot runs
  never render either. `main.rs` gains
  `reasoning_drop_note(agent)` mirroring
  the cycle-462 one-shot undo note: after
  a one-shot run whose provider stickily
  dropped reasoning (584), a stderr note
  names it (`note: reasoning request was
  dropped after empty replies in this run
  (sticky for the session; /clear resets
  it interactively)`) instead of leaving
  it silent in logs. Test
  `reasoning_drop_note_only_when_dropped`
  RED->GREEN. Suites: 560 default / 594
  http green; release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 590 recorded: CRC-32 CLI from
  scratch (tools 6, errors 0, tok
  38536+6601, cached 24516) — PASS vs a
  hidden oracle checker (agent suite 23
  green; exact output incl. standard
  check vectors and chunk-boundary
  sizes).
  Scorecard: 581/591 projects.
- TUI status bar marks the sticky
  reasoning drop: `status_bar_with_usage`
  gains a `reasoning_dropped` flag
  appending a presence-only
  `· reasoning dropped` segment after
  the usage segment (doctor cycles
  587/588/590 parity); the session TUI
  caller passes
  `Agent::provider_reasoning_dropped`.
  Test `status_bar_marks_reasoning_dropped`
  RED->GREEN. Suites: 561 default / 595
  http green; release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 591 recorded: Base32 CLI from
  scratch (tools 5, errors 0, tok
  44263+15928, cached 34104) — PASS vs a
  hidden oracle checker (agent suite 24
  green; exact output incl. 120
  randomized round-trips and 250
  mutated decode strings).
  Scorecard: 582/592 projects.
- Perf line marks a sticky reasoning
  drop: `TurnResult` gains
  `reasoning_dropped` (set from the
  provider at the single construction
  site in `Agent::run`), and
  `render_turn_to` appends a
  `· reasoning=dropped` suffix after
  the optional reasoning count. Verified
  the benchmark `PERF_RE` parses suffixed
  and unsuffixed lines identically (it is
  unanchored at the end). Honestly
  disclosed: `PERF_RE` has a pre-existing
  mismatch — the rendered line puts
  `cached N` between cost and
  `reasoning N`, but the regex expects
  reasoning immediately after cost, so
  bench reasoning capture reads 0 on
  current-format lines (base vs suffixed
  verified identical); fixing the regex
  is the next cycle. Tests
  `render_turn_perf_line_marks_reasoning_dropped`
  and the extended
  `clear_resets_provider_reasoning_drop`
  (`run()` wiring) RED->GREEN. Suites:
  562 default / 596 http green; release
  http build ok; mock oracles OK then
  0/2. Dogfood cycle 592 recorded:
  quoted-printable CLI from scratch
  (tools 6, errors 0, tok 52424+12811,
  cached 32940) — PASS vs a hidden
  oracle checker (agent suite 23 green;
  exact output incl. 120 randomized
  round-trips and 230 mutated strings).
  Scorecard: 583/593 projects.
- Bench perf parsers capture reasoning
  again: fixes the cycle-592 disclosed
  mismatch. `run_bench.PERF_RE` gains the
  optional `cached N` segment between
  cost and `reasoning N` plus the optional
  cycle-592 `· reasoning=dropped` suffix
  (non-capturing, group indices unchanged,
  legacy no-cached format still parses).
  `run_official.perf_metrics` gains the
  same shape and now returns
  `reasoning_tokens` (validator-safe:
  compare/merge already type-check the
  field when present). `compare.py`
  regeneration verified byte-identical on
  existing records. Tests
  `PerfParseTests`/`PerfMetricsTests`
  RED->GREEN; bench unit suite 79 tests
  OK; Rust suites unchanged (562 default
  verified). Dogfood cycle 593 recorded:
  unsigned LEB128 codec CLI from scratch
  (tools 8, errors 0, tok 67002+10918,
  cached 47776) — PASS vs a hidden oracle
  checker (agent suite 20 green; exact
  output incl. 240 randomized/mutated
  cases; the prompt's 624485 vector was
  wrong and the agent correctly followed
  the algorithm instead).
  Scorecard: 584/594 projects.
- Bench records capture
  `reasoning_dropped`: the perf-line
  suffix (592) was recorded nowhere, so
  meta-loop analysis could not see
  degraded runs. `run_bench.PERF_RE`
  gains a capturing dropped group
  (earlier indices unchanged) and
  `parse_perf` returns
  `reasoning_dropped`, recorded per
  result; `run_official.perf_metrics`
  captures the same into official
  records (compare/merge validators
  tolerate the field; regeneration
  byte-identical on existing records).
  Tests `test_reasoning_dropped_captured`
  in both suites RED->GREEN; bench unit
  suite 81 tests OK; mock bench records
  carry `reasoning_dropped=false`.
  Dogfood cycle 594 recorded: Ascii85
  codec CLI from scratch (tools 9,
  errors 0, tok 95343+28734, cached
  63368) — PASS vs a hidden oracle
  checker (agent suite 34 green; exact
  output incl. 240 randomized/mutated
  cases; two garbled prompt vectors
  were wrong and the agent correctly
  followed the specified rules).
  Scorecard: 585/595 projects.
- Published comparison discloses degraded
  runs: `trial1_by_agent` gains a fourth
  dropped count over deduped trial-1
  records, and the headline appends
  `reasoning dropped in X/Y trial-1
  run(s); field recorded since cycle 594`
  only when X>0 (silent on all historical
  records; regeneration byte-identical).
  `reasoning_dropped` is bool-validated
  in compare's records and results
  loaders and in merge_official
  (fail-clean parity with
  `patch_truncated`). Tests: headline
  disclosure RED->GREEN, bad-field
  entries in both validator suites, four
  existing trial1 shape assertions updated
  to the 4-element contract. Bench unit
  suite 82 tests OK. Dogfood cycle 595
  recorded: percent-encoding CLI from
  scratch (tools 5, errors 0, tok
  43810+12431, cached 33720) — PASS vs a
  hidden oracle checker (agent suite 29
  green; exact output incl. 120
  randomized round-trips and 230
  mutated strings).
  Scorecard: 586/596 projects.
- Bench headlines count degraded runs:
  `run_bench` and `run_official`
  `build_summary` gain
  `reasoning_dropped_runs`, and their
  headline lines append
  `· reasoning dropped in N run(s)` only
  when N>0 (silent otherwise, cycle-595
  parity for the published comparison).
  Tests
  `test_summary_counts_reasoning_dropped_runs` /
  `test_headline_counts_reasoning_dropped_runs`
  RED->GREEN (stdout-captured headline +
  summary JSON assertions in both
  runners); bench unit suite 84 tests OK;
  mock bench summary carries
  `reasoning_dropped_runs=0` with the
  unchanged headline. Dogfood cycle 596
  recorded: IPv6 canonicalizer CLI from
  scratch (tools 7, errors 0, tok
  68965+13018, cached 57504) — PASS vs a
  hidden oracle checker (agent suite 12
  green; exact output incl. 150
  randomized valid addresses and 150
  mutations).
  Scorecard: 587/597 projects.
- `list_files` gains any-permission
  filter: mapped from `find -perm /mode`
  (verified locally). Agent and MCP list
  now accept `mode_any` (octal mask string
  via the generalized `octal_arg` helper
  shared with exact `mode`) and the direct
  grammar a trailing `mode_any=<octal>`
  token (any order with the existing list
  tokens; malformed values fail by name):
  entries sharing no permission bit with
  the mask are skipped after exact mode
  with a fifteenth exact count in
  `list_files_capped_filtered` and a
  shared `list_mode_any_marker`
  disclosure. Schema property,
  description, and `/tools` syntax
  updated. Tests `list_mode_any_option`,
  `list_files_mode_any_argument`,
  `list_mode_any_tool`, and
  `direct_list_mode_any_token` RED->GREEN.
  Suites: 566 default / 600 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 597 recorded:
  date-info CLI from scratch (tools 6,
  errors 0, tok 61025+21835, cached
  49068) — PASS vs a hidden oracle
  checker (agent suite 18 green; exact
  output incl. 330 randomized/mutated
  cases).
  Scorecard: 588/598 projects.
- `list_files` gains all-permission
  filter: mapped from `find -perm -mode`
  (verified locally). Agent and MCP list
  now accept `mode_all` (octal mask via
  the generalized `octal_arg` helper
  shared by `mode`/`mode_any`) and the
  direct grammar a trailing
  `mode_all=<octal>` token (any order
  with the existing list tokens;
  malformed values fail by name):
  entries lacking any specified bit are
  skipped after `mode_any` with a
  sixteenth exact count in
  `list_files_capped_filtered` and a
  shared `list_mode_all_marker`
  disclosure — completing the
  exact/any/all permission triplet.
  Schema property, description, and
  `/tools` syntax updated. Tests
  `list_mode_all_option`,
  `list_files_mode_all_argument`,
  `list_mode_all_tool`, and
  `direct_list_mode_all_token`
  RED->GREEN (one compile fix during
  implementation: a dropped counter
  declaration re-added). Suites: 570
  default / 604 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 598 recorded: Adler-32
  CLI from scratch (tools 7, errors 0,
  tok 44730+16109, cached 30776) — PASS
  vs a hidden oracle checker (agent
  suite 19 green; exact output incl.
  chunk-boundary sizes and 40 randomized
  files).
  Scorecard: 589/599 projects.
- `list_files` gains newer-than-reference
  filter: mapped from `find -newer`
  (verified locally in earlier cycles).
  Agent and MCP list now accept
  `newer_than` (workspace-relative
  reference path resolved once via the
  `resolve_inside` jail; missing or
  unresolvable refuses by name) and the
  direct grammar a trailing
  `newer_than=<path>` token (any order
  with the existing list tokens; empty
  values fail by name): entries not
  modified strictly after the reference's
  lstat mtime are skipped after `mode_all`
  with a seventeenth exact count in
  `list_files_capped_filtered` and a
  shared `list_newer_marker` disclosure;
  metadata is fetched whenever
  `newer_than` is present. Schema
  property, description, and `/tools`
  syntax updated. Tests
  `list_newer_option`,
  `list_files_newer_argument`,
  `list_newer_tool`, and
  `direct_list_newer_token` RED->GREEN
  (several compile-iteration fixes during
  implementation from scripted arity
  updates). Suites: 574 default / 608
  http green; release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 599 recorded: Snowflake ID
  composer CLI from scratch (tools 8,
  errors 0, tok 69547+25174, cached
  53664) — PASS vs a hidden oracle
  checker (agent suite 25 green; exact
  IDs incl. 140 randomized/mutated
  cases).
  Scorecard: 590/600 projects.
- Provider parser stress net finds and
  fixes empty tool-call ids: first cycle
  under the stress-test-or-discard
  mission. Research via the configured
  `websearch` + webfetch: Anthropic,
  Demystifying evals for AI agents
  (2026-01-09) — capability vs regression
  suites, eval saturation (our 98%
  dogfood suite is regression signal;
  SWE-bench stays the capability
  signal), balanced should/should-not
  cases, grade outcomes not paths. A
  deterministic 4000-case mutation fuzz
  over `parse_chat_response` (byte
  flips, truncations, insertions,
  numeric mangling) plus 2000
  Retry-After tokens found a real bug:
  a tool call with missing/empty `id`
  parsed with `id=""`, risking
  within-turn result-pairing ambiguity
  before send-side sanitize runs. The
  parser now synthesizes `call-{n}` ids
  for missing/empty ids through the
  existing dedupe path. Test
  `parse_chat_response_survives_mutation_fuzz`
  RED (empty-id invariant) -> GREEN
  after fix; full parse suite green.
  Suites: 574 default / 608 http green
  (one warning from the new test fixed);
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 600 recorded:
  Base58 codec CLI from scratch (tools
  5, errors 0, tok 46146+17805, cached
  25272) — PASS vs a hidden oracle
  checker (agent suite 23 green; exact
  output incl. 120 randomized
  round-trips and 230 mutated strings).
  Scorecard: 591/601 projects.
- `list_files` gains ownership filter:
  mapped from `find -user` (GNU findutils
  manual via the configured websearch;
  verified locally: own-uid matches all
  fixtures, uid 0 none). Agent and MCP
  list now accept `user` (uid equality
  via `invalid_u64_arg`) and the direct
  grammar a trailing `user=<uid>` token
  (any order with the existing list
  tokens; malformed values fail by name):
  entries owned by another uid are skipped
  after `newer_than` with an eighteenth
  exact count in
  `list_files_capped_filtered` and a
  shared `list_user_marker` disclosure;
  uid comes from the entry's own
  `symlink_metadata` (unreadable metadata
  counts as non-matching, never a guessed
  uid). Schema property, description, and
  `/tools` syntax updated. Tests
  `list_user_option`,
  `list_files_user_argument`,
  `list_user_tool`, and
  `direct_list_user_token` RED->GREEN
  (several compile-iteration fixes from
  scripted arity updates). Suites: 578
  default / 613 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 601 recorded as FAIL on
  infrastructure, not product code: the
  server restart wiped /tmp including the
  API key file and the first dogfood
  workspace; the only candidate copy
  (~/.config/openrouter.env) is expired
  (401), so the rebuilt dogfood attempt
  made 0 tool calls and the hidden
  checker had nothing to check. Code
  lands on unit-suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/602 projects.
- Compaction stress net finds over-budget
  growth: a deterministic 3000-case
  mutation fuzz over `compact_head_tail`
  (unicode, decisive markers, control
  chars, empty/huge inputs, budgets
  0..600) plus 600 randomized
  `compact_messages` histories found that
  inputs marginally over budget GROW under
  compaction (382 chars out vs 362 in at
  budget 352) because marker overhead
  exceeds the elided chars.
  `compact_messages` already shrink-guarded
  its call site (cycle 502), but the seam
  itself did not. `compact_head_tail` now
  returns the input unchanged when the
  rendered form would not shrink. Test
  `compaction_survives_mutation_fuzz`
  RED (growth invariant) -> GREEN after
  fix; all 21 compaction tests pass.
  Suites: 579 default / 614 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 602 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): code
  lands on fuzz+suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/603 projects.
- Session-store string extraction decodes
  surrogate pairs: a deterministic
  4000-case mutation fuzz over
  `extract_string` plus escaped round-trip
  cases found that `\uXXXX` surrogate
  pairs (astral-plane characters as strict
  JSON writers emit them) decoded to
  replacement chars instead of the
  intended scalar — resumed transcripts
  containing emoji/CJK-ext characters
  written with surrogate escapes would be
  corrupted on load. The `\u` decoder now
  combines high+low surrogate escapes into
  the astral scalar (lone surrogates still
  degrade to U+FFFD). No panics in 4000
  mutated lines. Test
  `extract_string_survives_mutation_fuzz_and_roundtrips`
  RED (surrogate round-trip) -> GREEN
  after fix; session_store suite 17 tests
  green. Suites: 580 default / 614 http
  green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 603
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  code lands on fuzz+suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/604 projects.
- Argument-keys parser gains a
  generation+mutation stress net:
  `argument_keys` drives closed-schema
  unknown-argument rejection, so its
  depth tracking is now property-tested —
  1500 randomly generated valid JSON
  objects (nested same-name keys,
  escapes, unicode/astral keys, arrays)
  must reproduce the generator's tracked
  top-level keys exactly, and 3000
  mutated garbage inputs must never panic
  across `argument_keys`/
  `unknown_argument`. No bug found (net
  green first run, kept as regression
  protection for the schema-enforcement
  seam). Test
  `argument_keys_survives_mutation_fuzz_and_generation`.
  Suites: 581 default / 615 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 604 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): code
  lands on fuzz+suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/605 projects.
- Shell timeout stress net proves the
  group kill: `run_shell_timeout_kills_term_ignoring_group`
  adds the SIGTERM-ignoring case to the
  timeout suite — a `trap '' TERM` tree
  with a nested grandchild that would
  write a marker at 2s must still die at
  the 1s timeout via the process-group
  SIGKILL, return promptly, and preserve
  partial stdout. No bug found (kill path
  is already direct `libc::kill(-pgid,
  SIGKILL)`, cycle 144); kept as
  regression protection, closing the
  backlog stress item for shell timeouts
  (provider parsing 600, compaction 602,
  session extraction 603, argument keys
  604). Suites: 582 default / 616 http
  green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 605
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  code lands on stress+suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/606 projects.
- `list_files` gains group-ownership
  filter: mapped from `find -group` (GNU
  findutils manual via the configured
  websearch; verified locally: own-gid
  matches all fixtures, gid 0 none).
  Agent and MCP list now accept `group`
  (gid equality via `invalid_u64_arg`)
  and the direct grammar a trailing
  `group=<gid>` token (any order with the
  existing list tokens; malformed values
  fail by name): entries owned by another
  gid are skipped after `user` with a
  nineteenth exact count in
  `list_files_capped_filtered` and a
  shared `list_group_marker` disclosure;
  gid comes from the entry's own
  `symlink_metadata` (unreadable metadata
  counts as non-matching) — completing
  the ownership pair with cycle 601.
  Schema property, description, and
  `/tools` syntax updated. Tests
  `list_group_option`,
  `list_files_group_argument`,
  `list_group_tool`, and
  `direct_list_group_token` RED->GREEN
  (several compile-iteration fixes from
  scripted arity updates). Suites: 586
  default / 621 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 606 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): code lands on
  unit-suite evidence; dogfood must be
  re-run once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/607 projects.
- `list_files` gains inode filter: mapped
  from `find -inum` (GNU findutils manual
  via the configured websearch; verified
  locally: own inode matches its file,
  a nonexistent inode matches nothing).
  Agent and MCP list now accept `inum`
  (inode-number equality via
  `invalid_u64_arg`) and the direct
  grammar a trailing `inum=<n>` token
  (any order with the existing list
  tokens; malformed values fail by name):
  entries with a different inode are
  skipped after `group` with a twentieth
  exact count in
  `list_files_capped_filtered` and a
  shared `list_inum_marker` disclosure;
  the inode comes from the entry's own
  `symlink_metadata` (unreadable metadata
  counts as non-matching). Schema
  property, description, and `/tools`
  syntax updated. Tests
  `list_inum_option`,
  `list_files_inum_argument`,
  `list_inum_tool`, and
  `direct_list_inum_token` RED->GREEN
  (targeted list suite 97 passed; several
  arity iterations from the scripted
  24-arg update fixed by exact line
  positions). Suites: 590 default / 625
  http green after one transient
  `billing_429` failure on the first http
  run (targeted rerun and full http rerun
  both green, disclosed here); release
  http build ok; mock oracles OK then
  0/2. Dogfood cycle 607 recorded as FAIL
  on infrastructure again (expired key,
  401 before any tool call): code lands
  on unit-suite evidence; dogfood must be
  re-run once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/608 projects.
- `list_files` gains readable filter:
  mapped from `find -readable` (GNU
  findutils manual via the configured
  websearch; verified locally: a
  chmod-000 file is excluded, readable
  entries and directories kept). Agent
  and MCP list now accept `readable_only`
  (via `invalid_bool_arg`) and the direct
  grammar bare `readable_only` plus
  `readable_only=true/false` tokens (any
  order with the existing list tokens;
  malformed values fail by name): entries
  with no read permission bit are skipped
  after `inum` with a twenty-first exact
  count in `list_files_capped_filtered`
  and a shared `list_readable_marker`
  disclosure. The check is any of the
  three read bits in the entry's own
  mode (the mode-bit form, like cycle
  583's `executable_only`; not
  access(2)/ACL aware, disclosed in the
  doc comment), so fixtures are
  deterministic regardless of the caller.
  Schema property, description, and
  `/tools` syntax updated. Tests
  `list_readable_option`,
  `list_files_readable_argument`,
  `list_readable_tool`, and
  `direct_list_readable_token`
  RED->GREEN (targeted list suite 101
  passed; one test-expectation fix for
  name-sort order). Suites: 594 default /
  629 http green; release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 608 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): code lands on
  unit-suite evidence; dogfood must be
  re-run once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/609 projects.
- `list_files` gains writable filter:
  mapped from `find -writable` (GNU
  findutils manual via the configured
  websearch; verified locally: a
  chmod-444 file is excluded, writable
  entries and directories kept). Agent
  and MCP list now accept `writable_only`
  (via `invalid_bool_arg`) and the direct
  grammar bare `writable_only` plus
  `writable_only=true/false` tokens (any
  order with the existing list tokens;
  malformed values fail by name): entries
  with no write permission bit are
  skipped after `readable_only` with a
  twenty-second exact count in
  `list_files_capped_filtered` and a
  shared `list_writable_marker`
  disclosure. The check is any of the
  three write bits in the entry's own
  mode (the mode-bit form, like cycles
  583/608; not access(2)/ACL aware,
  disclosed in the doc comment) —
  completing the find access trio
  (executable 583, readable 608,
  writable 609). Schema property,
  description, and `/tools` syntax
  updated. Tests `list_writable_option`,
  `list_files_writable_argument`,
  `list_writable_tool`, and
  `direct_list_writable_token`
  RED->GREEN (targeted list suite 105
  passed). Suites: 598 default / 633
  http green; release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 609 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): code lands on
  unit-suite evidence; dogfood must be
  re-run once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/610 projects.
- Direct-grammar list parser gains a
  structure-aware mutation stress net
  (test-only, no production change):
  mapped from the Rust Fuzz Book's
  structure-aware fuzzing guidance
  (rust-fuzz.github.io/book — cargo-fuzz
  chapter, via the configured websearch).
  The hand-written token-peeling parser
  grew by one token family per cycle for
  ~80 cycles with no adversarial input
  net. Test
  `direct_list_grammar_mutation_never_panics`
  builds 2000 deterministic seeded
  `list`/`ls` inputs from a 57-token
  alphabet mixing valid filter tokens,
  malformed values (empty, negative,
  overflow, wrong-type), unknown tokens,
  unicode, duplicate tokens, and
  space/double-space/tab separators, and
  asserts no panic plus both outcomes
  exercised (>50 successes and >50
  `List failed` summaries, so the net
  cannot pass vacuously). Result: clean
  — no panic in 2000 cases (the parser
  splits with `rsplit_once` on whitespace
  chars, so token slicing is
  char-boundary safe). Kept as regression
  protection (cycles 604/605 precedent).
  Suites: 599 default / 634 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 610 recorded
  as FAIL on infrastructure again
  (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/611 projects.
- MCP line handler gains a
  structure-aware mutation stress net
  (test-only, no production change):
  mapped from the JSON-RPC 2.0
  Specification (jsonrpc.org/specification
  via the configured websearch): every
  answered response must carry the
  `jsonrpc` member, an `id` member, and
  standard error codes, and notifications
  must not be answered. The hand-rolled
  JSON scanner behind `handle_line` had
  only hand cases. Test
  `mcp_line_mutation_never_panics` builds
  2000 deterministic seeded lines (valid
  envelopes across initialize/ping/
  tools-list/tools-call with varied
  id/method/params pools, char-boundary
  truncations, garbage suffixes, bracket
  token soup, batch-wrapped payloads,
  gated write/shell calls under default
  config) and asserts no panic plus the
  envelope invariant on every answered
  response, with counters requiring
  answered>500, errors>100, successes>50,
  silent>20 so no path passes vacuously.
  Result: clean — no panic, envelope held
  on all 2000 cases. Kept as regression
  protection (cycles 604/605/610
  precedent). Suites: 600 default / 635
  http green; release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 611 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/612 projects.
- `list_files` gains samefile filter:
  mapped from `find -samefile` (GNU
  findutils manual via the configured
  websearch; verified locally: the
  reference file and its hard link share
  device+inode and both match, other
  files do not). Agent and MCP list now
  accept `samefile` (a workspace-relative
  reference path via `typed_string_arg`)
  and the direct grammar a
  `samefile=<path>` token (any order with
  the existing list tokens; empty values
  fail by name): the reference is
  resolved once through `resolve_inside`
  like cycle 599's `newer_than` (a missing
  reference refuses by name at the seam),
  and entries are kept only when their
  own device+inode equal the reference's
  own `symlink_metadata` dev+ino — applied
  after `writable_only` with a
  twenty-third exact count in
  `list_files_capped_filtered` and a
  shared `list_samefile_marker`
  disclosure. Schema property,
  description, and `/tools` syntax
  updated. Tests `list_samefile_option`,
  `list_files_samefile_argument`,
  `list_samefile_tool`, and
  `direct_list_samefile_token`
  RED->GREEN (targeted list suite 110
  passed; one test-expectation fix: the
  skipped count includes the subdirectory
  entry). Suites: 604 default / 639 http
  green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 612
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): code lands on unit-suite
  evidence; dogfood must be re-run once a
  valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/613 projects.
- `list_files` gains minimum-depth
  filter: mapped from `find -mindepth`
  (GNU findutils manual via the configured
  websearch; verified locally: `-mindepth
  2` keeps depth-2-and-deeper entries,
  `-mindepth 3` only the deepest). Agent
  and MCP list now accept `min_depth`
  (via `invalid_u64_arg`) and the direct
  grammar a `min_depth=<n>` token (any
  order with the existing list tokens;
  malformed values fail by name): entries
  whose workspace-relative depth (root
  children are depth 1) is below n are
  skipped after `samefile` with a
  twenty-fourth exact count in
  `list_files_capped_filtered` and a
  shared `list_min_depth_marker`
  disclosure. Entry depth is the
  component count of the
  workspace-relative path — the walk
  already yields workspace-rooted paths,
  so no walk change is needed — and
  `min_depth` beyond the max `depth`
  refuses by name at the seam like the
  other conflict validations. Schema
  property, description, and `/tools`
  syntax updated. Tests
  `list_min_depth_option`,
  `list_files_min_depth_argument`,
  `list_min_depth_tool`, and
  `direct_list_min_depth_token`
  RED->GREEN (targeted list suite 114
  passed). Suites: 608 default / 643 http
  green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 613
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): code lands on unit-suite
  evidence; dogfood must be re-run once a
  valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/614 projects.
- `list_files` gains link-target filter:
  mapped from `find -lname` (GNU findutils
  manual via the configured websearch;
  verified locally: `-lname real.txt`
  matches only the link storing that
  target, `-lname 'sub/*'` and `*.txt`
  match stored targets containing `/`).
  Agent and MCP list now accept `lname`
  (a glob via `typed_string_arg`) and the
  direct grammar an `lname=<glob>` token
  (any order with the existing list
  tokens; empty values fail by name, an
  unterminated character class refuses by
  name at the seam): only symlinks whose
  stored target (from `read_link`) matches
  the glob are kept — applied after
  `min_depth` with a twenty-fifth exact
  count in `list_files_capped_filtered`
  and a shared `list_lname_marker`
  disclosure; non-symlinks never match.
  Schema property, description, and
  `/tools` syntax updated. Tests
  `list_lname_option`,
  `list_files_lname_argument`,
  `list_lname_tool`, and
  `direct_list_lname_token` RED->GREEN
  (targeted list suite 118 passed; two
  test-expectation fixes on skipped
  counts and the pattern echoed in the
  marker). Suites: 612 default / 647 http
  green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 614
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): code lands on unit-suite
  evidence; dogfood must be re-run once a
  valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/615 projects.
- `list_files` gains symlink filter:
  mapped from `find -type l` (GNU
  findutils manual via the configured
  websearch; verified locally: `-type l`
  lists only the symlinks, while `-xtype`
  follows link targets under the default
  no-follow traversal, so `-type l` is
  the honest analog for this walk). Agent
  and MCP list now accept `symlinks_only`
  (via `invalid_bool_arg`) and the direct
  grammar bare `symlinks_only` plus
  `symlinks_only=true/false` tokens (any
  order with the existing list tokens;
  malformed values fail by name): only
  entries whose own (non-followed) type
  is a symbolic link are kept — applied
  after `lname` with a twenty-sixth exact
  count in `list_files_capped_filtered`
  and a shared `list_symlinks_marker`
  disclosure. Schema property,
  description, and `/tools` syntax
  updated. Tests `list_symlinks_option`,
  `list_files_symlinks_argument`,
  `list_symlinks_tool`, and
  `direct_list_symlinks_token`
  RED->GREEN (targeted list suite 122
  passed). Suites: 616 default / 651 http
  green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 615
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): code lands on unit-suite
  evidence; dogfood must be re-run once a
  valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/616 projects.
- `list_files` gains case-insensitive
  name filter: mapped from `find -iname`
  (GNU findutils manual via the configured
  websearch; verified locally: `-iname
  '*.txt'` matches both UPPER.TXT and
  lower.txt while `-name` is exact-case).
  Agent and MCP list now accept `iname`
  (a glob via `typed_string_arg`) and the
  direct grammar an `iname=<glob>` token
  (any order with the existing list
  tokens; empty values fail by name, an
  unterminated character class refuses by
  name at the seam): only entries whose
  name matches the glob ignoring case are
  kept — pattern and name are both folded
  with `to_lowercase`, so character-class
  ranges fold consistently — applied after
  `symlinks_only` with a twenty-seventh
  exact count in `list_files_capped_filtered`
  and a shared `list_iname_marker`
  disclosure. Schema property,
  description, and `/tools` syntax
  updated. Tests `list_iname_option`,
  `list_files_iname_argument`,
  `list_iname_tool`, and
  `direct_list_iname_token` RED->GREEN
  (targeted list suite 126 passed).
  Suites: 620 default / 655 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 616 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): code
  lands on unit-suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/617 projects.
- `list_files` gains relative-path glob
  filter: mapped from `find -path` (GNU
  findutils manual via the configured
  websearch; verified locally: `-path
  './sub/*'` matches entries under sub/
  at any depth and `-path '*.txt'`
  crosses `/`). Agent and MCP list now
  accept `relpath` (a glob via
  `typed_string_arg`) and the direct
  grammar a `relpath=<glob>` token (any
  order with the existing list tokens;
  empty values fail by name, an
  unterminated character class refuses by
  name at the seam): only entries whose
  workspace-relative path (components
  joined with `/`, no leading `./`
  prefix, directories matched without a
  trailing slash) matches the glob are
  kept — applied after `iname` with a
  twenty-eighth exact count in
  `list_files_capped_filtered` and a
  shared `list_relpath_marker`
  disclosure. Schema property,
  description, and `/tools` syntax
  updated. Tests `list_relpath_option`,
  `list_files_relpath_argument`,
  `list_relpath_tool`, and
  `direct_list_relpath_token`
  RED->GREEN (targeted list suite 130
  passed). Suites: 624 default / 659 http
  green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 617
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): code lands on unit-suite
  evidence; dogfood must be re-run once a
  valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/618 projects.
- `list_files` gains case-insensitive
  path glob filter: mapped from
  `find -ipath` (GNU findutils manual via
  the configured websearch; verified
  locally: `-ipath './SUB/*'` matches the
  lowercase sub/ tree while `-path` exact
  case matches nothing). Agent and MCP
  list now accept `ipath` (a glob via
  `typed_string_arg`) and the direct
  grammar an `ipath=<glob>` token (any
  order with the existing list tokens;
  empty values fail by name, an
  unterminated character class refuses by
  name at the seam): only entries whose
  workspace-relative path matches the glob
  ignoring case are kept — pattern and
  path are both folded with
  `to_lowercase`, like cycle 616 — applied
  after `relpath` with a twenty-ninth
  exact count in `list_files_capped_filtered`
  and a shared `list_ipath_marker`
  disclosure, completing the find
  name/path quartet (`include`, `iname`
  616, `relpath` 617, `ipath` 618). Schema
  property, description, and `/tools`
  syntax updated. Tests
  `list_ipath_option`,
  `list_files_ipath_argument`,
  `list_ipath_tool`, and
  `direct_list_ipath_token` RED->GREEN
  (targeted list suite 134 passed).
  Suites: 628 default / 663 http green
  after one transient embedded-billing
  failure on the first http run (targeted
  rerun and full http rerun both green,
  disclosed here); release http build ok;
  mock oracles OK then 0/2. Dogfood cycle
  618 recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): code lands on unit-suite
  evidence; dogfood must be re-run once a
  valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/619 projects.
- `list_files` gains case-insensitive
  link-target filter: mapped from
  `find -ilname` (GNU findutils manual,
  verified locally with the system man
  page and live runs: `-ilname
  'REAL.TXT'` matches a link storing
  `real.txt` while `-lname` exact-case
  matches nothing). Agent and MCP list
  now accept `ilname` (a glob via
  `typed_string_arg`) and the direct
  grammar an `ilname=<glob>` token (any
  order with the existing list tokens;
  empty values fail by name, an
  unterminated character class refuses by
  name at the seam): only symlinks whose
  stored target matches the glob ignoring
  case are kept — pattern and target are
  both folded with `to_lowercase` —
  applied after `ipath` with a thirtieth
  exact count in `list_files_capped_filtered`
  and a shared `list_ilname_marker`
  disclosure, completing the lname pair
  (614 exact, 619 case-insensitive).
  Schema property, description, and
  `/tools` syntax updated. Tests
  `list_ilname_option`,
  `list_files_ilname_argument`,
  `list_ilname_tool`, and
  `direct_list_ilname_token` RED->GREEN
  (targeted list suite 138 passed; one
  test-call arity fix adding the missing
  `ipath`-slot None). Suites: 632 default
  / 667 http green; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 619 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): code lands on
  unit-suite evidence; dogfood must be
  re-run once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/620 projects.
- `list_files` gains access-time
  reference filter: mapped from
  `find -anewer` (GNU findutils manual,
  verified locally with the system man
  page and live runs: only the file with
  atime strictly after the reference
  matches). Agent and MCP list now accept
  `anewer` (a workspace-relative
  reference path via `typed_string_arg`)
  and the direct grammar an
  `anewer=<path>` token (any order with
  the existing list tokens; empty values
  fail by name, a missing reference
  refuses by name at the seam): the
  reference is resolved once through
  `resolve_inside` like cycle 599's
  `newer_than`, and entries are kept only
  when their own `accessed()` time is
  strictly after the reference's own
  atime — applied after `newer_than`
  with a thirty-first exact count in
  `list_files_capped_filtered` and a
  shared `list_anewer_marker`
  disclosure; entry atime is read only
  when the filter is set. Schema
  property, description, and `/tools`
  syntax updated. Tests
  `list_anewer_option`,
  `list_files_anewer_argument`,
  `list_anewer_tool`, and
  `direct_list_anewer_token` RED->GREEN
  (targeted list suite 142 passed; atime
  fixtures set via `File::set_times`).
  Suites: 636 default / 671 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 620 recorded
  as FAIL on infrastructure again
  (expired key, 401 before any tool
  call): code lands on unit-suite
  evidence; dogfood must be re-run once a
  valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/621 projects.
- `list_files` gains change-time
  reference filter: mapped from
  `find -cnewer` (GNU findutils manual,
  verified locally with the system man
  page and live runs: only the
  latest-created file matches; same-second
  ctimes still order by nanoseconds).
  Agent and MCP list now accept `cnewer`
  (a workspace-relative reference path via
  `typed_string_arg`) and the direct
  grammar a `cnewer=<path>` token (any
  order with the existing list tokens;
  empty values fail by name, a missing
  reference refuses by name at the seam):
  the reference is resolved once through
  `resolve_inside` like cycles 599/620,
  and entries are kept only when their own
  ctime tuple (seconds, nanoseconds via
  `MetadataExt`, so same-second changes
  still order) is strictly after the
  reference's — applied after `anewer`
  with a thirty-second exact count in
  `list_files_capped_filtered` and a
  shared `list_cnewer_marker` disclosure,
  completing the time-reference trio
  (`newer_than` mtime 599, `anewer` atime
  620, `cnewer` ctime 621). Schema
  property, description, and `/tools`
  syntax updated. Tests
  `list_cnewer_option`,
  `list_files_cnewer_argument`,
  `list_cnewer_tool`, and
  `direct_list_cnewer_token` RED->GREEN
  (targeted list suite 146 passed;
  fixtures create old/ref/new files with
  5ms sleeps between creations because
  this filesystem quantizes ctimes to
  ~1ms ticks so back-to-back creations
  tie; cnewer tests stable across 3
  reruns). Suites: 640 default / 675 http
  green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 621
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): code lands on unit-suite
  evidence; dogfood must be re-run once a
  valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/622 projects.
- `stat_file` surfaces identity metadata:
  mapped from the GNU stat field set
  (`%X` atime, `%Z` ctime, `%u`/`%g` owner,
  `%i` inode, `%d` device, `%h` links;
  verified locally with `stat -c`).
  `StatInfo` gains `accessed_secs`
  (portable `accessed()`), `changed_secs`
  (ctime), `uid`, `gid`, `ino`, `dev` and
  `nlink` from the entry's own
  `symlink_metadata` (zero on non-Unix),
  and `format_stat` renders
  accessed/changed/uid-gid/inode-dev/links
  lines for files, directories, symlinks
  and others alike — making the same
  own-metadata fields the list filters act
  on (cycles 601-621) inspectable directly
  through the stat tool and its MCP parity
  surface. Test `stat_file_identity_fields`
  RED->GREEN (targeted stat suite 6
  passed; fixture sets atime via
  `File::set_times` and asserts struct
  fields and rendered lines against
  independent `symlink_metadata` reads).
  Suites: 641 default / 676 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 622 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): code
  lands on unit-suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/623 projects.
- Session store gains a
  structure-aware mutation stress net
  (test-only, no production change):
  mapped from the JSON Lines
  specification (jsonlines.org via the
  configured websearch: each line a valid
  JSON value terminated by a newline)
  against the store's torn-tail
  tolerance design. Test
  `session_store_mutation_never_panics`
  writes 2000 deterministic seeded
  mutated byte files (byte flips including
  invalid UTF-8, NUL, quotes and
  backslashes; insertions; truncations;
  slice duplications; every 50th a
  >256KiB single entry exercising the
  tail-window growth in `load_recent`) to
  the real store path and asserts no
  loader panics plus cross-loader
  invariants every iteration:
  `count() == load().len()`,
  `load_recent(1/3/6)` equals the suffix
  of `load()`, and `export_lines` length
  matches `load()`. Result: clean — all
  invariants held on all 2000 cases and
  >500 iterations still parsed entries.
  Kept as regression protection (cycles
  604/605/610/611 precedent). Suites: 642
  default / 677 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 623 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/624 projects.
- `list_files` gains access-time range
  filter: mapped from the `-amin`/`-atime`
  family (GNU findutils manual, verified
  via the system man page; websearch
  returned no results this cycle) in the
  epoch form cycle 581 used for mtime.
  Agent and MCP list now accept
  `min_atime`/`max_atime` (inclusive
  epoch-second bounds via
  `invalid_u64_arg`) and the direct grammar
  `min_atime=<sec>`/`max_atime=<sec>`
  tokens (any order with the existing list
  tokens; malformed values fail by name,
  inverted ranges refuse by name at the
  seam): only entries whose own
  `accessed()` time is inside the range are
  kept — applied after `cnewer` with a
  thirty-third exact count in
  `list_files_capped_filtered` and a shared
  `list_atime_marker` disclosure (accessed
  between/at-or-after/at-or-before wording
  mirroring `list_mtime_marker`). Schema
  properties, description, and `/tools`
  syntax updated. Tests
  `list_atime_range_option`,
  `list_files_atime_argument`,
  `list_atime_tool`, and
  `direct_list_atime_token` RED->GREEN
  (targeted list suite 150 passed;
  test-call arity fixed by exact slot
  dumps after two initial miscounts).
  Suites: 646 default / 681 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 624 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): code
  lands on unit-suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/625 projects.
- `list_files` gains change-time range
  filter: mapped from the `-cmin`/`-ctime`
  family (GNU findutils manual, verified
  via the system man page; websearch
  returned no results this cycle) in the
  epoch form used for mtime (581) and
  atime (624). Agent and MCP list now
  accept `min_ctime`/`max_ctime`
  (inclusive epoch-second bounds via
  `invalid_u64_arg`) and the direct grammar
  `min_ctime=<sec>`/`max_ctime=<sec>`
  tokens (any order with the existing list
  tokens; malformed values fail by name,
  inverted ranges refuse by name at the
  seam): only entries whose own ctime
  seconds are inside the range are kept —
  applied after the atime range with a
  thirty-fourth exact count in
  `list_files_capped_filtered` and a shared
  `list_ctime_marker` disclosure (changed
  between/at-or-after/at-or-before wording
  mirroring cycles 581/624), completing the
  epoch time-range trio (mtime 581, atime
  624, ctime 625). Schema properties,
  description, and `/tools` syntax updated.
  Tests `list_ctime_range_option`,
  `list_files_ctime_argument`,
  `list_ctime_tool`, and
  `direct_list_ctime_token` RED->GREEN
  (targeted list suite 154 passed; ctime
  fixtures bump files via chmod until
  strictly ordered by second because
  ctimes cannot be set directly and this
  filesystem quantizes them). Suites: 650
  default / 685 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 625 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): code lands on
  unit-suite evidence; dogfood must be
  re-run once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/626 projects.
- Bench perf parsers gain a mutation
  stress net and a crash fix: the two
  duplicated perf-line regexes
  (`run_bench.parse_perf`,
  `run_official.perf_metrics`) had only
  hand cases since the format grew
  cached/reasoning/dropped segments
  (cycles 592-594). New test
  `test_perf_parsers_agree_on_generated_and_mutated_lines`
  generates 400 lines from the exact Rust
  `render_turn_to` format (perf/tok/cost/
  cached plus optional reasoning and
  dropped suffixes, optional ANSI wrap,
  decoy earlier perf lines) asserting
  exact parsed values, then 3000
  char-mutated variants asserting no
  crash and agreement between the parsers
  on shared keys. The net immediately
  found a real bug: a mutated cost with a
  trailing extra dot (`761.2679.`) made
  `float()` raise `ValueError` because
  the cost character class admitted
  strings `float` rejects — agent output
  quoting perf-shaped text could crash
  bench accounting. Fix: the cost group
  in both regexes is tightened to digits
  with an optional fractional part, so
  matched text is always a valid float
  (genuine fixed-4-decimal costs are
  unaffected). Bench suites: 85 tests
  green (was 84); mock oracles OK then
  0/2. Dogfood cycle 626 recorded as FAIL
  on infrastructure again (expired key,
  401 before any tool call): fix lands on
  fuzz+suite evidence; dogfood must be
  re-run once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/627 projects.
- `compare.py` headline aggregation gains
  a mutation stress net (test-only, no
  production change): `load()` performs
  extensive named validation (cycles
  402-440 and later), but only hand cases
  covered the mutated-file space.
  `CompareMutationNetTests` generates 1500
  mutated results files (type flips, value
  replacements and deletions across
  records, results and summary fields of
  a valid base file) and drives them
  through the real `load()` gate,
  asserting each mutated file either
  loads cleanly or refuses by name with
  `SystemExit` — never an unhandled
  exception — and that load-success cases
  satisfy headline invariants against an
  independent reference aggregation
  (`trial1_by_agent` exact agreement
  including dupes, resolved/infra/dropped
  within totals, repeat-consistency
  all-pass within any-pass within
  multi-trial instances,
  `aggregate_results` bounds). One
  test-generator bug was found and fixed
  during development (mutating a records
  value already replaced by a scalar).
  Result: clean — validation and
  aggregators held on all 1500 cases with
  both load-success and refusal paths
  exercised (>200 each). Kept as
  regression protection (cycles
  604/605/610/611/623/626 precedent).
  Bench suites: 86 tests green; mock
  oracles OK then 0/2. Dogfood cycle 627
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/628 projects.
- `list_files` gains birth-time reference
  filter: mapped from `-newerBm` (GNU
  findutils manual; this system's find
  rejects the predicate outright while
  `stat` and Rust `created()` expose
  birth times — verified directly with a
  probe binary showing strict ns ordering
  old/ref/new before building). Agent and
  MCP list now accept `bnewer` (a
  workspace-relative reference path via
  `typed_string_arg`) and the direct
  grammar a `bnewer=<path>` token (any
  order with the existing list tokens;
  empty values fail by name, a missing
  reference refuses by name at the seam):
  the reference is resolved once through
  `resolve_inside` like cycles 599/620/621,
  and entries are kept only when their own
  birth-time tuple (seconds, nanoseconds
  via `Metadata::created`) is strictly
  after the reference's — applied after
  the ctime range with a thirty-fifth
  exact count in `list_files_capped_filtered`
  and a shared `list_bnewer_marker`
  disclosure. Unavailable birth times read
  as epoch 0 on both sides (disclosed in
  the doc comment). Schema property,
  description, and `/tools` syntax updated.
  Tests `list_bnewer_option`,
  `list_files_bnewer_argument`,
  `list_bnewer_tool`, and
  `direct_list_bnewer_token` RED->GREEN
  (targeted list suite 158 passed; bnewer
  tests stable across 2 reruns; fixtures
  created old/ref/new with 5ms sleeps).
  Suites: 654 default / 689 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 628 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): code
  lands on unit-suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/629 projects.
- `list_files` gains birth-time range
  filter: the epoch-form companion to
  cycle 628 `bnewer` (GNU find has no
  `-bmin`/`-btime` predicate — birth time
  is exposed only via `-printf %B` and
  `-newerBm`, the latter rejected by this
  system's find; verified via the system
  man page and local runs). Agent and MCP
  list now accept `min_btime`/`max_btime`
  (inclusive epoch-second bounds via
  `invalid_u64_arg`) and the direct grammar
  `min_btime=<sec>`/`max_btime=<sec>`
  tokens (any order with the existing list
  tokens; malformed values fail by name,
  inverted ranges refuse by name at the
  seam): only entries whose own birth-time
  seconds are inside the range are kept —
  applied after `bnewer` with a
  thirty-sixth exact count in
  `list_files_capped_filtered` and a shared
  `list_btime_marker` disclosure (born
  between/at-or-after/at-or-before wording
  mirroring cycles 581/624/625). Schema
  properties, description, and `/tools`
  syntax updated. Tests
  `list_btime_range_option`,
  `list_files_btime_argument`,
  `list_btime_tool`, and
  `direct_list_btime_token` RED->GREEN
  (targeted list suite 162 passed;
  fixtures recreate files until their
  birth-second strictly advances, because
  birth times cannot be set directly and
  plain second-boundary waits flaked
  under parallel load; stable across 3
  reruns). Suites: 658 default / 693 http
  green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 629
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): code lands on unit-suite
  evidence; dogfood must be re-run once a
  valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/630 projects.
- `stat_file` gains birth-time field:
  mapped from the GNU stat `%W` field
  (birth epoch seconds, 0 if unknown;
  verified locally with `stat -c`;
  websearch returned no results this
  cycle). `StatInfo` gains `born_secs`
  from the cycle-628 `entry_btime`
  helper (seconds component; 0 when the
  filesystem exposes no birth time),
  computed once in `stat_file` for all
  kinds, and `format_stat` renders a
  `born:` line after `changed:` —
  completing the stat time quartet
  (modified/accessed/changed/born) that
  mirrors the list time filters
  (cycles 581-629). Test
  `stat_file_birth_field` RED->GREEN
  (targeted stat suite 7 passed;
  assertion against an independent
  `created()` read of the fixture).
  Suites: 659 default / 694 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 630 recorded
  as FAIL on infrastructure again
  (expired key, 401 before any tool
  call): code lands on unit-suite
  evidence; dogfood must be re-run once a
  valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/631 projects.
- Dogfood recorder gains a mutation
  stress net and a bidi-control intake
  fix: `validate()` refused Cc control
  characters in text fields (CWE-150),
  but bidi/format controls (Unicode
  category Cf, e.g. U+200F and U+202E)
  passed intake and reached rendered
  `docs/DOGFOOD.md` output, where they
  can visually reorder text. New
  `benchmarks/test_record_dogfood.py`
  mutates a valid record 1500 times
  (type flips, deletions, unknown keys,
  benign per-key values, and control/
  bidi strings in text fields),
  asserting each record either refuses
  by name with `SystemExit` or validates
  and renders with no Cc or bidi
  controls. The net immediately found
  the gap (U+200F reached rendered
  output). Fix: `validate()` now also
  refuses the bidi control set (U+061C,
  U+200E/U+200F, U+202A-U+202E,
  U+2066-U+2069) in
  project/checker/commit/features. An
  initial under-exercised success
  counter was fixed by adding benign
  per-key mutations so render assertions
  run on hundreds of successes. Bench
  suites: 88 tests green (86 + 2 new);
  mock oracles OK then 0/2. Dogfood
  cycle 631 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): fix lands on
  fuzz+suite evidence; dogfood must be
  re-run once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/632 projects.
- `merge_official` gains a mutation
  stress net and a non-finite intake fix:
  `validate_candidate` finite-checked only
  the known numeric fields, so a
  `NaN`/`Infinity` hiding in an unknown
  or nested field was merged and written
  into `official.json` as a non-strict
  JSON token — against the module
  docstring guard. New
  `MergeMutationNetTests` drives 600
  mutated candidate merges through the
  real `main()` (exact dupes, new keys,
  superseding records, mutated typed and
  unknown/nested fields including
  NaN/Infinity), asserting refusals
  leave the destination byte-identical
  and successful merges stay
  strict-JSON-clean with every record
  re-validating, summary matching
  `recompute_summary`, and no exact
  duplicates. The net immediately found
  the escape (`Infinity` reached the
  destination). Fix: `validate_candidate`
  now recursively refuses any
  non-finite float anywhere in the
  record. Bench suites: 89 tests green;
  mock oracles OK then 0/2. Dogfood
  cycle 632 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): fix lands on
  fuzz+suite evidence; dogfood must be
  re-run once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/633 projects.
- Cross-validator agreement net
  (test-only, no production change): the
  two record validators that claim to
  mirror each other (`compare.load`
  records section and
  `merge_official.validate_candidate`)
  are separate implementations that can
  drift as fields are added (the intake
  gaps of cycles 631-632 were found in
  exactly this seam). New
  `CrossValidatorAgreementTests` drives
  1200 seeded mutations on the shared
  typed fields (trial, resolved, token
  counts, patch fields, verdicts,
  tamper_files, timeouts, seconds/cost)
  through both gates, asserting
  accept/refuse agreement on every
  shared field, plus a separate test
  pinning the two known intentional
  asymmetries (merge refuses empty/blank
  agent or instance_id and non-string
  status; compare.load accepts both
  because its aggregations are type-safe
  there). Result: clean — no drift found
  on shared fields today; the net stands
  as regression protection against
  future one-sided validator edits.
  Bench suites: 91 tests green; mock
  oracles OK then 0/2. Dogfood cycle 633
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/634 projects.
- Glob matcher gains a differential
  stress net (test-only, no production
  change): seven list/grep filters depend
  on `parse_glob`/`glob_match` (include,
  exclude, exclude_dir, lname/ilname,
  iname, relpath/ipath) but had only hand
  cases. New test
  `glob_matcher_differential_fuzz`
  cross-checks the DP matcher against an
  independent recursive reference matcher
  over 4000 structured generated patterns
  (stars, anys, literals including
  unicode and backslash, negated classes,
  forward and reversed ranges) and
  generated names, asserting exact
  agreement plus matched/unmatched
  counters >200 each so neither outcome
  passes vacuously; a second loop fuzzes
  arbitrary pattern soup through
  `parse_glob`+`glob_match` asserting no
  panic. Result: clean — DP and recursive
  matchers agreed on all 4000 cases. Kept
  as regression protection (cycles
  604/605/610/611/623/626/627/633
  precedent). Suites: 660 default / 695
  http green; release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 634 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/635 projects.
- `list_files` gains used-days range
  filter: mapped from `find -used`
  (GNU findutils manual, verified via
  the system man page and live runs:
  accessed n days after status change,
  signed day counts via floor division).
  Agent and MCP list now accept
  `min_used_days`/`max_used_days`
  (inclusive signed day bounds via
  `invalid_i64_arg`) and the direct
  grammar `min_used_days=<n>`/
  `max_used_days=<n>` tokens (optional
  leading minus; any order with the
  existing list tokens; malformed values
  fail by name, inverted ranges refuse by
  name at the seam): only entries whose
  `floor((atime-ctime)/86400)` is inside
  the range are kept — applied after the
  btime range with a thirty-seventh
  exact count in
  `list_files_capped_filtered` and a
  shared `list_used_marker` disclosure.
  Schema properties, description, and
  `/tools` syntax updated. Tests
  `list_used_range_option`,
  `list_files_used_argument`,
  `list_used_tool`, and
  `direct_list_used_token` RED->GREEN
  (targeted list suite 166 passed; atime
  fixtures offset from each file's own
  ctime). Suites: 664 default / 699 http
  green after one transient
  embedded-billing failure on the first
  http run (targeted rerun and full http
  rerun both green, disclosed here);
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 635 recorded
  as FAIL on infrastructure again
  (expired key, 401 before any tool
  call): code lands on unit-suite
  evidence; dogfood must be re-run once a
  valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/636 projects.
- Read windows gain a differential fuzz
  net (test-only, no production change):
  the streaming `read_window_capped`
  decoder backs char-offset paging,
  1-based line windows and tail windows,
  but each mode had only hand cases. New
  test `read_windows_differential_fuzz`
  cross-checks all three public entry
  points (`read_range_capped`,
  `read_line_range_capped`,
  `read_line_tail_capped`) against an
  independent whole-content reference
  model over 60 generated valid-UTF-8
  contents (random lines with unicode
  and astral chars, missing trailing
  newline, empty files, one >8KiB line
  straddling chunk refills) with 2400
  random windows, asserting exact text,
  has_more, total-lines and tail
  start-line agreement. Malformed UTF-8
  is excluded by design (streaming
  boundaries there are documented
  approximate). Result: clean —
  streaming and reference agreed on all
  2400 windows. Kept as regression
  protection (cycles
  604/605/610/611/623/626/627/633/634
  precedent). Suites: 665 default / 700
  http green; release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 636 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/637 projects.
- `list_files` gains maximum hardlink
  filter: mapped from `find -links`
  (GNU findutils manual, verified via
  the system man page and live runs:
  exact-count and greater-than forms).
  Agent and MCP list now accept
  `max_links` (via `invalid_u64_arg`)
  and the direct grammar a
  `max_links=<n>` token (any order with
  the existing list tokens; malformed
  values fail by name, inverted ranges
  refuse by name at the seam): only
  entries whose hardlink count is at
  most the bound are kept — applied
  after `min_links` sharing the existing
  `links_skipped` counter (no new tuple
  element), with `list_links_marker`
  extended to `(min, max, count)`
  (outside-range wording for the
  both-bounds case, legacy fewer-than
  wording preserved for min-only).
  Schema property, description, and
  `/tools` syntax updated. Tests
  `list_max_links_option`,
  `list_files_max_links_argument`,
  `list_max_links_tool`, and
  `direct_list_max_links_token`
  RED->GREEN (targeted list suite 170
  passed). Suites: 669 default / 704
  http green; release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 637 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): code lands on
  unit-suite evidence; dogfood must be
  re-run once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/638 projects.
- Grep line selection gains a
  differential fuzz net (test-only, no
  production change): default-option
  `grep_capped` (literal needle,
  case-sensitive, no context) is
  cross-checked against an independent
  whole-content reference over 30
  generated workspaces (two text files
  with unicode/astral lines, missing
  trailing newline cases, a
  NUL-containing binary file grep must
  skip, a pruned `target/` tree) across
  11 needles including regex metachars
  and case variants, asserting exact
  parsed (relpath, line, text) tuples,
  returned count and no-truncation for
  all 330 searches. Long-line windowing
  (>500 chars) is excluded by generating
  short lines (documented separately).
  Result: clean — streaming selection
  and reference agreed on all cases.
  Kept as regression protection (cycles
  604/605/610/611/623/626/627/633/634/636
  precedent). Suites: 670 default / 705
  http green; release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 638 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/639 projects.
- Grep differential net extended to
  case-insensitive, word-match and invert
  modes (test-only extension of cycle
  638, no production change): the
  reference model now mirrors
  `match_occurrences` semantics
  (lowercased haystack/needle for ci,
  alphanumeric-plus-underscore word
  boundaries, predicate flip for invert)
  and the corpus loops six mode
  combinations per needle. The extension
  immediately found one disagreement
  that proved to be a reference-model
  bug, not a product bug: generator line
  lists do not map 1:1 to file lines
  when the final generated line is empty
  and no trailing newline is written
  (Rust `lines()` semantics); fixing the
  reference to derive lines from the
  written content made all 1980 searches
  (30 workspaces x 11 needles x 6 modes)
  agree. Suites: 670 default / 705 http
  green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 639
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/640 projects.
- Grep differential net extended to
  only-matching occurrence merging
  (test-only extension of cycles
  638-639, no production change): four
  multi-needle searches per workspace
  (primary needle plus extra_patterns
  extras, including overlapping needles
  like nee/eedl and unicode patterns)
  cross-check `grep_capped`
  only_matching output against an
  independent reference implementing the
  documented GNU -o merge rule
  (occurrences from all needles sorted
  by (start, needle order), kept
  greedily non-overlapping). Result:
  clean — all 2100 searches (1980
  selection + 120 only-matching) agreed
  exactly on tuples, counts and
  no-truncation. Suites: 670 default /
  705 http green (test extended, counts
  unchanged); release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 640 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/641 projects.
- Grep differential net extended to
  whole-line, count-only and files-only
  modes (test-only extension of cycles
  638-640, no production change):
  whole-line selection (trimmed equality,
  case-insensitive variant folds both
  sides), count-only per-file counts
  (returned total counts emitted files,
  per cycle 554 hand-test semantics —
  the extension initially asserted the
  match total and was corrected against
  that documented contract), and
  files-only matching-file lists now
  cross-check against the reference over
  the same 30 workspaces and 11 needles.
  Result: clean — all 3420 searches
  (1980 selection + 120 only-matching +
  660 whole-line + 660 count/files-only)
  agreed exactly. Suites: 670 default /
  705 http green (test extended, counts
  unchanged); release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 641 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/642 projects.
- Grep differential net extended to
  context windows (test-only extension
  of cycles 638-641, no production
  change): symmetric context, asymmetric
  context_before/context_after, and mixed
  (1,2) windows cross-check against an
  independent reference implementing the
  cycle 537 emission rules (ctx
  resolution context>0 sets both sides,
  overlapping windows emit each line
  once via last-emitted progression,
  match lines take colon separators and
  context lines dash separators, trimmed
  bounded line content, cap counts
  matches only). Result: clean — all
  3860 searches (1980 selection + 120
  only-matching + 660 whole-line + 660
  count/files-only + 440 context)
  agreed exactly. Suites: 670 default /
  705 http green (test extended, counts
  unchanged); release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 642 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/643 projects.
- Grep differential net extended to
  byte-offset emission (test-only
  extension of cycles 638-642, no
  production change): default-mode
  byte_offset hits (with and without
  suppress_filename) cross-check against
  an independent reference computing
  line-start byte offsets cumulatively
  over content-derived lines (byte
  length plus newline per preceding
  line) and trimmed line text. Result:
  clean — all 4520 searches (3860 prior
  modes + 660 byte-offset) agreed
  exactly on sorted raw hit strings,
  counts and no-truncation. Suites: 670
  default / 705 http green (test
  extended, counts unchanged); release
  http build ok; mock oracles OK then
  0/2. Dogfood cycle 643 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/644 projects.
- Grep differential net extended to cap
  semantics (test-only extension of
  cycles 638-643, no production change):
  global max and max_per_file caps
  cross-check against a walk-order room
  simulation (a file whose raw match
  count exceeds remaining room probes
  past the cap even when per-file
  display would fit, so truncation
  follows the probe; per-file suppression
  alone never marks global truncation and
  discloses via its own marker). One
  initial disagreement was the reference
  simplification (truncation iff
  per-file-capped total exceeds cap);
  modeling the room simulation resolved
  it with all 6720 searches (5400 prior
  modes + 1320 cap) agreeing on shown
  counts, subset validity, per-file
  bounds and truncation flags. Suites:
  670 default / 705 http green (test
  extended, counts unchanged); release
  http build ok; mock oracles OK then
  0/2. Dogfood cycle 644 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/645 projects.
- Edit seam gains a differential fuzz
  net (test-only, no production change):
  `edit_replace` (single, replace-all and
  nth-occurrence scopes) is cross-checked
  against an independent char-based
  non-overlapping occurrence model over
  800 generated cases (unicode contents,
  overlapping find patterns like `aa` in
  `aaaa`, replacement text containing the
  find string, empty replacements,
  occurrence 0 and out-of-range refusals,
  scope-combination refusals), asserting
  exact resulting file contents or
  byte-identical files on refusal plus
  the returned replacement count. One
  reference-helper index bug was found
  and fixed during development (1-based
  vs 0-based splice selection). Result:
  clean — all 800 cases agreed. Kept as
  regression protection (cycles
  604/605/610/611/623/626/627/633/634/636/
  638-644 precedent). Suites: 671
  default / 706 http green after two
  distinct transient provider-test
  failures on full http runs (targeted
  reruns and a final full rerun all
  green, disclosed here); release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 645 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/646 projects.
- Write/append seam gains a differential
  fuzz net (test-only, no production
  change): `write_file` (create-only
  pre-check including dangling symlinks,
  identical-content no-op guard, readonly
  refusal, mode preservation on overwrite,
  symlink replacement) and `append_file`
  (empty refusal before creation,
  non-regular refusal, readonly open
  failure, create-on-append) are
  cross-checked against an independent
  state model over 500 generated setups
  (absent, regular 0644/0600/0444,
  directory, symlink to file, dangling
  symlink; nested paths; unapproved
  calls), asserting refusal leaves
  byte-identical state and success lands
  exact bytes with preserved modes.
  Result: clean — all 500 cases agreed.
  Kept as regression protection (cycles
  604/605/610/611/623/626/627/633/634/636/
  638-645 precedent). Suites: 672
  default / 707 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 646 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/647 projects.
- `list_files` gains btime sort key:
  `sort=btime` orders entries newest
  birth first (ties by ascending path,
  reverse flips the whole order) via the
  cycle-628 `entry_btime` helper carried
  on the walk rows tuple (computed in
  the metadata branch; the name-sort
  fast path keeps epoch placeholders) —
  pairing the bnewer/btime filters
  (cycles 628-629) with the existing
  name/size/mtime keys. Seam validation
  and its refusal message updated to
  name,size,mtime,or btime and the
  provider sort description documents
  the new key; agent/MCP/direct sort
  tokens needed no changes beyond the
  seam accepting the value. Tests
  `list_btime_sort_option` (incl.
  reverse), `list_files_btime_sort_argument`
  (incl. bogus-key refusal),
  `list_btime_sort_tool`, and
  `direct_list_btime_sort_token`
  RED->GREEN (targeted list suite 174
  passed; two test-pattern arity fixes
  during development). Suites: 676
  default / 711 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 647 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): code lands on
  unit-suite evidence; dogfood must be
  re-run once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/648 projects.
- Undo journal gains a differential fuzz
  net (test-only, no production change):
  randomized push/pop/reload operations
  on a real Agent (160 ops, binary
  snapshots including empty and absent
  markers, nested paths) are cross-checked
  after every operation against an
  independent stack model (depth cap 20
  oldest-dropped, empty frames no-op),
  asserting undo_depth, exact journal
  replay via `load_undo_frames`,
  fresh-Agent reload depth, and exact
  filesystem bytes or absence after each
  pop; a second phase replays 400 mutated
  journal lines (garbage, blank, bad
  base64, missing fields, stray frame/pop
  markers) against a reference
  implementation of the documented line
  semantics. Result: clean — all
  operations and replay cases agreed.
  Kept as regression protection (cycles
  604/605/610/611/623/626/627/633/634/636/
  638-647 precedent). Suites: 677
  default / 712 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 648 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/649 projects.
- Compaction gains an exact-accounting
  differential net (test-only, no
  production change): the cycle-602 net
  proved never-grow only loosely (budget
  plus 64 allowance) and never verified
  the marker's claimed elided count or
  the decisive segment cap/provenance.
  Over 3000 generated contents (decisive
  lines, oversized decisive lines with
  buried markers, CRLF, unicode, astral
  chars) at budgets 0..2000,
  `compact_head_tail` output must equal
  the exactly reconstructed
  head/segment/tail rendering, or the
  input exactly when that rendering would
  not shrink; the parsed marker elision
  must equal count minus kept chars with
  kept within budget, exactly one marker
  present, head/tail preserved as
  prefix/suffix, and every decisive
  segment line must come from the input,
  be decisive (or a marker window at cap),
  and fit the quarter-budget cap. Result:
  clean — all 3000 cases agreed. Kept as
  regression protection (cycles
  602/604/605/610/611/623/626/627/633/634/
  636/638-648 precedent). Suites: 678
  default / 713 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 649 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/650 projects.
- Provider response parser gains a
  semantic differential net (test-only,
  no production change; http-gated like
  the parser): the cycle-600
  byte-mutation net asserted only that
  surviving calls have name and id, never
  Ok/Err correctness, content flattening,
  call precedence, or refusal mapping.
  Over 2400 structured generations
  (top-level and choice-level error
  shapes including false and 0, choices
  missing/empty/null/wrong-type/
  non-object, message missing/null/
  string, content as string/number/bool/
  object/part-arrays with text and
  refusal parts, tool_calls in function/
  custom/top-level-custom shapes with
  numeric/empty/dup/missing ids and
  object/null arguments, legacy
  function_call, refusal strings, usage
  string/float/negative/NaN encodings)
  `parse_chat_response` is cross-checked
  against a reference model: Err exactly
  on non-null top or choice error or
  missing/empty choices; content equals
  the part-flattening model with refusal
  mapping to content_filter; calls equal
  the precedence model (function over
  custom over top-level custom, arguments
  stringified with null as empty object,
  ids synthesized call-n then deduped
  with numeric suffixes, legacy only when
  no modern call survives) with names,
  arguments and order exact, ids unique,
  cost finite and nonnegative. Two
  generation-balance corrections during
  development (error-heavy pools gave
  only 99 Ok cases; iterations raised
  1200 to 2400). Result: clean — all 2400
  cases agreed. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-649 precedent). Suites: 678
  default (unchanged, parser is
  http-gated) / 714 http green; release
  http build ok; mock oracles OK then
  0/2. Dogfood cycle 650 recorded as FAIL
  on infrastructure again (expired key,
  401 before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/651 projects.
- Path jail gains a differential fuzz
  net (test-only, no production change;
  unix-gated for symlinks): existing
  jail tests covered hand-picked escapes
  and one direct symlink-out, but not
  generated trees or path shapes. Over
  2000 generated path strings (segments
  including dotdot, dot, empty, symlinks,
  files, new names; leading-slash and
  absolute-inside-workspace forms)
  against a generated tree (absolute and
  relative symlink escapes, inside
  aliases absolute and relative, a chain
  that leaves the jail and re-enters via
  an outside link back inside as pinned
  final-canonical-containment semantics,
  dangling link, self-loop),
  `resolve_inside` is cross-checked
  against an independent model of the
  documented semantics (absolute or any
  ParentDir refuses; otherwise the
  longest existing ancestor of the
  lexical candidate must canonicalize
  inside the canonical workspace),
  asserting exact classification and
  exact lexical join on Ok plus lexical
  containment. Nonexistent-workspace
  lexical fallback pinned separately.
  Result: clean — all 2000 cases agreed.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-650 precedent). Suites: 679
  default / 715 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 651 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/652 projects.
- Diff seam gains a roundtrip/minimality
  and render-accounting differential net
  (test-only, no production change):
  hand tests covered specific diff
  cases, but Context+Remove replaying
  old, Context+Add replaying new,
  context count equalling an independent
  DP LCS length, and render marker
  arithmetic were never checked over
  generated shapes. Over 1500 generated
  old/new pairs (small alphabet with
  duplicates, empty lines, occasional
  300-char lines) `line_diff` replay and
  exact LCS-minimal context/remove/add
  counts are asserted; over 800 larger
  pairs (up to 260 lines) `render_diff`
  is asserted bounded at 241 lines with
  max rendered line 230 chars and exact
  accounting: when the global elision
  marker is present its count plus
  rendered diff lines equals the diff
  length with run-elided lines a subset
  of the global count, otherwise rendered
  plus run-elided equals the diff length.
  Two reference-accounting corrections
  during development (per-run markers
  initially omitted from the sum; global
  marker found to already include
  run-elided lines, so adding both
  double-counted by 3). Result: clean —
  all 2300 cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-651 precedent). Suites: 680
  default / 716 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 652 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/653 projects.
- Config loader gains a parse and trust
  differential net (test-only, no
  production change): `parse_kv` and
  `merge_file` trust filtering were
  hand-tested but never cross-checked
  over generated inputs. Phase 1 compares
  `parse_kv` against a reference line
  model over 2000 generated texts
  (comments, both delimiters with
  first-occurrence splitting, mixed case
  keys, orphan delimiters, tabs, single
  and double BOM). Phase 2 merges 600
  generated config files trusted and
  untrusted and compares every typed
  field plus the raw values map against a
  reference model of the documented rules
  (untrusted sources cannot set endpoint
  or enable allow_shell/auto_approve/
  unattended under any boolean spelling,
  blank identity values keep current
  values, numeric values clamp 1..200 and
  1..600 with fallback to current on parse
  failure, lessons keys record source
  trust). Result: clean — all 2600 cases
  agreed. Kept as regression protection
  (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-652 precedent). Suites: 681
  default / 717 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 653 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/654 projects.
- CLI argument parser gains a
  differential fuzz net (test-only, no
  production change): `parse_args`
  precedence rules were hand-tested but
  never cross-checked over generated
  argv. Over 4000 generated argument
  vectors (flags in separate and equals
  forms, value-like and blank tokens,
  subcommand words in mixed case, bare
  help/version words, double-dash
  separator, single dash, unknown short
  and long flags, numeric overflow
  tokens), `parse_args` is compared
  against a reference model of the
  documented semantics: early
  help/version return preserving
  accumulated fields, prompt-only mode
  after double dash, value consumption
  with blank and double-dash-prefixed
  rejection (max-turns parses instead),
  unknown-flag refusal, case-folded
  subcommands only while prompt parts
  are empty, sole-word bare
  help/version dispatch only when not
  consumed after the separator, and the
  post-loop validation order (unexpected
  arguments, tui scope, yes scope,
  verify/lessons scope, config-flag
  scope, gate-flag scope) with exact
  error strings. Ok results must equal
  the full `ParsedArgs`. Result: clean —
  all 4000 cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-653 precedent). Suites: 682
  default / 718 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 654 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/655 projects.
- Shell capture gains a differential
  fuzz net (test-only, no production
  change): bounded-capture accounting
  and merged stdout/stderr/exit assembly
  were spot-checked but exact
  omitted-byte counts at the 32KiB
  boundary, excerpt subtraction, and
  assembly over generated stream shapes
  were not. Generated python3 emitters
  produce exact byte streams;
  expectations are computed from the
  stream bytes directly. Size sweep (0
  to 150000 bytes incl. exact 32768
  boundary) asserts verbatim assembly at
  or under the cap and head 16KiB plus
  exact omitted count plus tail 16KiB
  above it; buried decisive-line cases
  assert the excerpt segment is present
  and the omitted count subtracts
  exactly its bytes; six
  stdout/stderr/exit combinations assert
  exact merged assembly; invalid UTF-8
  streams assert lossy inline decode
  when small and exact omitted
  accounting when oversized; signal
  death asserts None code with the
  killed footer; disabled-shell and
  empty-command refusals re-pinned. One
  generator bug found and fixed during
  development (print glued the decisive
  line onto the filler run, denying it
  a token boundary and the strong tier
  — a test-emitter fix, not a production
  change). Result: clean — all generated
  cases agreed. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-654 precedent). Suites: 683
  default / 719 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 655 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/656 projects.
- Seeded-history pairing gains a
  differential fuzz net (test-only, no
  production change): `seed_history`
  pairing was hand-tested for a few
  shapes but never cross-checked over
  generated role sequences. Over 800
  generated transcripts (random role
  sequences including mixed-case and
  whitespace-padded roles and ignored
  roles, empty and oversized contents,
  plus structured alternating transcripts
  to exercise retention), `seed_history`
  is compared against a reference model
  of the documented semantics: same-role
  accumulation with newline joins and
  the 4000-char join compaction, pair
  flush on the next user turn after a
  reply, 2000-char per-turn pair
  compaction, last-6 retention, and exact
  orphan/unanswered disclosure counters
  including the trailing-user-count
  quirk. History contents, return value,
  seeded counters and from-disk flag all
  asserted. One generation correction
  during development (purely random role
  sequences never reached six pairs; a
  quarter of generations biased to
  alternating transcripts). Result:
  clean — all 800 transcripts agreed.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-655 precedent). Suites: 684
  default / 720 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 656 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/657 projects.
- Provider usage extraction gains a
  differential fuzz net (test-only, no
  production change; http-gated like the
  parser): the cycle-650 semantic net
  asserted only finite nonnegative cost,
  never exact token fields. Over 2000
  generated usage objects (each key
  present/absent and encoded as int,
  zero, float integral and fractional,
  negative, huge, numeric and garbage
  strings, bools, nulls, arrays, objects;
  nested detail objects sometimes
  non-objects), `parse_chat_response`
  token fields are cross-checked against
  a reference model of the documented
  chains: prompt_tokens over
  input_tokens over prompt_eval_count,
  completion over output over eval_count,
  the six-key cached chain and three-key
  reasoning chain over nested details,
  first decodable value wins (including
  zero), numeric strings and integral
  floats decode while fractional,
  negative and overflow values fall
  through, and cost reads only the cost
  key with finite-nonnegative-or-zero
  semantics (cost_usd key ignored).
  Result: clean — all 2000 cases agreed
  on all five fields. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-656 precedent). Suites: 684
  default (unchanged, parser http-gated)
  / 721 http green; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 657 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/658 projects.
- Theme module gains a differential
  fuzz net (test-only, no production
  change): hex parsing, ANSI wrapping,
  color gating and palette/splash were
  hand-spot-checked only. Over 3000
  generated hex strings (valid
  mixed-case encodings, wrong lengths,
  non-hex chars, multibyte boundary
  characters) `hex_to_rgb` is
  cross-checked against a reference
  nibble decoder and `fg` output asserted
  byte-exact for valid and invalid inputs
  over varied texts; 500 random byte
  triples round-trip in both cases; the
  color_enabled matrix is asserted over
  all 40 combinations of NO_COLOR shapes,
  TERM shapes (including uppercase DUMB
  which does not disable) and tty state;
  palette asserted 16 unique roles with
  every value valid lowercase hex and
  every brand constant mirrored by role;
  splash asserted to reconstruct every
  art line verbatim after stripping ANSI
  escapes. One compile fix during
  development (multibyte char moved out
  of a byte-string pool into a char
  push). Result: clean — all generated
  cases agreed. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-657 precedent). Suites: 685
  default / 722 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 658 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/659 projects.
- Bounded-line excerpt helpers gain a
  differential fuzz net (test-only, no
  production change):
  `bounded_line_content`,
  `bounded_line_around` and
  `bounded_line_around_ci` share a
  500-char window with elision markers,
  but hand coverage missed boundary
  positions and width-changing
  characters in the case-insensitive
  byte-to-char remapping. Over 2500
  generated contents (prefix lengths
  straddling the 150-char lead-in and
  500-char cap, unicode fillers
  including astral chars and sharp s,
  needles in exact/case-variant/absent/
  empty forms) all three helpers are
  cross-checked against a reference
  window model: identity at or under 500
  chars, exact head-or-match-anchored
  window with 150-char lead-in clamped
  to the last full window, leading
  ellipsis only past the head, and exact
  (+N chars) elision accounting. The
  case-insensitive reference remaps
  through an independently built per-char
  byte-start table, exercising dotted
  capital I and Kelvin-sign width
  changes. Result: clean — all 7500
  helper calls agreed. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-658 precedent). Suites: 686
  default / 723 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 659 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/660 projects.
- Occurrence mapping gains a
  differential fuzz net and a production
  panic fix: over 2500 generated contents
  (width-changing chars including dotted
  capital I, Kelvin sign, sharp-s
  variants, astral chars; needles exact/
  case-variant/empty/absent) across all
  case-insensitive x word mode
  combinations, `match_occurrences`
  (original-case substrings and char
  starts) and `word_match_char_pos` are
  cross-checked against a reference
  restatement of the per-char
  lowercase-width mapping. The net
  immediately found a real latent panic:
  `word_match_char_pos` with an empty
  needle advanced one char per rejected
  empty match and sliced past end of
  string (start byte index 24 out of
  bounds for length 23). Production grep
  refuses empty needles upstream so no
  live path reached it, but the helper
  now returns None for empty needles
  instead of panicking. After the fix
  all generated cases agreed (reference
  updated to the guarded semantics).
  Result: clean. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-659 precedent). Suites: 687
  default / 724 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 660 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): fix and net land
  on suite evidence; dogfood must be
  re-run once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/661 projects.
- Slash dispatch gains a differential
  fuzz net (test-only, no production
  change): `suggest_command` (edit
  distance at most 2 over the 12-command
  table, tokens over 32 bytes never
  suggest, first minimal in table order
  wins), `strip_yes_token` (exact
  trailing --yes word only), and REPL
  classification were hand-spot-checked.
  Over 1500 generated tokens (command
  words mutated by delete/insert/
  substitute, optional trailing words)
  `suggest_command` is cross-checked
  against an independent Levenshtein DP
  reference; over 1500 generated strings
  `strip_yes_token` is cross-checked
  against the documented trailing-token
  rule; and 21 scripted mock-provider
  REPL sessions pin branch
  classification: case-insensitive
  dispatch, arguments-to-no-arg-commands
  refusal naming the command, counted
  /undo validation (invalid counts
  refused by name, valid counts with
  empty journal, extra words after a
  valid count ignored), typo suggestions
  vs plain unknown, usage/theme/tools/
  doctor/clear/traces markers, prompt
  passthrough, and /quit plus /q
  terminating before later lines run. Two
  compile fixes during development
  (byte-string indexing, index
  parentheses warning). Result: clean —
  all generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-660 precedent). Suites: 688
  default / 725 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 661 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/662 projects.
- Display helpers gain a differential
  fuzz net (test-only, no production
  change): `clip_display_line`,
  `bounded_display_lines`,
  `strip_terminal_controls` and
  `redact_url_credentials` were
  hand-spot-checked only. Over 2000
  generated strings (C0 and C1 controls,
  ESC, unicode, newlines/tabs) the
  strip/clip/bounded helpers are
  cross-checked against reference
  restatements including max-clamp-to-3
  line bounding and exact elision
  markers; structured line counts 0..40
  across bounds 0..10 pin head/tail
  splits; over 1500 generated URLs
  (scheme/userinfo/host/query/filler
  shapes, sensitive and benign keys,
  fragments, empty pairs)
  `redact_url_credentials` is
  cross-checked against a reference
  model and asserted never to leak
  password or sensitive values under a
  scheme. One invariant scoping during
  development (userinfo redaction
  applies only under a scheme separator,
  matching the documented behavior).
  Result: clean — all generated cases
  agreed. Kept as regression protection
  (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-661 precedent). Suites: 689
  default / 726 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 662 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/663 projects.
- Doctor display lines gain a
  differential fuzz net (test-only, no
  production change):
  `provider_display_for`,
  `model_display_for`,
  `endpoint_display_for`,
  `workspace_display_for`,
  `doctor_key_line` and the composed
  `model_line` were hand-spot-checked
  only. Over generated name/endpoint/
  model shapes (blank, whitespace, case
  variants, overlong, control-bearing,
  credentialed, every scheme variant)
  each helper is cross-checked against
  reference restatements (blank marks,
  120-char clipping after control
  stripping, credential redaction
  composition, unused/plaintext marks,
  unknown-provider suffix on the
  normalized name), and `model_line` is
  asserted byte-exact over provider x
  effective x endpoint x model x
  reasoning-dropped combinations (2000+
  combos). `doctor_key_line` asserted
  over its full boolean matrix;
  `workspace_display_for` over generated
  fs shapes (directory, file, missing,
  ESC-bearing name, overlong missing
  path). Result: clean — all generated
  cases agreed. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-662 precedent). Suites: 690
  default / 727 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 663 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/664 projects.
- Doctor file-notes gain a differential
  fuzz net (test-only, no production
  change): `config_file_note` (absent vs
  not-a-regular-file vs unreadable vs
  truncated-at-256KiB vs invalid-UTF-8
  classification) and `notes_suffix_for`
  (absent/not-regular/nothing-loaded/
  loaded composition) were
  hand-spot-checked. Generated
  filesystem shapes cross-checked
  against reference restatements:
  absent, directory, FIFO, symlinks
  (valid and dangling), empty/valid/
  binary/invalid-UTF-8 files, exact
  256KiB boundary (valid), one byte over
  (truncated, taking precedence over
  invalid UTF-8 beyond the cap),
  permissions-000 unreadable, and 11
  NOTES.md workspace shapes (absent,
  directory, empty, whitespace-only,
  plain, binary, checklist with/without
  items, lossy UTF-8, oversized with
  buried unchecked item, symlinked
  notes) with expected suffixes composed
  from `load_notes` as oracle for the
  loaded branch. One unused-mut warning
  fixed in the new test. Result: clean —
  all generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-663 precedent). Suites: 691
  default / 728 http green after one
  transient embedded-billing
  provider-test failure on the first
  full http run (targeted rerun and full
  rerun green, disclosed here; same
  transient seen at cycles 618/635);
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 664 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/665 projects.
- Lessons excerpt chain gains a
  differential fuzz net (test-only, no
  production change): `dedup_lesson_lines`
  (keep-last per lesson key, collapse
  count markers, byte-identical
  passthrough when nothing collapsed) and
  `lessons_excerpt_from_trimmed`
  (single-BOM strip, empty-to-None, exact
  6000-char head2000/tail4000 middle
  elision) were hand-spot-checked. Over
  1500 generated texts (duplicate lesson
  lines with varying bracket numbers,
  near-miss lesson shapes including
  non-digit/empty/indented/no-space
  brackets, BOM variants, filler crossing
  the excerpt cap) both functions are
  cross-checked against reference
  restatements, with boundary sizes
  0/1/5999/6000/6001/7000 pinned and a
  `truncate()` marker sweep. One coverage
  correction during development (filler
  sized up so middle-elision cases
  actually occur). Result: clean — all
  generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-664 precedent). Suites: 692
  default / 729 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 665 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/666 projects.
- TUI frame/status rendering gains a
  differential fuzz net (test-only, no
  production change): `fit()` width
  accounting (wide and combining chars,
  control dropping, suffix popping to
  fund the quantified (+N) elision
  marker, degenerate widths), `frame()`
  assembly (20..1000 width clamp, 24-line
  body bound with quantified middle
  elision, empty-body line), `char_width`
  range table, and
  `status_bar_with_usage` marks were
  hand-spot-checked. Over 2500 generated
  strings/widths `fit()` is byte-exact
  vs a reference model; over 800
  generated frames exact assembly plus
  the invariant that every line display
  width equals the clamped width and no
  control chars leak; status bar asserted
  over provider/model/usage/dropped
  combinations including NaN cost
  formatting. One compile fix during
  development (temporary lifetime in
  test data). Result: clean — all
  generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-665 precedent). Suites: 693
  default / 730 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 666 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/667 projects.
- Send-side argument sanitize gains a
  differential fuzz net (test-only, no
  production change):
  `sanitize_tool_arguments` guards every
  resend of tool-call arguments and was
  hand-spot-checked. Over 2000 generated
  strings (constructed valid objects,
  mutated objects, deep nesting around
  the serde recursion cap, fragment
  soup, whitespace padding) it is
  cross-checked against the documented
  rule in both feature modes
  (brace-delimited trim under default
  features; additionally a real JSON
  object under http) plus the invariant
  that output is either the empty-object
  replacement or the trimmed input
  unchanged, and parses as a JSON object
  under http. One generator bug found
  and fixed during development
  (byte-index mutation panic on
  multibyte text; switched to char-index
  mutation). Result: clean — all 2000
  cases agreed in both feature sets. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-666 precedent). Suites: 694
  default / 731 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 667 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/668 projects.
- Retry policy gains a differential
  fuzz net (test-only, no production
  change): `retry_delay_ms`
  (per-request budget, deterministic-
  client fail-fast, 402 credit handling,
  429 Retry-After with 30s cap and
  exponential fallback, transient
  backoff) and `parse_retry_after`
  (delay-seconds integer and
  fractional-ceil forms, three RFC 9110
  HTTP-date shapes, saturating past
  dates) were spot-checked and
  panic-fuzzed only. `retry_delay_ms` is
  asserted over the full status x
  attempt x Retry-After grid against a
  reference table; `parse_retry_after`
  over simple forms plus 1500 generated
  valid dates in all three shapes at
  multiple now values with the epoch
  computed by an independent
  leap-year-loop algorithm (not
  days_from_civil), mutated dates, and
  pinned invalid calendar dates (Feb
  29/30, Apr 31, day 0, hour 24, minute
  60, second 61 refusal with leap-second
  60 accepted). One index-paren warning
  fixed in the new test. Result: clean —
  all generated cases agreed in both
  feature sets. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-667 precedent). Suites: 695
  default / 732 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 668 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/669 projects.
- Lessons-path trust resolution gains a
  differential fuzz net (test-only, no
  production change):
  `resolve_lessons_path` (trusted
  absolute-as-is or workspace-joined
  untrimmed vs untrusted
  workspace-jail-only) and
  `lessons_unloaded_state` classification
  were hand-spot-checked. Over generated
  path strings (absolute inside/outside,
  dotdot escapes including net-inside
  a/../b, blank/whitespace, spaced names,
  symlink-to-outside inside the jail,
  dangling link) against a generated
  tree, resolution is cross-checked
  against an independent jail model
  (absolute or any ParentDir refuses;
  longest existing ancestor must
  canonicalize inside the canonical
  workspace) in both trust modes, and
  unloaded-state classification including
  dangling-symlink-counts-as-present
  semantics. Result: clean — all
  generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-668 precedent). Suites: 696
  default / 733 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 669 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/670 projects.
- Decisive-marker ranking gains a
  differential fuzz net (test-only, no
  production change):
  `decisive_marker_tier` and
  `decisive_marker_pos` (strong tokens
  with boundary plus s/ed/ing endings,
  panic/assert substrings, weak
  todo/fixme/unresolved tokens) drive
  compaction excerpting and verify
  outcome selection and were
  hand-spot-checked. Over 4000 generated
  lines (marker fragments in strong/
  weak/near-miss forms joined by varied
  separators including unicode) tier and
  position are cross-checked against a
  char-level reference scanner
  independent of the byte-slicing
  implementation, with
  `decisive_contains_token` parity and
  per-tier coverage asserted;
  `normalize_cache_path` ./-stripping
  pinned on generated prefixes. Result:
  clean — all generated cases agreed.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-669 precedent). Suites: 697
  default / 734 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 670 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/671 projects.
- Provider sendable predicates gain a
  differential fuzz net (test-only, no
  production change): `api_key_sendable`/
  `model_sendable` (trimmed non-empty, no
  interior whitespace/control) and
  `endpoint_sendable` (scheme, host with
  userinfo and IPv6 handling, numeric
  in-range port, no whitespace/control)
  gate http_chat pre-send and doctor
  claims identically and were
  hand-spot-checked. Over 2500 generated
  strings (whitespace/control/unicode
  shapes including NBSP and zero-width
  space) the token predicates are
  cross-checked against reference
  restatements; over structured endpoint
  combinations (schemes x authorities
  including bracketed IPv6, userinfo-only,
  port-only, boundary ports
  0/00080/65535/65536, bad ports x tails x
  padding) plus random soup endpoints,
  `endpoint_sendable` is cross-checked
  against a reference model including the
  leading-zero port normalization quirk.
  Result: clean — all generated cases
  agreed in both feature sets. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-670 precedent). Suites: 698
  default / 735 http green after one
  transient billing-429 provider-test
  failure on the first full http run
  (targeted rerun and full rerun green,
  disclosed here); release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 671 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/672 projects.
- Provider routing predicates gain a
  differential fuzz net (test-only, no
  production change):
  `openrouter_session_id` (sticky session
  pinned only when the authority host is
  exactly openrouter.ai; userinfo tricks
  and lookalikes never match) and
  `reasoning_effort_for` (max exactly for
  muse-ember models) were
  hand-spot-checked. Over generated
  endpoints (schemes x authorities
  including userinfo, ports, bracketed
  IPv6, lookalike hosts x tails) the host
  gate is cross-checked against an
  independent authority parser and the
  session id asserted process-stable and
  correctly shaped across matching calls;
  over 1500 generated model strings plus
  pinned forms, effort selection is
  cross-checked against the
  case-insensitive substring rule. One
  type fix and one coverage bias during
  development (fragment pool biased so
  max-effort cases actually occur).
  Result: clean — all generated cases
  agreed in both feature sets. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-671 precedent). Suites: 699
  default / 736 http green after one
  transient billing-429 provider-test
  failure superseded by targeted and full
  reruns (disclosed here); release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 672 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/673 projects.
- Argument-keys extraction gains an
  exactness differential net (test-only,
  no production change): the cycle-604
  net proved `argument_keys` never
  panics and is exact on generated valid
  docs, but mutated documents were never
  compared key-for-key. Over 2500
  generated JSON-ish documents
  (constructed objects, char-level
  mutations including quotes/braces/
  backslashes, duplicate keys, nested
  values, escaped keys) `argument_keys`
  is cross-checked against a char-level
  reference scanner sharing only the
  string decoder; `unknown_argument`
  first-unknown selection asserted over
  the same docs; `invalid_u64_arg`/
  `invalid_i64_arg` presence and
  strict-boundary semantics asserted on
  constructed single-key docs including
  overflow and i64::MIN magnitude. Two
  reference corrections during
  development (strict token-boundary and
  i64 magnitude rules) and one paren
  warning fixed. Result: clean — all
  generated cases agreed in both feature
  sets. Kept as regression protection
  (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-672 precedent). Suites: 700
  default / 737 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 673 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/674 projects.
- Argument extraction gains an
  exactness differential net (test-only,
  no production change): `value_start`
  (depth-aware top-level key scan with
  raw key comparison so escaped keys
  never match) drives
  `arg_string`/`arg_u64`/`arg_i64`/
  `bool_token` and was only
  spot-checked plus panic-fuzzed via
  `argument_keys`. Over 2500 generated
  documents (nested same-name keys,
  key-like strings in values, duplicates,
  escaped keys, whitespace variants,
  char mutations) all four extractors
  are cross-checked against a char-level
  reference scanner sharing only the
  string decoder, including strict
  token-boundary rules (floats/exponents/
  trailing garbage refuse), i64 magnitude
  edges (MIN via magnitude MAX+1),
  quoted-boolean acceptance, and
  `invalid_bool_arg` presence semantics
  with exact error strings. One
  index-paren warning fixed in the new
  test. Result: clean — all generated
  cases agreed in both feature sets. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-673 precedent). Suites: 701
  default / 738 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 674 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/675 projects.
- JSON string decoder gains a
  differential fuzz net (test-only, no
  production change): `parse_json_string`
  (escapes, unicode escapes with
  surrogate pairing via probe, lenient
  unknown escapes, replacement char for
  unpaired surrogates, None when
  unterminated) underpins every
  `arg_string` lookup and was only
  spot-checked. Over 2500 generated
  literals (valid/invalid escapes, lone
  and paired surrogates, truncated
  unicode escapes, unterminated strings,
  trailing junk) it is cross-checked
  against an independent char-index
  decoder restating the documented
  rules, plus pinned edges (astral
  pairing, lone high surrogate to
  replacement char). Result: clean — all
  generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-674 precedent). Suites: 702
  default / 739 http green after one
  transient billing-429 provider-test
  failure on the first full http run
  (targeted rerun and full rerun green,
  disclosed here); release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 675 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key. (First record
  attempt was rejected by the recorder
  for a literal backslash-u sequence in
  the JSON text and rephrased; no record
  was appended by the failed attempt.)
  Scorecard: 591/676 projects.
- Direct-grammar helpers gain a
  differential fuzz net (test-only, no
  production change): `parse_edit`
  (split on first colon-space then
  arrow, path/repl trimmed, find
  verbatim), `extract_after_ci` (per-char
  lowercase offset map), `looks_like_path`
  and `sentence_article` gate the direct
  one-shot grammar and were
  spot-checked. Over 1500 generated
  rests (structured and fragment soup)
  `parse_edit` is cross-checked against
  a reference restatement; over 2000
  generated haystacks (width-changing
  chars including dotted I, Kelvin sign,
  sigma variants) `extract_after_ci` is
  cross-checked against a char-vector
  reference scanner; over 2000 generated
  tokens `looks_like_path` and
  `sentence_article` are cross-checked
  against reference restatements, plus
  pinned `looks_like_command`
  listed/unlisted/slash forms. Two
  generation fixes during development
  (structured rests biased so parse hits
  occur; needle-longer-than-haystack
  guard in the reference scanner
  itself). Result: clean — all generated
  cases agreed. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-675 precedent). Suites: 703
  default / 740 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 676 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/677 projects.
- Octal mode parsing gains a
  differential fuzz net (test-only, no
  production change): `parse_octal_mode`
  (exactly 3-4 bytes, octal digits only)
  and `entry_mode` (own-metadata
  permission bits masked 0o7777, zero
  when unstatable) were hand-spot-checked.
  Over 3000 generated strings (valid-length
  octal bias plus digit/letter/space/
  multibyte shapes) `parse_octal_mode` is
  cross-checked against an independent
  base-8 accumulator; `entry_mode` is
  cross-checked over generated fs shapes
  (regular files at modes including
  setuid/setgid/sticky/full, setgid
  directory, symlink own-mode, missing
  path). One coverage bias during
  development (half the generations drawn
  from octal digits at valid lengths so
  valid cases actually occur). Result:
  clean — all generated cases agreed.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-676 precedent). Suites: 704
  default / 741 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 677 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/678 projects.
- Read-file probe gains a differential
  fuzz net (test-only, no production
  change): `read_file_probe` (jail
  resolve, exists check, regular-file
  gate on symlink_metadata so symlinks/
  FIFOs/dirs refuse, cap+1 bounded read
  truncated to prefix bytes, binary NUL
  refusal on kept bytes, lossy UTF-8)
  was hand-tested for a few shapes. Over
  300 generated files (sizes straddling
  caps 0/1/16/100/8192, NUL positions
  around the 8KiB binary window,
  invalid UTF-8, multibyte chars split
  at truncation boundaries, random bytes
  with/without NUL scrubbing) exact
  (text, shown, truncated) tuples and
  error classifications are cross-checked
  against a reference model; structural
  shapes (directory, missing, jail
  escape, inside symlink, outside
  symlink, dangling symlink, FIFO)
  pinned. Result: clean — all generated
  cases agreed. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-677 precedent). Suites: 705
  default / 742 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 678 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/679 projects.
- stat_file gains a differential fuzz
  net (test-only, no production change):
  kind/size/lines derivation (binary iff
  NUL in first 8192 bytes, line count =
  newlines plus unterminated tail),
  identity fields from own metadata, and
  the exact format_stat layout were
  spot-checked. Over 120 generated files
  (contents around the binary window
  including NUL at 8191/8192/8193,
  random bytes, unicode) every StatInfo
  field is cross-checked against
  metadata read independently in the
  test (atime accepts before/after
  values for relatime refresh),
  format_stat asserted byte-exact
  against the documented layout, plus
  structural shapes (directory, file/dir
  symlinks, dangling symlink, FIFO as
  other, hardlink nlink, missing
  NotFound, jail escape refusal). One
  compile fix and one unused-assignment
  warning fix during development.
  Result: clean — all generated cases
  agreed. Kept as regression protection
  (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-678 precedent). Suites: 706
  default / 743 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 679 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/680 projects.
- Atomic write gains a differential
  fuzz net (test-only, no production
  change) plus a cycle-679 test-flake
  fix: `write_atomic` (followed-metadata
  readonly refusal, mode preservation on
  rename, create-only hard-link race
  guard, temp cleanup on every path) and
  `create_exclusive_temp` (8-attempt
  collision sweep) were covered only
  through `write_file` shapes. Over 80
  generated cases (absent/nested parents,
  mode-preserved rewrites, readonly
  refusals, directory targets, dangling
  and file symlinks with
  replacement-vs-target-intact semantics,
  binary/empty/large contents,
  create-only variants) outcomes, final
  bytes/modes and zero temp litter are
  asserted; exclusive-temp collision
  exhaustion pinned. Also fixed the
  cycle-679 stat test atime capture
  (metadata now captured before
  `stat_file` reads the file; relatime
  refresh across a second boundary under
  parallel load had flaked once in the
  full default suite, targeted 10/10
  passes after). Result: clean — all
  generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-679 precedent). Suites: 707
  default / 744 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 680 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/681 projects.
- Checklist counters gain a differential
  fuzz net (test-only, no production
  change): `unchecked_checklist_items`
  and `first_unchecked_checklist_item`
  (trim_start then exact unchecked-box
  prefix, first item text trimmed) feed
  load_notes counts and the doctor
  next-item line shared with the finish
  gate. Over 2500 generated texts
  (indentation including tabs and NBSP,
  near-miss checkbox shapes, empty/glued
  items, unicode) both helpers are
  cross-checked against char-level
  reference scanners. Entry-time
  MetadataExt passthrough helpers were
  inspected and deliberately not netted
  (tautological restatement). Result:
  clean — all generated cases agreed.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-680 precedent). Suites: 708
  default / 745 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 681 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/682 projects.
- Lessons loader gains a differential
  fuzz net (test-only, no production
  change): `load_lessons_excerpt` has a
  fast path (at most 64KiB: trim then
  excerpt) and a slow windowed path
  (2000-char head streamed in 8192-byte
  lossy chunks, tail via doubling
  backward windows to at least 4000
  trimmed chars, per-window dedup,
  byte-size marker) and was spot-checked
  on small shapes. Generated files
  (empty/whitespace/boundary 64KiB exact
  and +1, slow-path filler with head/tail
  markers, whitespace-heavy early-EOF
  head, multibyte split at the 8192 chunk
  boundary, duplicate lessons throughout,
  mid-size excerpt elision) are
  cross-checked exactly against a
  reference restatement of both paths.
  Result: clean — all generated cases
  agreed. Kept as regression protection
  (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-681 precedent). Suites: 709
  default / 746 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 682 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/683 projects.
- Lessons loader gains a differential
  fuzz net (test-only, no production
  change): `load_lessons_excerpt` fast
  path (at most 64KiB: trim then excerpt)
  and slow windowed path (2000-char head
  streamed in 8192-byte lossy chunks,
  tail via doubling backward windows to
  at least 4000 trimmed chars, per-window
  dedup, byte-size marker) were
  spot-checked on small shapes.
  Generated files (empty/whitespace/
  boundary 64KiB exact and +1, slow-path
  filler with head/tail markers,
  whitespace-heavy early-EOF head,
  multibyte split at the 8192 chunk
  boundary, duplicate lessons throughout,
  mid-size excerpt elision) are
  cross-checked exactly against a
  reference restatement of both paths.
  Result: clean — all generated cases
  agreed. Kept as regression protection
  (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-682 precedent). Suites: 710
  default / 747 http green after two
  transient billing-test failures on
  first full http runs (targeted reruns
  passed and a later full rerun passed,
  disclosed here); release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 683 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/684 projects.
- Marker helpers gain a differential
  fuzz net (test-only, no production
  change): `cap_marker` and the
  read-disclosure markers (page EOF, line
  EOF, line page, empty file) are
  exact-format strings, and
  `real_hit_count` must exclude only
  skipped/hint accounting lines
  (case-sensitive, trailing space
  required). Over 1500 generated
  count/cap/what combinations formats
  are asserted byte-exact including zero
  and usize::MAX edges; over 2000
  generated line sets `real_hit_count`
  is cross-checked against the
  documented prefix filter including
  near-miss prefixes (glued, uppercase,
  leading-space). Erratum: cycle 683
  commit landed the append-lesson net
  under a lessons-loader title/record
  mismatch (verified against HEAD tree;
  both nets exist in tree, titles
  corrected here). Result: clean — all
  generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-683 precedent). Suites: 711
  default / 748 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 684 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/685 projects.
- Session-store string extraction gains
  an exactness differential net
  (test-only, no production change):
  `extract_string` (depth-aware top-level
  scan with raw key comparison, session
  decoder with lenient unknown escapes,
  bad or short unicode hex becoming
  replacement char while decoding
  continues, surrogate pairing) was
  panic-fuzzed at cycle 603 but never
  compared key-for-key on mutated
  documents. Over 1800 generated valid
  documents (hand-escaped contents
  including controls and astral chars,
  nested decoy keys, duplicates,
  whitespace variants including NBSP)
  extraction round-trips exactly for
  content and role; over mutated
  variants both extractors are
  cross-checked against a char-level
  reference scanner sharing only the
  value-start semantics, with
  session-decoder specifics pinned
  (backslash-b/f decode as literal b/f,
  short unicode escape yields None via
  consumed closing quote, non-string
  values refuse). One index-paren
  warning fixed in the new test. Result:
  clean — all generated cases agreed.
  Kept as regression protection (cycles
  600/603/604/605/610/611/623/626/627/633/
  634/636/638-684 precedent). Suites: 712
  default / 749 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 685 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/686 projects.
- Turn rendering gains a differential
  fuzz net (test-only, no production
  change): `render_turn_to` composes
  prompt echo (control-stripped, clipped
  at 200), plan steps, bounded diff
  preview (40 lines), bounded tool
  output, summary, and the perf line
  (optional reasoning count, optional
  dropped mark) whose shape benchmark
  parsers ground on; hand tests pin only
  fragments. Over 1200 generated
  TurnResults (controls/unicode/overlong
  lines, previews and outputs crossing
  the 40-line bound, cost values
  including NaN/inf formatting,
  reasoning/dropped combinations)
  rendered output is cross-checked
  byte-exact (after ANSI paint stripping,
  environment-independent) against a
  reference composition, with a
  no-escape-leak assertion whenever the
  provider name itself is clean. One
  temporary-lifetime compile fix in test
  data during development. Result: clean
  — all generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-685 precedent). Suites: 713
  default / 750 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 686 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/687 projects.
- Generated syntax/splash parity gains
  a pinning net (test-only, no production
  change): `tools_syntax_line` and
  `splash_tools_line` are generated from
  the canonical tool definitions so help
  cannot drift from the real toolset. The
  fragment tables (8 tools in definition
  order with exact syntax fragments, 6
  splash short names with fallback to the
  definition name) are pinned byte-exact
  in the test and both lines recomputed
  from `tool_definitions()`; any
  definition add/remove/reorder or
  fragment edit must update the tables
  deliberately. Definition count and name
  uniqueness asserted. Result: clean —
  generated lines match the pinned
  tables. Kept as regression protection
  (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-686 precedent). Suites: 714
  default / 751 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 687 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/688 projects.
- Temp-guard and key-cleaning gain a
  differential net (test-only, no
  production change): `TempFiles` drop
  removes exactly its listed paths
  (missing, directory and duplicate
  entries tolerated silently; early
  return still cleans up) and
  `clean_api_key` maps whitespace-only
  values to None and trims incidental
  whitespace (including NBSP/em-space)
  from real keys, interior preserved.
  Generated path lists (0-4 files plus
  missing/dir/duplicate entries) assert
  zero temp litter and directory survival
  after each guard drop; 2000 generated
  key strings cross-checked against the
  trim reference. Result: clean — all
  generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-687 precedent). Suites: 715
  default / 752 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 688 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/689 projects.
- Doctor composition gains a
  differential fuzz net (test-only, no
  production change): `doctor_with_usage`
  glues independently netted segments
  (key line, effort-sent predicate chain,
  verify consent marks, lessons state,
  config-file notes, notes/sessions/undo
  suffixes, usage segment) into one line
  and was spot-checked per segment. Over
  generated configs/workspaces (provider/
  model/endpoint shapes, verify and
  lessons variants including jailed-out
  untrusted paths, session store shapes,
  notes present/absent, invalid workspace
  config bytes) the full line is
  cross-checked byte-exact against a
  reference composition calling the same
  segment oracles (ambient env key read
  identically on both sides). Result:
  clean — all generated cases agreed in
  both feature sets. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-688 precedent). Suites: 716
  default / 753 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 689 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/690 projects.
- MCP line handling gains an exactness
  differential net (test-only, no
  production change): the cycle-611
  mutation net proved envelope
  invariants, never exact
  classification/response bytes. Over
  2000 generated request lines
  (empty/batch/garbage/methodless
  shapes, notifications without id,
  initialize version variants, ping,
  tools/list cursor variants including
  nested decoys, unknown methods
  including escaped spellings,
  unknown-tool calls)
  `handle_line_with_config` is
  cross-checked byte-exact against a
  reference restatement (independent
  char-level top-level scanner sharing
  only the value-end semantics), with
  known-tool execution paths excluded
  by construction. Result: clean — all
  generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-689 precedent). Suites: 717
  default / 754 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 690 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/691 projects.
- Bounded line reader gains a
  differential fuzz net (test-only, no
  production change): `read_bounded_line`
  (cap retained bytes, over-cap lines
  consumed through their newline and
  reported TooLong with resync, CRLF pop
  only on terminated lines, invalid
  UTF-8 rejected, EOF final line
  verbatim) was spot-checked at a few
  caps. Over 600 generated byte streams
  (exact-cap lines, over-cap lines,
  invalid UTF-8 in-band and over-cap,
  CRLF endings, unterminated tails,
  empty lines) drained read-by-read
  against a reference model, caps
  0/1/4/16/100, plus pinned edges (EOF
  line keeps trailing CR, CRLF pops it,
  empty line at cap 0). One
  unused-assignment warning fixed in the
  new test. Result: clean — all
  generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-690 precedent). Suites: 718
  default / 755 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 691 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/692 projects.
- MCP arguments extraction and gating
  gain a differential net (test-only, no
  production change): `extract_arguments`
  scopes to params' own arguments object
  (balanced value range, must start with
  brace else empty object) so nested or
  quoted fakes cannot hijack the call;
  `call_tool` gates write/edit/append on
  auto_approve and shell on allow_shell
  with exact denial texts, reads ungated,
  unknown keys rejected before execution.
  Over 2000 generated request lines
  (params arrangements including flat
  legacy shape, non-object params,
  duplicate arguments keys, nested
  decoys, brace-in-string values)
  extraction is cross-checked against a
  char-level reference scanner; gating
  outcomes are pinned end-to-end per tool
  and config combination including exact
  denial strings and allowed-path
  execution. One missing-import compile
  fix in the new test. Result: clean —
  all generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-691 precedent). Suites: 719
  default / 756 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 692 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/693 projects.
- load_notes composition gains a
  differential fuzz net (test-only, no
  production change): `load_notes` =
  probe (256KiB cap, binary refusal) +
  checklist counts on BOM-stripped text
  + excerpt (dedup, 6000-char elision) +
  append of the true first unchecked
  item when the excerpt elided it. Each
  ingredient is netted separately;
  generated NOTES.md shapes
  (elided-middle first unchecked items
  including a long item exercising the
  append truncate, oversized truncated
  reads, BOM, binary, lossy,
  visible-first no-append) are
  cross-checked field-by-field against
  a reference composition. Result: clean
  — all generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-692 precedent). Suites: 720
  default / 757 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 693 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/694 projects.
- Malformed-UTF8 read windows gain a
  differential net (test-only, no
  production change): the cycle-636 net
  covered valid UTF-8 only and flagged
  malformed boundaries as
  documented-approximate. The streaming
  decoder (lead-byte expected lengths,
  8192-byte chunk straddle refill,
  invalid sequence to one replacement
  char consuming 1 byte,
  incomplete-at-EOF single replacement,
  binary probe on first fill only) is
  now cross-checked against a faithful
  byte-level simulation over generated
  malformed contents (lone continuations,
  bad leads, truncated sequences at EOF,
  multibyte straddling the 8192 chunk
  edge, NUL early vs late) in both char
  and line window modes. Result: clean —
  all generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-693 precedent). Suites: 721
  default / 758 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 694 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/695 projects.
- Line-tail composition gains a
  differential fuzz net (test-only, no
  production change):
  `read_line_tail_capped` counts total
  lines streaming (newlines plus
  unterminated tail), derives start_line
  (total 0 to 1; tail 0 to total+1; else
  total-tail+1 saturating), then
  delegates to the line-window reader.
  Over 250 generated contents (line
  counts, trailing-newline variants,
  malformed and binary bytes) x tail/max
  parameters (including tail 0 and
  usize::MAX) returned total/start_line
  are cross-checked against an
  independent model with the delegate
  as text oracle; structural refusals
  (missing, directory, symlink) pinned.
  Result: clean — all generated cases
  agreed. Kept as regression protection
  (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-694 precedent). Suites: 722
  default / 759 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 695 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/696 projects.
- Session-store counting and export
  gain a differential fuzz net
  (test-only, no production change):
  `count_inner` streams split segments
  accumulating consumed=len+1 per line;
  past the cap it stops truncated
  WITHOUT counting the over-cap line
  when another segment follows, or
  counts it and returns not-truncated
  when it is the final line;
  `export_lines` refuses "blocked" on
  symlinked/non-regular paths and
  reserializes parsed entries. Over 60
  generated stores (valid/malformed
  lines, trailing-newline variants) x
  boundary caps (0, tiny, each cumulative
  consumed -1/exact/+1) outcomes are
  cross-checked against a segment-level
  simulation; export equality, round-trip
  reload, missing-store and blocked cases
  pinned. One test-oracle bug found and
  fixed in the new net (empty final line
  without trailing newline is
  byte-identical to a trailing newline;
  production split semantics were
  correct). Result: clean — all generated
  cases agreed. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-695 precedent). Suites: 723
  default / 760 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 696 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/697 projects.
- Session append torn-tail repair and
  clear gain a differential fuzz net
  (test-only, no production change):
  `append` refuses symlinked or
  non-regular session paths with exact
  messages, creates parent dirs,
  terminates a torn final line before
  writing so the new entry is not glued
  onto the fragment, serializes via
  json_escape and fsyncs; `clear`
  mirrors the symlink refusal and
  tolerates a missing file. Over 10 seed
  shapes (empty, newline-only,
  terminated, unterminated-valid,
  torn-mid-string, garbage,
  invalid-UTF8 tails) x randomized
  append sequences, file bytes and
  `load()` are cross-checked against a
  byte-level model; symlink-file,
  symlink-dir and directory-path
  refusals pinned with exact messages
  and target-intact checks. Result:
  clean — all generated cases agreed.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-696 precedent). Suites: 724
  default / 761 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 697 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/698 projects.
- Shell timeout and status composition
  gains a differential fuzz net
  (test-only, no production change):
  `shell_timeout_effective` passes the
  config default through unclamped and
  clamps requested values to 1..=600;
  `run_shell_status_in` kills the whole
  process group at the deadline (partial
  output kept, exact timeout marker, None
  code), reports exact exit-N and
  killed-by-signal trailers with the
  stderr-glue rule, and refuses
  disabled/empty commands with exact
  messages. Scripted sh commands pin
  exact composed strings for
  stdout-only, stdout+stderr+exit-3,
  trailing-newline, and self-signal
  cases; timeout 0 clamps to 1s; a
  backgrounded grandchild that would
  touch a marker at 2s proves group kill
  (marker never lands after the 1s
  timeout); cwd jail refusal pinned;
  elapsed-time bound proves prompt kill.
  Result: clean — all cases agreed. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-697 precedent). Suites: 725
  default / 762 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 698 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/699 projects.
- Bounded shell-capture composition
  gains a differential fuzz net
  (test-only, no production change):
  captures up to 32KiB pass through
  lossy-verbatim; larger ones keep a
  16KiB head plus 16KiB tail with an
  exact omitted-byte marker, plus a
  decisive-lines excerpt from a 1MiB
  window at the start of the omitted
  region whose byte length is subtracted
  from the omitted count. Generated
  captures (boundary sizes 32768/32769,
  failure lines in the omitted region vs
  tail-only vs beyond the 1MiB window,
  invalid UTF-8 straddling both seams,
  40 randomized contents with injected
  failures) are cross-checked against a
  slice-level model using the shared
  segmenter as component oracle;
  missing-file and directory paths read
  as empty. One byte-slice repeat
  compile fix in the new test. Result:
  clean — all generated cases agreed.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-698 precedent). Suites: 726
  default / 763 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 699 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/700 projects.
- load_recent adaptive-window scaling
  gains a differential fuzz net
  (test-only, no production change):
  `load_recent` starts from a 256KiB tail
  window, discards the partial first
  line, and quadruples until
  max_entries parseable entries are
  collected or the whole file is scanned.
  Generated stores (4000 small entries,
  single entries larger than the initial
  window at head/middle/tail, garbage
  interleaves forcing expansion,
  all-garbage large file, torn final
  line, invalid UTF-8 in a tail entry)
  must satisfy load_recent(k) == last-k
  suffix of full load() for k in
  0/1/2/6/100/MAX. Result: clean — all
  generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-699 precedent). Suites: 727
  default / 764 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 700 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/701 projects.
- blocked() path-component matrix gains
  a differential fuzz net (test-only, no
  production change): every session
  operation refuses when any component
  of .autobuild/sessions/session.jsonl
  is a symlink, or the session path
  exists but is non-regular
  (directory/FIFO): blocked true,
  load/load_recent empty, count
  (0,false), export Err("blocked"),
  append Err with the exact refusal and
  never opens a FIFO or follows a link,
  clear mirrors the symlink refusal.
  Planted cases: symlinked session file,
  sessions dir, .autobuild dir, dangling
  symlink, directory-as-file,
  FIFO-as-file; each checked across all
  six operations plus target-intact
  invariants; clean regular stores
  unblocked throughout. One test-setup
  bug found and fixed in the new net
  (symlink planted over an existing
  directory path). Result: clean — all
  cases agreed. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-700 precedent). Suites: 728
  default / 765 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 701 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/702 projects.
- The shared JSON string encoder gains
  a differential fuzz net plus an
  encoder/decoder round-trip net
  (test-only, no production change):
  `json_escape` (used by session
  persistence append/export and MCP
  output) escapes quote, backslash, LF,
  CR, TAB by name and every other C0
  control as lowercase 4-digit unicode
  escapes, with DEL and non-ASCII raw.
  Over 1500 generated strings (every C0
  char, boundary 0x1F/0x20/0x7F pins,
  quotes/backslashes, astral planes,
  randomized char soup) encoding is
  checked against a spec oracle;
  separately, 800 generated strings
  round-trip through the agent JSON
  decoder back to the exact original
  (the decoder is agent-private, so the
  round-trip half lives with the decoder
  net; a first placement in mcp tests
  failed to compile on visibility and
  was relocated). Result: clean — all
  generated cases agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-701 precedent). Suites: 730
  default / 767 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 702 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): nets land on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/703 projects.
- init_project differential edges gain
  a fuzz net (test-only, no production
  change): symlinked .autobuild refused
  with the exact message and zero writes
  (scaffold included); create_new
  semantics pin existing config (regular
  file, symlink-to-file, dangling
  symlink, directory) as AlreadyExists
  and never clobbered; custom config
  bytes preserved; NOTES.md scaffold
  create_new (existing notes and
  symlinked notes untouched,
  directory-as-notes tolerated);
  template lines pinned
  (model/provider/allow_shell); triple
  re-init idempotence. Basic
  created-vs-existing was already
  hand-tested; the symlink/scaffold/
  dangling edges were not. Result: clean
  — all cases agreed. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-702 precedent). Suites: 731
  default / 768 http green (bin tests
  10 to 11); release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 703
  recorded as FAIL on infrastructure
  again (expired key, 401 before any
  tool call): net lands on suite
  evidence; dogfood must be re-run once
  a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/704 projects.
- CLI IO helpers gain a differential
  fuzz net (test-only, no production
  change): `out_line`/`out_str` are the
  checked-write entry-point prints
  (false on EPIPE/write error, never
  panic); `collect_cli_args` lossily
  converts OsString args so non-UTF-8
  bytes degrade to U+FFFD instead of
  panicking like env::args iteration.
  Pinned: exact success bytes (line adds
  newline, str adds none, embedded
  newlines preserved), failing-writer
  and zero-budget partial-writer false
  paths, budget-boundary partial writes
  (payload exactly covered succeeds, one
  byte short fails, line needs
  payload+newline), empty-text out_str
  succeeding on a dead writer (write_all
  of zero bytes never calls write;
  production behavior correct, test
  expectation fixed to pin it), lossy
  arg conversion including mixed
  valid/invalid sequences and empty
  args. Result: clean — all cases
  agreed. Kept as regression protection
  (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-703 precedent). Suites: 732
  default / 769 http green (bin tests
  11 to 12); release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 704
  recorded as FAIL on infrastructure
  again (expired key, 401 before any
  tool call): net lands on suite
  evidence; dogfood must be re-run once
  a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/705 projects.
- Cache-key normalization and
  reasoning-effort selection gain a
  differential fuzz net (test-only, no
  production change):
  `normalize_cache_path` strips leading
  "./" repeatedly so "./x", "x" and
  "././x" share one read-cache key (build
  and invalidation sites compare keys
  from agent-supplied paths); interior
  "./" and leading ".." untouched;
  `reasoning_effort_for` returns "max"
  only when the lowercase model name
  contains "muse-ember", else "default".
  Over a prefix/middle/suffix grid plus
  1500 randomized token-join paths,
  normalization is checked against an
  independent strip-loop oracle; the
  key-consistency property (all spellings
  of one path normalize identically) is
  pinned directly; edges pinned (".//x"
  becomes "/x", ".hidden" and ".."
  untouched, "./" alone becomes empty);
  effort table pinned plus 800 generated
  model names against the substring
  oracle. Result: clean — all generated
  cases agreed. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-704 precedent). Suites: 733
  default / 770 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 705 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/706 projects.
- looks_binary boundary gains a
  differential fuzz net (test-only, no
  production change): the read/grep/list
  refusal gate is exactly a NUL byte
  within the first 8192 bytes; an
  off-by-one at the seam flips refusals
  for straddling files (prior coverage
  was two asserts). Lengths swept around
  the seam (0/1/8190-8194/9000/16384)
  with NUL planted at boundary offsets,
  seam positions 8190..9000 in
  10000-byte slices, and 600 randomized
  byte-soup cases (NUL-free and NUL-late
  biased) checked against the window
  oracle. One test bug found and fixed
  in the new net (planted offset equal
  to length indexed out of bounds at
  len=1; production correct). Result:
  clean — all generated cases agreed.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-705 precedent). Suites: 734
  default / 771 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 706 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/707 projects.
- seed_from_store composition gains a
  differential fuzz net (test-only, no
  production change): missing store seeds
  0 with no disclosure; otherwise
  load_recent(12) feeds seed_history, and
  only a full window (12 loaded) triggers
  the capped count plus omitted-entries
  disclosure (total minus loaded).
  Planted stores (missing, empty, 11,
  exactly 12, 30 entries, garbage
  interleaves, 24 randomized counts,
  blocked symlinked and dangling stores)
  are checked against a manual
  composition on a twin agent: identical
  return value and identical
  resume_omitted disclosure; pinned
  disclosures (11 entries: none and
  returns 5 seeded pairs; 12: zero
  omitted; 30: 18 omitted; 15 parseable
  amid garbage: 3 omitted). One lifetime
  compile fix (Agent borrows its Config;
  helpers threaded the config through)
  and one unused-mut warning fix in the
  new test. Result: clean — all cases
  agreed. Kept as regression protection
  (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-706 precedent). Suites: 735
  default / 772 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 707 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/708 projects.
- Recorder validation gains per-rule
  refusal pins (benchmarks test-only, no
  production change): the cycle-631
  mutation net asserted only that
  validated records render without
  bidi/ESC/BEL smuggling; each documented
  validate() rule is now pinned by name
  — every required key missing refused,
  unknown keys refused (tool_errors the
  one allowed optional), bool/float/
  negative refused per int key including
  tool_errors, cost NaN/inf/negative/bool
  refused and int accepted, dates exact
  zero-padded real calendar days
  (2026-1-5, 2026-02-30, 2023-02-29
  refused; 2024-02-29 accepted), result
  enum exact, empty/whitespace text
  fields refused, EVERY Unicode Cc
  character refused in each text field,
  every bidi control refused in each
  text field, tool_errors
  absent-vs-present semantics; plus
  esc() pins and wilson() cross-checked
  value-for-value against compare.py
  over a grid. Bench suites: 101 tests
  OK (was 91); mock oracles OK then 0/2.
  Dogfood cycle 708 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/709 projects.
- Bench-runner redact/strip_controls
  gain a differential fuzz net
  (benchmarks test-only, no production
  change): redact() (duplicated verbatim
  in run_bench.py and run_official.py)
  replaces every env API-key occurrence
  with *** and passes text through when
  unset/empty; strip_controls() drops
  every Cc char except newline/tab
  before checker output reaches the
  operator console (CWE-150). Pinned:
  full Cc sweep (every Unicode Cc
  codepoint in a probe string: dropped
  except LF/TAB), non-Cc passthrough
  including Cf bidi/astral/emoji
  (strip_controls is not a bidi guard —
  that refusal lives in record intake),
  randomized oracle agreement +
  idempotence over 800 strings, exact
  ESC-sequence residue ([31mred[0m),
  redact unset/empty passthrough,
  multiple/overlapping occurrences (aa
  on aaaaa gives ******a),
  regex-metachar key literalness,
  unicode key, and 500 randomized
  agreement cases between the duplicated
  copies with no key surviving. One
  syntax-typo fix in the new test loop
  line. Bench suites: 103 tests OK (was
  101); mock oracles OK then 0/2.
  Dogfood cycle 709 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/710 projects.
- Tamper-surface scanner gains an
  evasion pin net (benchmarks
  test-only, no production change): the
  separate-verifier integrity scanner
  (hook basenames
  conftest/sitecustomize/usercustomize
  plus new-symlink creation, exempting
  test-patch-touched paths) had basic
  coverage; evasion edges were unpinned.
  Now pinned: exact-case basename
  matching (Conftest.py/CONFTEST.PY/
  substring/trailing-suffix names do not
  flag), rename-into flags but
  rename-away does not (b-side governs),
  deletions and modifications of hook
  files flag (mode-agnostic header
  match), line-start anchoring
  (indented/diff-prefixed headers do not
  flag), git-quoted spaced paths do not
  flag (trailing quote breaks basename)
  while plain spaced paths do, symlink
  rule exactness (only literal
  "new file mode 120000" immediately
  after the header; trailing-space/
  1200000/index-line-before/CRLF variants
  do not flag), hook-named symlink
  deduped across both rules,
  protected-spelling exactness (./link
  is not link), cross-rule ordering by
  patch offset, plus 600 generated
  patches cross-checked against an
  independent line-parse reference.
  Pins record current semantics including
  disclosed exact-match quirks. Bench
  suites: 109 tests OK (was 103); mock
  oracles OK then 0/2. Dogfood cycle 710
  recorded as FAIL on infrastructure
  again (expired key, 401 before any
  tool call): net lands on suite
  evidence; dogfood must be re-run once
  a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/711 projects.
- bounded_patch gains a boundary pin
  net (benchmarks test-only, no
  production change): the official-record
  patch store is key-redacted then
  capped at MAX_PATCH_BYTES (256KiB)
  with the cut backed off to a UTF-8
  boundary; basics existed (small/empty/
  oversize/one straddle/redact-inside)
  but the exact-cap contract was
  unpinned. Now pinned: at-cap verbatim
  vs cap+1 truncated, multibyte chars
  ending exactly at the cap (kept) vs
  straddling at cap-1/cap-3 (dropped
  whole, stored text a clean
  char-boundary prefix), redaction-
  before-truncation interplay (shrinkage
  pulls a patch under the cap
  untruncated; a key straddling the cap
  leaves a single-asterisk residue; a key
  beyond the cap never reaches storage),
  lone-surrogate semantics (under-cap
  text stored verbatim including the
  surrogate — the errors=replace encode
  drives only length check and cut path;
  over-cap the replacement byte counts
  at the seam). One test-oracle bug
  found and fixed in the new net
  (expected ?-replacement under-cap;
  production stores verbatim —
  expectation corrected to pin actual
  semantics, disclosed). Randomized
  oracle agreement over 120
  boundary-straddling patches. Bench
  suites: 113 tests OK (was 109); mock
  oracles OK then 0/2. Dogfood cycle 711
  recorded as FAIL on infrastructure
  again (expired key, 401 before any
  tool call): net lands on suite
  evidence; dogfood must be re-run once
  a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/712 projects.
- load_instances gains a named-refusal
  pin net (benchmarks test-only, no
  production change): the official-cohort
  data loader validates operator-supplied
  instances up front (file-level:
  unreadable/invalid-UTF8/invalid-JSON/
  non-list/empty; entry shape:
  object-ness, every required key, string
  types including the string-FAIL_TO_PASS
  char-iteration trap, list-of-strings
  test ids; content: non-empty problem
  statement, non-empty FAIL_TO_PASS,
  non-blank test ids; set semantics:
  duplicate test ids within a list and
  FAIL/PASS overlap refused; instance_id
  single path component refusing traversal
  spellings; repo owner/name slug shape;
  7..64 hex base_commit) with duplicate
  instance_ids refused across entries and
  errors naming index and field. Only
  eval_timeout_sec had pins before. The
  256MiB size cap is not physically
  exercised (disclosed). Bench suites:
  121 tests OK (was 113); mock oracles OK
  then 0/2. Dogfood cycle 712 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/713 projects.
- Brand sweep gains an end-to-end
  subprocess pin net (new
  benchmarks/test_sweep.py, +10 tests;
  no production change): scripts/
  sweep.py is the fail-closed guard
  keeping upstream names out of the
  product surface, executed on import so
  only subprocess tests can pin it.
  Pinned on planted temp trees: clean/
  empty trees pass; each banned term
  fails by name case-insensitively; a term
  split by an invalid UTF-8 byte still
  hits (decode-ignore joins cod+ex);
  banned content in docs/benchmarks/
  target/node_modules/official-work/
  .git and in NOTICE/sweep.py at any
  depth never flags; a FIFO fails closed
  SWEEP INCOMPLETE exit 1 (never hangs,
  never CLEAN); dangling symlink fails
  closed; symlink-to-banned-file is
  scanned and fails; symlinked dirs are
  not descended; a sparse >32MiB file
  fails closed too-large-to-scan; a
  filename carrying ESC+newline still
  detects but its printed verdict
  contains no ESC and no forged extra
  line (CWE-150 display strip). Bench
  suites: 131 tests OK across six
  modules (was 121); mock oracles OK
  then 0/2. Dogfood cycle 713 recorded
  as FAIL on infrastructure again
  (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/714 projects.
- Recorder load() integrity gains a pin
  net (benchmarks test-only, no
  production change): every load
  re-validates the whole scorecard so
  corrupt/hand-edited files refuse by
  name instead of crashing render or
  silently duplicating cycle ids.
  Pinned on patched-path temp files:
  missing file loads empty; invalid
  UTF-8, invalid JSON (including empty
  file) refused by name; document shape
  (non-object, records missing/not-a-list)
  refused; non-object member records
  refused; member records re-validated on
  load (bad result enum, ESC-bearing
  features, missing key all refuse at
  load time); duplicate cycle ids refused
  with the id named; valid multi-record
  files load in stored order. One
  missing-import fix in the test file
  (json). Bench suites: 136 tests OK
  across six modules (was 131); mock
  oracles OK then 0/2. Dogfood cycle 714
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/715 projects.
- Recorder render() gains byte-exact
  output pins (benchmarks test-only, no
  production change): the published
  scorecard formatting was only checked
  for substring presence of the project
  name before. Now pinned: headline
  counts and percent (including
  round-half-even: 1/8 renders 12%, mean
  tools 1.25 renders 1.2), Wilson CI
  bounds in the headline (3/4 renders
  30%-95%), comma-grouped token totals
  in headline and rows, dollar
  formatting to 2dp (including float-sum
  0.1+0.2 rendering $1.80 combined and
  1234.567 rendering 1234.57),
  tool_errors absent rendering n/r vs
  present rendering the number (0
  included), pipe escaping in text
  cells, bold result cells, row order
  preservation, and the empty-history
  render (**0** with zeroed totals and
  no Wilson segment). One test-oracle
  typo found and fixed in the new net
  (wrong cell substring). Bench suites:
  140 tests OK across six modules (was
  136); mock oracles OK then 0/2.
  Dogfood cycle 715 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/716 projects.
- Recorder main() --add flow gains pin
  tests (benchmarks test-only, no
  production change): the append path
  (load, parse argv JSON, validate,
  duplicate-cycle refusal, atomic store
  write, markdown regeneration) had no
  tests — the loop depends on it every
  cycle. Pinned on path-patched temp
  stores: valid add appends and
  regenerates (store rewritten indent=2
  with trailing newline, stdout names the
  cycle, markdown contains the project
  and count); duplicate cycle refused by
  name with the store byte-identical
  afterwards; malformed JSON argument and
  missing --add argument refused by name
  with no store created;
  validate()-failing records (bad result
  enum, non-object JSON) refused with the
  store unchanged; bare run regenerates
  markdown from the existing store and
  reports the record count. Bench
  suites: 145 tests OK across six
  modules (was 140); mock oracles OK
  then 0/2. Dogfood cycle 716 recorded
  as FAIL on infrastructure again
  (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/717 projects.
- write_atomic copies gain an agreement
  and behavior pin net (benchmarks
  test-only, no production change): five
  verbatim copies (run_bench,
  run_official, compare, merge_official,
  record_dogfood) implement
  temp+fsync+rename so interrupted
  writes never truncate source-of-truth
  files, and none had tests. Pinned per
  copy: exact round-trip including
  unicode and empty text, overwrite
  replaces, no .tmp residue on success,
  temp-open failure propagates with the
  original target byte-identical,
  missing parent propagates with nothing
  created, and fsync-before-rename
  ordering with the exact (tmp, target)
  replace pair (spy-wrapped). Bench
  suites: 149 tests OK across six
  modules (was 145); mock oracles OK
  then 0/2. Dogfood cycle 717 recorded
  as FAIL on infrastructure again
  (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/718 projects.
- compare.load() shape rules gain
  by-name pins (benchmarks test-only, no
  production change): the
  published-comparison loader
  shape-checks everything main()
  dereferences with named refusals, and
  newer optional fields were pinned
  (cycles 402+ suites) plus a
  load-or-refuse mutation net (627) —
  but the base shape rules were never
  pinned by name. Now pinned: missing
  file loads as None (not a refusal);
  invalid UTF-8/JSON and non-object top
  level refused; results/records
  containers must be lists of objects;
  per-record required keys
  (task/pass/seconds, agent/instance_id)
  refused by name when missing; trap
  types refused (string pass/resolved
  truthiness, bool-as-number, NaN/inf/
  negative seconds and costs, trial
  bool/0/float/string); optional int
  fields refused on bool/float/negative;
  summary passed/total/pass_rate rules
  including range and finiteness; mean_*
  null accepted (absent history) while
  negatives refuse. Bench suites: 154
  tests OK across six modules (was 149);
  mock oracles OK then 0/2. Dogfood
  cycle 718 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/719 projects.
- compare.main() rendering gains
  byte-exact pins (benchmarks test-only,
  no production change): disclosure
  substrings existed for headline lines,
  but exact row/headline formats were
  unpinned. Now pinned: official detail
  rows (trial>1 label suffix, absent
  fields render None, token sum across
  prompt/completion/reported with
  absent-as-0), headline lines byte-exact
  (last-record-wins dedupe giving 0/1,
  Wilson strings 0%-79% for 0/1 and
  21%-100% for 1/1 and 9%-91% for 1/2,
  infra_fail suffix only for the exact
  status value — a setup_failed status
  renders no suffix, reasoning-dropped
  suffix with counts, repeat-consistency
  suffix, dedupe footnote with superseded
  count), config-table row recomputed
  from results ignoring a bogus stored
  summary, full-suite detail rows with
  absent tool fields defaulting to 0,
  empty-results-dir render (header only,
  no official/full sections), and the
  comparison.json sidecar shape
  (rows/detail). Bench suites: 159 tests
  OK across six modules (was 154); mock
  oracles OK then 0/2. Dogfood cycle 719
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/720 projects.
- merge_official main() flow gains pin
  tests (benchmarks test-only, no
  production change): candidate validation
  was pinned (cycles 402+/632 mutation
  nets) but the merge flow itself —
  append, exact-duplicate skip,
  supersede refusal/allowance, summary
  recomputation, unwritten-on-refusal —
  had no tests. Pinned on temp stores:
  valid append recomputes summary
  (trial-1 only, tokens summed with
  absent-as-0, agent_seconds 1dp and
  cost 6dp rounding) and writes indent=2
  JSON without trailing newline; exact
  duplicates skip key-order-insensitively
  with counts in stdout; superseding
  records refuse rc=1 with the
  destination byte-identical unless
  --allow-supersede, which appends with a
  stderr warning and last-wins summary;
  missing candidate files refuse by name
  unwritten; invalid candidates refuse
  unwritten through BOTH paths (dict-form
  via load_doc SystemExit invalid
  existing record, bare-list via main
  rc=1 naming the reason); bare-list
  candidates accepted; bare run
  recomputes a stale summary; corrupt
  existing destination records refuse at
  load; recompute_summary direct pins
  (None numerics count as 0, infra_fail
  counting, trial>1 exclusion, supersede
  last-wins, half-even rounding). One
  test-oracle error found and fixed in
  the new net (dict-form invalid
  candidates raise SystemExit from
  load_doc rather than returning rc=1 —
  production semantics pinned as-is,
  disclosed). Bench suites: 166 tests OK
  across six modules (was 159); mock
  oracles OK then 0/2. Dogfood cycle 720
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/721 projects.
- run_bench.main() refusals gain a pin
  net (benchmarks test-only, no
  production change): flag-combination
  and jobs/limits refusals existed, but
  the pre-run guard chain was unpinned —
  a cohort could burn agent runs on
  typo'd inputs instead of refusing by
  name. Pinned on a patched TASKS_DIR
  with planted tasks: argparse
  positive-int refusals (--timeout/
  --max-turns 0/negative/non-numeric/
  float-string exit 2, unknown flag exit
  2); unknown, traversal (.., ., a/b,
  ../x), empty and duplicate task ids
  refused by name; incomplete tasks
  (missing prompt/check) and
  effectively-empty tasks (whitespace
  prompt, docstring-only checker)
  refused by name; non-executable/
  missing/directory agent binary refused;
  unknown provider refused while
  case/whitespace-normalized names pass
  the gate; endpoint guards for http
  (empty, bad scheme, missing host, port
  >65535, non-numeric port,
  whitespace/tab anywhere refused;
  userinfo, IPv6-literal and max-port
  forms pass to the next stage); model
  guards (empty, embedded whitespace/tab
  refused); mock provider skipping
  endpoint/model guards;
  output-path-is-a-directory refusal; and
  a stub-binary smoke run pinning summary
  shape plus strict exit semantics (0
  without --strict on failure, 1 with).
  Two test-harness fixes in the new net
  (missing sys/mock imports; dead helper
  code removed). Bench suites: 173 tests
  OK across six modules (was 166); mock
  oracles OK then 0/2. Dogfood cycle 721
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/722 projects.
- run_official.main() pre-flight guards
  gain pin tests (benchmarks test-only,
  no production change): load_instances
  rules were pinned (cycle 712) and jobs
  execution was tested with stub
  instances, but the main() guard chain
  was unpinned — a cohort could burn
  setup work before refusing on typo'd
  inputs. Pinned on planted temp data:
  argparse positive-int refusals for
  --max-turns/--trial/--timeout/
  --setup-timeout/--eval-timeout
  (0/negative/non-numeric exit 2) and
  --agent choice validation; unknown
  --instances ids refused by name with
  the data count; missing API key BLOCKED
  rc=2 with nothing written; missing/
  non-executable/directory agent binary
  refused; git missing from PATH refused
  (which-spy); blank and
  whitespace/control AUTOBUILD_MODEL
  refused by name; output-is-directory,
  uncreatable output parent and
  uncreatable work root refused by name
  in production order; happy path with
  fake instances pinning summary shape,
  --instances subset filtering, and
  strict exit semantics (0 without
  --strict on unresolved, 1 with). Bench
  suites: 179 tests OK across six modules
  (was 173); mock oracles OK then 0/2.
  Dogfood cycle 722 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/723 projects.
- django_labels_all_passed gains
  verdict-parsing edge pins (benchmarks
  test-only, no production change): the
  Django-label verdict scanner (last
  verdict wins, exact ok) had basic pins
  (ok passes; skipped/FAIL/error/absent
  fail; last-wins both directions). Edge
  semantics now pinned: verdict
  case-sensitivity (OK/Ok do not pass),
  word boundaries (okay/okextra do not
  pass, trailing punctuation does, EOF
  verdict without newline passes),
  whitespace tolerance around the
  ellipsis (tabs, CRLF, newline-adjacent
  forms pass; non-contiguous dots do
  not), substring labels never match
  (test_one inside test_one_two),
  regex-metachar labels matched literally
  (dot is not a wildcard), prose mentions
  without the verdict shape never pass,
  vacuous empty label list passes,
  duplicate labels behave as one, one
  failure fails the set. One test-oracle
  error found and fixed in the new net
  (expected a prose-intervened match to
  pass; the shape requires the ellipsis
  immediately after the closing paren —
  expectation corrected to pin actual
  semantics). Bench suites: 184 tests OK
  across six modules (was 179); mock
  oracles OK then 0/2. Dogfood cycle 723
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/724 projects.
- parse_junit_statuses /
  junit_ids_all_passed gain edge pins
  (benchmarks test-only, no production
  change): the JUnit verdict parser
  (local-name matching for namespaced
  runners, last-entry-wins, per-test
  verdicts so suite exit 0 cannot resolve
  all-skipped/xfail runs) and id matcher
  (path-to-dotted normalization, bare-id
  suffix fallback) had basic pins. Edges
  now pinned: child-verdict precedence by
  document order (failure-then-skipped
  yields skipped; skipped-then-failure
  yields failed; error overrides either
  way), unknown child tags ignored
  (passed), nameless testcases skipped,
  classnameless keys are the bare name,
  duplicate testcases last-wins both
  directions, namespaced child tags
  matched by local name, malformed XML
  shapes (empty/whitespace/unclosed/
  mismatched/NUL) all parse to empty,
  normalization edges (single .py suffix
  strip, trailing :: empty rest, path
  without suffix, params preserved),
  bare-id matching requires ALL matches
  passed, dotted-suffix matching needs a
  real dot segment boundary, path ids
  never fall back to bare matching when
  the normalized key is absent, vacuous
  empty id list passes, exact-case passed
  status. Two test-oracle errors found
  and fixed in the new net (dotted-suffix
  fixture lacked the segment boundary;
  path-id case hit the normalized key
  directly instead of exercising the
  no-fallback path — expectations
  corrected to pin actual semantics).
  Bench suites: 190 tests OK across six
  modules (was 184); mock oracles OK
  then 0/2. Dogfood cycle 724 recorded
  as FAIL on infrastructure again
  (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/725 projects.
- regrade_results edge semantics gain
  pin tests (benchmarks test-only, no
  production change): pass/fail/skip
  basics and load refusals existed; edge
  semantics were unpinned. Now pinned:
  missing pass key reads was=None without
  refusal and still grades; non-bool pass
  (1/string/None) refused by name; bad
  task shapes (empty/non-string/missing,
  non-dict records) refused by name;
  document shapes (invalid UTF-8,
  invalid JSON, non-object, results
  missing/not-a-list) refused; non-string
  workspace values (int/list),
  file-valued workspace, absent workspace
  key all skip with seconds 0.0 and the
  raw field preserved; missing checker
  for the task skips with its distinct
  printed reason (no retained workspace
  vs no checker counted separately);
  checker TimeoutExpired counts as fail
  with was preserved. Bench suites: 195
  tests OK across six modules (was 190);
  mock oracles OK then 0/2. Dogfood
  cycle 725 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/726 projects.
- openrouter_session_id host-gate edges
  gain pin tests (test-only, no
  production change): the sticky-routing
  session id is sent only when the
  endpoint host is exactly the provider
  host (existing pins covered stability,
  canonical/port forms and lookalike/
  userinfo spoofs). Remaining spellings
  now pinned: uppercase scheme+host pin
  (case-insensitive compare), userinfo
  forms pin (user@, user:pass@, empty
  userinfo — host taken after the last
  @), port text ignored by the gate
  (numeric or not), no-path authority
  pins, while subdomains, trailing-dot
  hosts, whitespace in the authority,
  empty authority, scheme-relative
  spellings and multi-@ spoofs never pin;
  id shape pinned as autobuild-{pid}-hex
  and process-stable across spellings.
  Result: clean — all pins agreed. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-725 precedent). Suites: 736
  default / 773 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 726 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/727 projects.
- usage_totals saturation gains a
  differential net (test-only, no
  production change): session usage
  accumulates saturating per token field
  (no wrap, no panic) and the cost total
  guards non-finite sums to f64::MAX
  (sticky once tripped); basic two-turn
  accumulation existed. Driven
  end-to-end through sequenced mock
  replies against a saturating model:
  overflow on prompt/completion/cached/
  reasoning fields stays at u64::MAX,
  infinite and NaN costs clamp the total
  to f64::MAX and it stays clamped after
  further finite costs, MAX+MAX cost
  stays MAX, negative finite costs are
  accepted into the total as-is (pinned
  current semantics), signed-zero cost
  contributes 0, empty reply sequence
  leaves zeroes, multi-turn exact
  accumulation including cached/reasoning
  field mapping. One compile fix in the
  new test (reply builder helper was
  local to the existing usage test;
  duplicated locally). Result: clean —
  all cases agreed. Kept as regression
  protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-726 precedent). Suites: 737
  default / 774 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 727 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/728 projects.
- resolve_bare_ids/_find_bare_def/
  _test_file_candidates gain edge pins
  (benchmarks test-only, no production
  change): bare Lite test ids resolve to
  pytest node ids by scanning test files,
  with basics pinned (module/async/
  method/suffix-file resolution,
  deterministic duplicate pick). Edges
  now pinned: nested-class qualification
  (Outer::Inner::method) and dedent stack
  popping, first-def-wins across classes,
  name-boundary non-matching (bare_a
  inside bare_a2), decorated and async
  defs, candidate filtering (venv dir
  pruned, non-test filenames ignored,
  symlinked test files skipped via lstat
  non-regular check), 8MiB read cap (def
  beyond the cap falls back to the bare
  id; def inside the cap in the same
  oversize file still resolves), path/::
  ids pass through untouched, input order
  preserved, duplicate ids resolve
  independently. The 250k walk-entry cap
  is not physically exercised
  (disclosed). Bench suites: 200 tests OK
  across six modules (was 195); mock
  oracles OK then 0/2. Dogfood cycle 728
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/729 projects.
- resolve_shell_cwd gains a pin net
  (test-only, no production change): the
  shell cwd gate trims input, maps
  empty/dot spellings to the workspace,
  delegates jail checks to resolve_inside
  remapping refusals to the exact
  escapes-the-workspace denial, and
  refuses non-directories with the exact
  not-an-existing-directory denial; only
  an indirect is-err probe existed.
  Pinned: workspace spellings (empty,
  whitespace-only, dot, padded dot, ./)
  resolve inside; existing subdirs
  including trimmed and ./-prefixed forms
  resolve; missing dirs and regular-file
  cwds refuse by name; dotdot escapes
  (../, sub/../.., bare ..) refuse with
  the jail denial text; symlinked dir to
  outside is refused by the
  canonical-ancestor guard; symlinked dir
  to inside resolves. One test-harness
  fix in the new net (inserted test
  initially lost its #[test] attribute in
  the edit anchor and was discovered
  dead-code — attribute restored).
  Result: clean — all pins agreed. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-728 precedent). Suites: 738
  default / 775 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 729 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/730 projects.
- build_shell_command gains functional
  spawn pins (test-only, no production
  change): the env_remove declaration
  for the API key was pinned at
  declaration level earlier; the
  spawned-shell contract was not. Now
  pinned functionally: live env inside
  the shell contains inherited PATH and
  custom probe vars but not the API key
  var or its value (secret-strip proven
  at spawn, not just declared); cwd
  honored (marker file visible only from
  the subdir); stdin is /dev/null (cat
  sees immediate EOF with empty output);
  unix process-group leadership proven
  (getpgid == child pid, the basis of
  the timeout group-kill). Env mutation
  in-test saves and restores originals.
  Result: clean — all pins agreed. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-729 precedent). Suites: 739
  default / 776 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 730 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/731 projects.
- run_group/_readback copies gain
  agreement and behavior pins
  (benchmarks test-only, no production
  change): both runners carry verbatim
  copies (own session, SIGKILL process
  group on timeout re-raising
  TimeoutExpired with captured output,
  env scrub unless pass_key, temp-file
  capture with 4MiB head/tail readback
  truncation) and neither had direct
  tests (only mocked in the regrade
  timeout pin). Pinned per copy:
  exit-code passthrough,
  stdout-then-stderr combine order, env
  scrub by default vs pass_key
  inheritance vs explicit empty env, cwd
  honoring, timeout carrying partial
  output with the grandchild actually
  killed (marker never lands),
  _readback verbatim at exactly
  HEAD+TAIL bytes, truncated marker
  with exact skipped count one region
  over, invalid UTF-8 replaced without
  raising. Two test-harness fixes in
  the new net (missing subprocess/os
  imports). Bench suites: 205 tests OK
  across six modules (was 200); mock
  oracles OK then 0/2. Dogfood cycle 731
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/732 projects.
- _repair_imports gains pin tests
  (benchmarks test-only, no production
  change): the venv setup auto-installer
  (probe top-level packages, install deps
  named by No module named errors) had
  no tests — a charset slip here turns
  probe output into arbitrary install
  arguments. Pinned with a scripted
  run() stand-in: candidate selection
  (top-3 sorted dirs with __init__.py,
  skip-names tests/test/docs/doc/scripts/
  examples excluded, no-init dirs
  excluded), probe invocation shape
  ([py,-c,import NAME], cwd=repo,
  timeout=120), install only on rc!=0
  with a clean No module named 'X'
  capture (other ImportErrors,
  shell-metachar and space-bearing names
  never install), dashed module names
  install, install failure ignored with
  the note kept, re-probe loop bounded at
  3 passes with per-pass notes joined by
  '; ', clean probe breaks immediately.
  Bench suites: 210 tests OK across six
  modules (was 205); mock oracles OK
  then 0/2. Dogfood cycle 732 recorded
  as FAIL on infrastructure again
  (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/733 projects.
- make_venv mode selection gains pin
  tests (benchmarks test-only, no
  production change): venv creation
  prefers uv with editable install,
  falls back to regular+PYTHONPATH when
  editable fails (era setuptools without
  PEP 660 support), then stdlib venv
  when uv is absent; no tests existed.
  Pinned with a scripted run() stand-in
  and which() spy: uv venv invocation
  shape (--python 3.10 --clear, timeout
  300) and its failure tail (uv venv
  failed: prefix, mode none, no further
  calls); editable success returns mode
  editable with the repair note spliced
  into the tail and the uv pip prefix
  handed to _repair_imports;
  editable-failure falls through to
  regular install (regular+PYTHONPATH
  mode, tail from the regular install);
  dual install failure returns mode none
  with both outputs joined under the
  fallback marker and no repair
  attempted; stdlib fallback uses
  sys.executable -m venv and the py -m
  pip prefix; stdlib creation failure
  returns the distinct venv failed:
  prefix. One test-harness fix in the
  new net (missing sys import). Bench
  suites: 216 tests OK across six modules
  (was 210); mock oracles OK then 0/2.
  Dogfood cycle 733 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/734 projects.
- run_instance early stages gain pin
  tests (benchmarks test-only, no
  production change): the official
  per-instance pipeline (clone,
  checkout, clean, venv setup, agent
  run, patch capture, reset, apply,
  tamper scan) had no direct tests —
  jobs tests stub run_instance
  wholesale. Pinned with a scripted
  run() stand-in and stubbed venv/
  agent: clone failure is
  infra_fail/clone with redacted tail
  and no further calls (and clone only
  runs when .git is absent); venv
  failure is infra_fail/setup after
  checkout+clean with setup_mode
  recorded; agent env composition (venv
  bin first on PATH, PYTHONPATH=repo,
  NO_COLOR=1, AUTOBUILD_MAX_TURNS from
  args) and prompt carrying the problem
  statement; agent TimeoutExpired
  records agent_status timeout and
  continues to patch capture; nonzero
  agent rc records exit-N; empty
  captured patch returns
  unresolved/empty_patch after
  reset+clean with git apply never
  reached (full call order pinned);
  patch-apply failure returns
  unresolved/patch_apply_failed with
  patch_apply_ok False and patch_bytes/
  patch stored via bounded_patch; a
  conftest-creating patch stops at
  verifier_tamper_surface with
  tamper_files named after successful
  apply. Bench suites: 222 tests OK
  across six modules (was 216); mock
  oracles OK then 0/2. Dogfood cycle 734
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/735 projects.
- run_instance eval stages gain pin
  tests (benchmarks test-only, no
  production change): cycle 734 pinned
  early stages through the tamper stop;
  the verdict stages after it were
  unpinned. Pinned with a scripted
  run() stand-in: test-patch apply
  failure is infra_fail/test_patch_apply
  with redacted tail; test-file reset
  probes unlink agent copies of test
  files absent upstream (cat-file probe
  fails) and keep them when present
  upstream; JUnit verdicts drive
  f2p_all_passed (all-passed xml
  resolves, skipped xml blocks resolved
  despite rc 0, missing xml leaves
  all_passed None and falls back to rc)
  with the junit temp file cleaned up;
  empty PASS_TO_PASS sample shortcuts to
  p2p_all_passed True with no second
  pytest call and p2p_total recorded;
  PASS_TO_PASS sampling capped at 10 ids
  with per-instance eval_timeout handed
  to both pytest calls and recorded;
  resolved requires both rcs 0 and
  neither verdict False; Django repos
  route through runtests.py with dotted
  labels extracted from paren ids and
  verdicts from label output. Bench
  suites: 229 tests OK across six modules
  (was 222); mock oracles OK then 0/2.
  Dogfood cycle 735 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/736 projects.
- Agent subprocess wrappers gain
  invocation pin tests (benchmarks
  test-only, no production change): the
  two agent subprocess wrappers had no
  direct tests (run_instance tests stub
  them). Pinned with a recording
  run_group stand-in: exact argv for ours
  (binary, --provider http, --model from
  AUTOBUILD_MODEL with the
  stealth/tinsel-alpha default and
  empty-string passthrough, --endpoint
  chat-completions URL, --unattended
  --allow-shell, prompt last),
  cwd/timeout/env identity hand-off,
  pass_key=True (only agent runs receive
  the provider key), verbatim result
  passthrough; alternate agent writes
  its alternate-home config.toml
  byte-exact (openrouter provider,
  responses wire, danger-full-access
  sandbox), creates parent dirs, invokes
  exec -s danger-full-access with bypass
  flags and prompt last, injects its
  home env var into a COPY of the env
  leaving the caller dict unmutated,
  also pass_key=True. Bench suites: 232
  tests OK across six modules (was 229);
  mock oracles OK then 0/2. Dogfood
  cycle 736 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/737 projects.
- _run_task_body/run_task gain pin
  tests (benchmarks test-only, no
  production change): the local bench
  per-task pipeline (input staging,
  limits precedence, agent argv/env,
  checker isolation env, timeout-to-
  field mapping, bounded redacted tails,
  workspace lifecycle) had only a
  summary-level smoke test. Pinned with
  a scripted run_group stand-in:
  happy-path record fields exact (perf
  parse incl. reasoning, ERROR: counting,
  agent_exit, timeouts recorded), agent
  argv/env (pass_key=True, NO_COLOR,
  AUTOBUILD_MAX_TURNS) vs checker argv/
  env (PYTHONPATH=work first, key
  scrubbed by default), limits.json
  overriding args for agent/checker
  timeouts and max turns, input/ staged
  before the agent runs, agent
  TimeoutExpired records timeout status
  with partial output kept and checker
  still graded, checker TimeoutExpired
  fails the task with its tail, tails
  bounded (checker 1500, agent 3000) and
  key-redacted, keep_workspace field
  semantics, run_task BOM-stripped/
  stripped prompt hand-off, workspace
  removal after runs, oversize prompt
  refusal by name. Two test-harness
  fixes in the new net (exception
  dispatch order in the stand-in;
  inverted workspace-lifecycle
  assertion). Bench suites: 238 tests OK
  across six modules (was 232); mock
  oracles OK then 0/2. Dogfood cycle 737
  recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/738 projects.
- merge_official.load_doc gains pin
  tests (benchmarks test-only, no
  production change): the bounded ingest
  shared by destination and candidate
  docs had no direct tests (main-flow
  pins at cycle 720 exercised it
  indirectly). Pinned: missing file
  loads as empty records doc; bare-list
  documents wrap UNVALIDATED (even
  records main would refuse load fine —
  candidate validation happens later in
  main, which is exactly the asymmetry
  the merge flow relies on); dict
  documents validate every existing
  record at load (bad trial, string
  resolved, non-object entries refused
  by name); invalid UTF-8 and invalid
  JSON refused by name; non-object/
  non-list shapes refused; BOM-prefixed
  documents load (utf-8-sig). Bench
  suites: 242 tests OK across six modules
  (was 238); mock oracles OK then 0/2.
  Dogfood cycle 738 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/739 projects.
- perf_metrics alternate-agent accounting
  gains pins (benchmarks test-only, no
  production change): shared perf-line
  fields were agreement-netted against
  run_bench.parse_perf (cycle 626), but
  the alternate agent tokens used total
  is perf_metrics-only accounting.
  Pinned: last tokens used report wins,
  comma grouping stripped, newline form
  accepted, absent/malformed report
  reads 0 (colon form does not match),
  trailing comma captured then stripped,
  a perf line alone leaves
  total_tokens_reported at 0 (never the
  prompt+completion sum — the channels
  are independent), mixed outputs keep
  both channels separate, tool_errors
  counts ERROR: occurrences. Bench
  suites: 247 tests OK across six modules
  (was 242); mock oracles OK then 0/2.
  Dogfood cycle 739 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/740 projects.
- verify_oracle edge semantics gain pin
  tests (benchmarks test-only, no
  production change): basics existed
  (good oracle passes, missing/empty
  refused, limit timeouts honored both
  directions, stdlib-shadow guard,
  negative control refusal). Edges now
  pinned with a scripted run_group
  stand-in: negative-control checker
  timeout counts as rejection and
  verification proceeds; oracle failure
  message carries the redacted tail
  bounded to 500 chars with the env key
  replaced by ***; scratch work and
  negative-control dirs are cleaned on
  success AND refusal paths; limits.json
  checker_timeout_sec bounds both checker
  runs while timeout_sec bounds the
  oracle run (caller timeout only the
  fallback), with stage order
  negative-checker -> oracle -> positive-
  checker; oracle env PYTHONPATH points
  at its scratch workdir with input
  staged before it runs; absent input/
  dir still verifies. Two test-oracle
  errors found and fixed in the new net
  (key placed beyond the 500-char tail
  cut so *** never appeared; staged-input
  existence asserted after
  finally-cleanup deleted the scratch
  dir — both expectations corrected to
  production semantics). Bench suites:
  252 tests OK across six modules (was
  247); mock oracles OK then 0/2.
  Dogfood cycle 740 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/741 projects.
- Sweep permission-denied paths gain
  fail-closed pins (benchmarks
  test-only, no production change): the
  cycle 713 end-to-end sweep net covered
  detection, skip parity, FIFO/dangling/
  oversize fail-closed and hostile
  filenames, but not permission
  failures. Now pinned: an unreadable
  subdirectory (chmod 000) fails SWEEP
  INCOMPLETE via the walk-error callback
  naming the directory (its banned
  contents are never silently skipped),
  and an unreadable regular file (chmod
  000) fails SWEEP INCOMPLETE naming the
  file. Both restore permissions
  in-test so cleanup cannot strand
  locked fixtures. Bench suites: 254
  tests OK across six modules (was 252);
  mock oracles OK then 0/2. Dogfood
  cycle 741 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/742 projects.
- Sweep verdict precedence/truncation/
  cap-boundary gain pins (benchmarks
  test-only, no production change):
  cycle 713/741 nets covered detection,
  skip parity, and fail-closed classes,
  but not verdict composition. Now
  pinned end-to-end on planted trees:
  more than 20 unreadable entries list
  the first 20 in walk order with an
  exact (+5 more) summary and no 21st
  name leaked; hits take precedence over
  incomplete when both classes are
  present (SWEEP FAILED wins, banned
  file named); a file of exactly
  MAX_SCAN_BYTES is scanned (bound is
  strictly greater-than) so a banned
  term near the end still fails,
  complementing the over-cap INCOMPLETE
  pin. Bench suites: 257 tests OK across
  six modules (was 254); mock oracles OK
  then 0/2. Dogfood cycle 742 recorded
  as FAIL on infrastructure again
  (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/743 projects.
- REPL splash store-label variants gain
  pin tests (test-only, no production
  change): startup splash prints the
  session-store line only when
  .autobuild exists (clean count,
  blocked-store wording instead of a
  misleading zero, or the 16MiB-capped
  lower-bound disclosure); the loop-level
  surfaces were unpinned (slash dispatch
  and doctor composition were netted at
  unit level). Pinned end-to-end through
  run_session_io on an empty cursor: no
  .autobuild prints no store label;
  empty store prints 0 entr(ies); three
  appended entries print 3 entr(ies); a
  symlinked session file prints the
  blocked/resume-disabled label; a
  >16MiB transcript prints the
  capped-count label with the
  first-16MiB-counted disclosure
  (expected count taken from
  count_capped itself). One test-harness
  fix in the new net (inserted test
  initially lost its #[test] attribute
  in the edit anchor; restored,
  neighbouring broken-writer test
  verified still collected). Result:
  clean — all pins agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-742 precedent). Suites: 740
  default / 777 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 743 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/744 projects.
- REPL splash undo/notes/resumed lines
  gain pin tests (test-only, no
  production change): cycle 743 pinned
  the store-count label variants; the
  remaining startup lines were
  unpinned. Pinned end-to-end through
  run_session_io on an empty cursor: no
  journal and no notes prints no undo
  line; a two-frame on-disk journal
  prints the depth line with the exact
  undoable wording; a NOTES.md with
  unchecked items prints the notes
  suffix naming the next unchecked item;
  one persisted user/assistant pair
  prints the resumed-turns line; a
  symlinked .autobuild (blocked journal)
  prints the blocked undo line and no
  undoable-depth line. No test-harness
  fixes needed this cycle (attribute
  discipline from cycle 743 applied).
  Result: clean — all pins agreed. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-743 precedent). Suites: 741
  default / 778 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 744 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/745 projects.
- REPL loop flows gain pin tests
  (test-only, no production change):
  slash dispatch was netted at unit
  level (cycle 661) and splash lines at
  743/744; the loop wiring itself was
  unpinned end-to-end. Pinned through
  run_session_io on scripted stdin with
  a mock provider: EOF prints one prompt
  then the farewell line; empty lines
  reprompt (3 prompts for 2 empties +
  exit); /exit /quit /q in any case stop
  processing later input; fresh /usage
  line byte-exact; /undo with no journal
  says nothing to undo; /undo 0/21/x/-1/
  2.5 all refuse invalid count (expected
  1..20); /hel suggests /help, /boguszz
  gets the plain unknown line, /model
  extra names the stray argument; /clear
  on a persisted turn reports cleared
  from memory and disk with the store
  verifiably empty afterwards; an
  over-16MiB input line is discarded by
  name with the byte limit and the loop
  continues. Result: clean — all pins
  agreed. Kept as regression protection
  (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-744 precedent). Suites: 742
  default / 779 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 745 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/746 projects.
- REPL loop undo/traces/persistence
  flows gain pin tests (test-only, no
  production change): cycle 745 pinned
  prompt/exit/usage/refusal flows; the
  stateful loop effects were unpinned.
  Pinned end-to-end through
  run_session_io: /undo pops journal
  frames LIFO (skipped jail-escaping
  snapshot named, creation undo deletes
  the file), /traces exports store lines
  with the two-space prefix and names
  the blocked-store refusal on a
  symlinked session file, and a plain
  mock turn persists exactly the user
  entry plus the assistant draft to the
  store. One test-fixture fix in the new
  net (blocked-traces case consumed the
  session file the normal-traces case
  needed; re-appended after symlink
  removal). Result: clean — all pins
  agreed. Kept as regression protection
  (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-745 precedent). Suites: 743
  default / 780 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 746 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/747 projects.
- REPL counted-undo/theme/TUI flows
  gain pin tests (test-only, no
  production change): cycles 745/746
  pinned prompt/exit/usage/refusals and
  single undo; counted undo, theme
  listing and the TUI splash frame were
  unpinned. Pinned end-to-end through
  run_session_io: /undo 2 restores both
  journaled frames in LIFO order with
  exact prior bytes verified on disk;
  /undo 20 with a single frame restores
  it once with no nothing-to-undo line
  and no invalid-count refusal; /theme
  prints the Automata gray system header
  and palette role rows; tui_mode prints
  the framed AUTOBUILD splash containing
  provider and model in the status bar.
  One test-fixture bug found and fixed
  in the new net (hand-computed base64
  for one snapshot payload was wrong;
  corrected after the failure diff).
  Result: clean — all pins agreed. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-746 precedent). Suites: 744
  default / 781 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 747 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/748 projects.
- REPL turn rendering/usage/help flows
  gain pin tests (test-only, no
  production change): cycles 745-747
  pinned prompt/exit/usage/refusals,
  undo counting, traces, persistence,
  theme and the TUI splash frame; what a
  plain turn renders, what /usage
  reports after turns, the TUI turn
  frame and the /help listing were
  unpinned end-to-end. Pinned through
  run_session_io with a mock provider: a
  plain turn renders its draft summary;
  /usage afterwards reports the
  accumulated turn count in the exact
  line format (mock turns move the count
  only); /doctor after a turn shows the
  mock provider line; two mock turns
  count as 2 with zero tokens; tui_mode
  frames the turn with provider/model in
  the status bar; /help lists every
  slash command. One test-compile fix
  in the new net (temp_dir path typo).
  Result: clean — all pins agreed. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-747 precedent). Suites: 745
  default / 782 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 748 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/749 projects.
- checker_effectively_empty AST edges
  gain pin tests (benchmarks test-only,
  no production change): basics existed
  (whitespace/comment/docstring-only
  empty; real code and unparseable not
  empty). Edges now pinned: only a
  leading str-constant docstring is
  discounted (bytes/numeric leading
  constants count as code; a second
  string statement remains code; raw and
  implicitly-concatenated docstrings
  still discount); future imports, lone
  async/class/function defs and plain
  assignments all count as code; missing
  files, invalid UTF-8 and NUL bytes
  read as not-empty (noisy failure
  preserved, never vacuous); shebang-only
  and coding-cookie files read as empty.
  Bench suites: 261 tests OK across six
  modules (was 257); mock oracles OK
  then 0/2. Dogfood cycle 749 recorded
  as FAIL on infrastructure again
  (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid
  key is restored to /tmp/opencode/or_key.
  Scorecard: 591/750 projects.
- Config env mapping and set() clamps
  gain pin tests (test-only, no
  production change): parse_kv and merge
  trust were netted at cycle 653 and
  trust-flag presence at the env layer
  hand-tested; the full nine-variable env
  mapping, blank-value semantics, numeric
  clamps and bool spellings at the set()
  layer were unpinned. Pinned: all nine
  AUTOBUILD_* vars map to their fields;
  blank identity values keep current
  fields while blank verify/lessons store
  empty (off) yet presence still flips
  their trust flags; max_turns clamps
  1..=200 and shell_timeout 1..=600 with
  unparseable keeping current; boolean
  spellings accept only 1/true/yes/on
  trimmed case-insensitively (2/enabled/
  empty disable); keys canonicalize
  trim+lowercase so Model and MAX_TURNS
  work; unknown keys stored inertly;
  identity values trimmed. Result:
  clean — all pins agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-749 precedent). Suites: 746
  default / 783 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 750 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/751 projects.
- Config load trust-order composition
  gains pin tests over a behavior-
  identical testable seam (test-only
  plus a pure extraction, no behavioral
  change): merge_file trust guards and
  env mapping were pinned at cycles 653/
  750, but the three-layer composition
  in Config::load (home trusted,
  workspace untrusted, env trusted last)
  had no end-to-end pin. load() now
  delegates to load_from(home, workspace,
  env-getter) with identical order and
  the now-dead apply_env wrapper removed.
  Pinned over real temp files: home
  grants apply; workspace explicit
  allow_shell=false withholds over the
  home grant while its auto_approve grant
  and endpoint redirect are refused, and
  its model/max_turns/verify/lessons
  values apply untrusted; env wins last
  and promotes verify trust while lessons
  stays untrusted when env leaves it
  alone; missing home skips cleanly. Two
  compile fixes in the extraction (Path
  qualification, borrow at the call site).
  Result: clean — all pins agreed. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-750 precedent). Suites: 747
  default / 784 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 751 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/752 projects.
- merge_file bounded-read edges gain
  pin tests (test-only, no production
  change): the 256KiB cap/truncation
  semantics, invalid-UTF8 wholesale
  refusal and non-regular-file no-ops in
  merge_file were documented in code but
  unpinned (cycle 653 fuzzed parse_kv and
  small-file merges only); a regression
  here lets a planted oversize or FIFO
  workspace config slurp memory or block
  startup before trust filtering runs.
  Pinned: oversize file applies only
  complete lines within the cap (a line
  straddling the cap and everything after
  it drop whole); oversize with no
  newline inside the cap applies nothing;
  a file exactly at the cap applies
  fully; invalid UTF-8 in the kept prefix
  ignores the file wholesale including
  earlier valid lines; missing path and
  directory path are prompt no-ops;
  unreadable file is a no-op; a FIFO
  returns promptly instead of blocking on
  open; a symlink to a regular file
  applies while a symlink to a directory
  does not. Two test-fixture fixes in the
  new net (a mangled format string from
  the edit anchor, then an off-by-one in
  the exact-cap padding arithmetic).
  Result: clean — all pins agreed. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-751 precedent). Suites: 748
  default / 785 http green; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 752 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/753 projects.
- load_task_limits boundary and refusal
  edges gain pin tests (benchmarks
  test-only, no production change):
  TaskLimitsTests pinned missing/valid/
  partial basics and a refusal list;
  boundary-adjacent values, the 64KiB
  cap, invalid UTF-8, directory-as-file,
  duplicate keys and message naming were
  unpinned, and a slip here silently
  mis-budgets a cohort or fails it
  mid-run instead of up front. Pinned:
  exact lo/hi values accepted (timeout
  1/86400, checker 1/3600, turns 1/1000);
  adjacent 86401/3601/1001 refused;
  oversize over 64KiB refused by name,
  exactly 64KiB accepted; invalid UTF-8
  and empty files refused; directory in
  place of the file refused via the
  cannot-read path; duplicate keys
  last-wins; null/nested/list values
  refused; messages name key and range;
  fresh dict per call. Bench suites: 270
  tests OK across six modules (was 261);
  mock oracles OK then 0/2. Dogfood
  cycle 753 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/754 projects.
- traces export writer arms gain pin
  tests over a behavior-identical
  writer seam (test-only plus a pure
  extraction, no behavioral change):
  export_traces wrote straight to locked
  stdout/stderr, so existing tests could
  check only exit codes (missing store
  succeeds empty, blocked FIFO refuses)
  while the success bytes, the exact
  refusal texts, the over-cap arm and
  the failing-writer arm were unpinned.
  export_traces now delegates to
  export_traces_to(cfg, out, err) with
  identical messages and exit codes, and
  out_line/out_str accept unsized
  writers. Pinned: a two-entry store
  exports exactly two newline-terminated
  lines with SUCCESS and an empty err; a
  failing out writer FAILs; a missing
  store is an empty SUCCESS through the
  seam; an over-cap store (sparse file
  past 64MiB with a further line after
  the over-cap segment, since a final
  over-cap line ending the file is
  counted not truncated per count_capped
  semantics) refuses with the 64MiB
  message and exports nothing; a blocked
  FIFO store refuses with the blocked
  message and exports nothing. One
  compile fix in the extraction (unsized
  writer bound) and one test-fixture fix
  (the over-cap file initially had no
  segment after the over-cap line, so by
  documented count_capped semantics it
  was not truncation). Result: clean —
  all pins agreed. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-753
  precedent). Suites: 749 default / 786
  http green; release http build ok;
  mock oracles OK then 0/2. Dogfood
  cycle 754 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/755 projects.
- recompute_summary/key_of/canonical
  edges gain pin tests (benchmarks
  test-only, no production change):
  earlier direct pins covered None
  coercion, last-wins dedupe, trial>1
  exclusion and round-half-even seconds;
  the three-field token sum with real
  values, trial=0 inclusion, default-
  trial dedupe interplay, missing-field
  records, multi-agent separation, the
  exact note string and nonzero 6dp cost
  rounding were unpinned, and a slip
  here silently corrupts the published
  headline comparison. Pinned: tokens
  sum prompt+completion+total reported
  with missing/None as 0; trial=0 counted
  (only trial>1 excluded) while a missing
  trial dedupes against explicit trial=1
  last-wins; a bare agent/instance record
  counts with zeroed metrics; empty input
  gives an empty summary; two agents stay
  independent, status error is not
  infra_fail, 2.26s rounds to 2.3 and
  cost 1.23456789 rounds to 1.234568;
  key_of defaults and canonical key-order
  insensitivity pinned directly. Bench
  suites: 275 tests OK across six modules
  (was 270); mock oracles OK then 0/2.
  Dogfood cycle 755 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/756 projects.
- Score-interval function gains
  differential and invariant pin tests
  (benchmarks test-only, no production
  change): the 95% score interval behind
  every published headline had zero
  direct test references (grep-verified);
  a slip in its centre/half-width algebra
  or clamping would silently misstate
  every reported confidence interval.
  Pinned: agreement with an independently
  written formula over a grid (k=0..n for
  n in 1,2,3,5,10,100,176,1000 at z=1.96,
  1.0 and 2.576, tolerance 1e-12); literal
  published anchors (58/176 rounds to
  0.2644-0.4020, 58/175 to 0.2660-0.4041);
  endpoints (lo at k=0 is 0, hi at k=n is
  1); degenerate n=0 returns (0.0, 0.0)
  for any k and z=0 collapses to the point
  rate; invariants (bounds inside [0,1],
  interval covers the raw rate, lo
  monotone in k, k versus n-k symmetry);
  wider z strictly widens; out-of-range
  counts raise TypeError through the
  complex square root, pinning current
  refusal semantics. Bench suites: 282
  tests OK across six modules (was 275);
  mock oracles OK then 0/2. Dogfood
  cycle 756 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/757 projects.
- compare aggregator edges gain pin
  tests (benchmarks test-only, no
  production change): basics existed for
  trial1_by_agent, repeat_consistency_
  by_agent and aggregate_results (counts/
  infra, repeat exclusion, supersede
  dupes, missing-trial default, all/any
  consistency, empty/absent/nonempty
  aggregate branches). Unpinned edges now
  pinned: trial=0 forms a distinct dedupe
  key from trial=1 so one instance can
  double-count in the headline denominator
  (only trial>1 is excluded); records
  missing agent or instance_id raise
  KeyError by direct indexing while
  trial>1 records skip before indexing
  and cannot raise; reasoning_dropped
  counts by truthiness; single-trial
  agents are absent from consistency stats
  entirely and a trial-0 plus trial-1 pair
  qualifies as a mixed multi-trial
  instance; aggregate_results with
  explicit results=None takes the stored-
  summary fallback, pass counts by
  truthiness, pass_rate rounds to 3dp,
  means round half-even to 1dp, and
  missing numeric fields default to zero.
  Bench suites: 288 tests OK across six
  modules (was 282); mock oracles OK then
  0/2. Dogfood cycle 757 recorded as FAIL
  on infrastructure again (expired key,
  401 before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/758 projects.
- Official-runner argparse types and
  second interval copy gain pin tests
  (benchmarks test-only, no production
  change): _jobs_int had zero test
  references and _positive_int refusal
  semantics were unpinned; a slip lets a
  typo spawn an unbounded worker storm,
  or a zero timeout silently instant-
  fail every run instead of refusing at
  parse time. The runner's score-interval
  function is a second copy of the
  comparison module's and must agree
  exactly or the console headline
  desyncs from comparison.md. Pinned:
  _jobs_int accepts 1..32 inclusive and
  refuses 0, 33, negatives, non-numeric,
  float and hex strings with the exact
  range message; _positive_int refuses
  zero/negatives with its exact message
  while non-numeric input leaks the bare
  ValueError from int(); the two interval
  copies agree exactly over grids up to
  n=1000 plus spot z values, the n=0 case
  and the published anchor, and both raise
  TypeError out of range; p2p_total_for
  maps missing/None/empty to 0;
  instance_eval_timeout falls back only
  when the key is absent. Bench suites:
  293 tests OK across six modules (was
  288); mock oracles OK then 0/2. Dogfood
  cycle 758 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/759 projects.
- Third interval copy, second jobs-type
  copy, checker-isolation command and
  recorder named-write gain pin tests
  (benchmarks test-only, no production
  change): the bench runner's score-
  interval function is the third copy of
  the headline interval with zero test
  references (drift desyncs the console
  from comparison.md), its jobs type is a
  second copy of the bounded worker-count
  type (zero references), the isolated
  checker command had zero references yet
  is the separate-verifier integrity seam
  keeping a workspace module from
  shadowing the stdlib inside the grader,
  and the recorder's named-write converts
  write errors to a named refusal
  unpinned. Pinned: three-copy exact
  interval agreement over grids plus spot
  z values, degenerate and anchor cases,
  and out-of-range refusal; two-copy jobs
  agreement on value or exception type and
  message over 13 probe strings; isolated
  checker argv structure and a real run
  against a hostile workspace module
  (stdlib intact, argv reset, __main__
  name, appended path order); named-write
  success content and named refusal on
  OSError. Bench suites: 299 tests OK
  across six modules (was 293); mock
  oracles OK then 0/2. Dogfood cycle 759
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/760 projects.
- JUnit id normalization and test-file
  candidate collection gain direct pin
  tests (benchmarks test-only, no
  production change): both had zero direct
  test references (behavior exercised only
  indirectly through junit verdicts and
  bare-id resolution), and normalization is
  the join between requested ids and parsed
  testcase keys - a slip silently flips
  verdicts to missing/fail, while candidate
  collection decides which files bare-id
  resolution can even see. Pinned: first-
  double-colon path split with .py suffix
  strip and slash-to-dot conversion in the
  path part only (a slash inside the rest
  survives untouched), empty rest collapsing
  to the dotted path, bare filenames keeping
  their .py suffix, extra :: segments
  flattened, backslashes untouched, empty
  string identity; candidate collection
  recurses, sorts by path string without
  duplicates, includes test_-prefixed and
  _test.py-suffixed files plus symlinked
  files, excludes exactly-named venv
  directories but not .venv, and does not
  descend symlinked directories. One test-
  fixture fix (missing local import in the
  new net). Bench suites: 301 tests OK
  across six modules (was 299); mock
  oracles OK then 0/2. Dogfood cycle 760
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/761 projects.
- _find_bare_def gains direct pin tests
  (benchmarks test-only, no production
  change): the bare-id locator had a
  single indirect reference through
  resolve_bare_ids tests, while its return
  contract (empty string for module-level,
  joined class path for methods, None
  absent) drives the node-id reconstruction
  that verdicts join against. Pinned:
  module-level forms (sync, async, tab-
  separated, decorated, def after a class
  line) all return the empty string; class-
  stack resolution joins enclosing classes
  by indentation (nested classes, sibling
  replacement, over-indented methods still
  resolving to their class); word-boundary
  refusals (test_a does not match test_ab
  or test_a_b, comments never match);
  regex-metachar test ids matched literally
  via escaping; absent returns None
  distinct from the empty hit; and the
  current text-scan limitation that an
  indented def inside a string literal
  still counts as a hit. Bench suites: 306
  tests OK across six modules (was 301);
  mock oracles OK then 0/2. Dogfood cycle
  761 recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/762 projects.
- Doctor display helpers gain direct
  pin tests (test-only, no production
  change): workspace/provider/model/
  endpoint/notes display helpers were
  exercised only through composed doctor
  output (cycles 663/689), so their
  individual edge semantics could drift
  silently between compositions. Pinned
  directly: workspace_display_for marks
  missing paths and existing non-
  directories while leaving directories
  bare; blank or whitespace provider
  renders (default) and blank model
  renders (empty); endpoint_display_for
  marks empty endpoints (empty), undialed
  endpoints (unused) and dialed cleartext
  endpoints (plaintext) including case-
  insensitive scheme and leading-space
  forms, and redacts userinfo passwords
  and sensitive query values while leaving
  a bare query pair without '=' untouched;
  notes_suffix_for is empty when absent,
  names a non-regular NOTES.md instead of
  reading it, reports the unchecked count
  with the next unchecked item clipped,
  omits unchecked at zero, and pins the
  empty-file suffix to one of its two
  current forms. Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761
  precedent). Suites: 750 default / 787
  http green; release http build ok;
  mock oracles OK then 0/2. Dogfood cycle
  762 recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/763 projects.
- Recorder cell escaper and second
  positive-int copy gain pin tests
  (benchmarks test-only, no production
  change): the recorder's markdown-cell
  escaper (pipe escaping and newline
  folding) had only indirect render
  coverage, so a slip breaks table
  alignment or lets a newline forge extra
  rows in the published scorecard; the
  bench runner's positive-int argparse
  type is the second copy of the official
  runner's, pinned at cycle 758 only for
  the official copy. Pinned: esc literal
  semantics (pipe to backslash-pipe,
  newline to space, carriage return
  survives, pre-existing backslash
  untouched, str() coercion for numbers/
  None/bool) plus a 2000-case differential
  against a per-character model over a
  mixed alphabet; two-copy positive-int
  agreement on value or exception type and
  message over nine probe strings
  including whitespace-padded, zero,
  negative and non-numeric forms. Bench
  suites: 309 tests OK across six modules
  (was 306); mock oracles OK then 0/2.
  Dogfood cycle 763 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/764 projects.
- Fourth interval copy extended to
  four-copy agreement pins (benchmarks
  test-only, no production change): the
  recorder's score-interval copy was
  cross-checked only against the
  comparison module over a small grid
  (k up to 11, n up to 13) plus endpoint
  inequalities; the bench-runner and
  official-runner copies were never
  compared against the recorder copy, so
  drift in any of the four headline
  intervals could desync one surface
  silently. Pinned: exact agreement of
  the recorder copy with all three other
  copies over k=0..n grids for n up to
  1000 (including the current dogfood
  denominator 763) at default z plus spot
  checks at z=1.0 and 2.576; the published
  anchor at 591/763 rounds to
  0.7436-0.8028; k=0 lower bound exactly
  0; z=0 collapse to the point rate; out-
  of-range counts raising TypeError in
  this copy too. Bench suites: 311 tests
  OK across six modules (was 309); mock
  oracles OK then 0/2. Dogfood cycle 764
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/765 projects.
- load_instances acceptance edges gain
  pin tests (benchmarks test-only, no
  production change): the cycle-712 net
  pins refusals exhaustively, but what
  loads was only partly pinned -
  PASS_TO_PASS optionality, extra-key
  preservation and no-trim id semantics
  decide whether valid operator data runs
  at all and whether returned records keep
  their fields. Pinned: PASS_TO_PASS
  absent, None and empty all load (it is
  not a required key); unknown extra keys
  including nested values survive into the
  returned data; test ids are never
  trimmed so whitespace-padded ids are
  distinct set members and do not overlap
  their trimmed forms in either list; a
  unicode-whitespace-only problem
  statement is refused through strip()
  semantics; a backslash-only instance_id
  is a single POSIX path component and
  loads (skipped dynamically off POSIX).
  Bench suites: 316 tests OK across six
  modules (was 311); mock oracles OK then
  0/2. Dogfood cycle 765 recorded as FAIL
  on infrastructure again (expired key,
  401 before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/766 projects.
- char_width range boundaries gain
  literal pin tests (test-only, no
  production change): fit/frame layout
  was differentially fuzzed at cycle 666,
  but the hand-rolled terminal-width
  range table itself had no literal pins,
  and a fuzz model sharing the same table
  cannot catch table drift. Pinned at
  both edges of every range (combining
  zero-width range, Hangul Jamo, CJK
  radicals/ideographs, Hangul syllables,
  compatibility ideographs, vertical
  forms, fullwidth, fullwidth signs,
  emoji block, plane-2 ideographs) plus
  documented quirks: only U+0300..U+036F
  measures zero (other combining marks,
  ZWJ and controls measure 1, with fit
  dropping controls separately), Yi
  syllables and halfwidth katakana
  measure 1, Hangul medial vowels measure
  1. Result: clean — all pins agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765 precedent).
  Suites: 751 default / 788 http green;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 766 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net lands
  on suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/767 projects.
- fg ANSI form and hex parser edges
  gain literal pin tests (test-only, no
  production change): cycle 658 fuzzed
  the theme surface against models, but
  the exact escape byte sequence and
  hex_to_rgb slice edges had no literal
  pins; a slip in the formatter silently
  changes every painted token, and multi-
  byte hex input must fail cleanly rather
  than panic on a char boundary. Pinned:
  fg emits the exact 38;2;r;g;b truecolor
  sequence with reset for valid hex
  (including uppercase digits and zero
  components) and returns the input string
  unchanged for every malformed form
  (named color, short, long, non-hex
  digits, missing hash, empty);
  hex_to_rgb accepts only exactly six hex
  digits after one leading hash (double
  hash, short, long and multi-byte inputs
  all None, no panic); VERSION equals the
  crate version from Cargo metadata so
  the const cannot drift from release
  versioning. Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/765/
  766 precedent). Suites: 752 default /
  789 http green; release http build ok;
  mock oracles OK then 0/2. Dogfood cycle
  767 recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/768 projects.
- Provider factory normalization edges
  gain pin tests (test-only, no
  production change): cycle-97 factory
  tests pin case-insensitive selection
  and unknown-name errors, but
  normalize_provider_name semantics
  (ASCII-only lowering after Unicode
  trim) and the blank-name arm were
  unpinned, and the unknown-provider
  message embedding the original
  untrimmed spelling was only substring-
  checked. Pinned: trim plus ASCII-
  lowercase behavior including tab and
  newline padding, empty string, and a
  non-ASCII uppercase letter (Greek Rho)
  keeping its case; a whitespace-only
  provider resolves through the empty-
  name arm and never yields the error
  provider; the unknown-provider error
  embeds the exact original spelling with
  its surrounding spaces inside the full
  expected message; clean_api_key
  remaining edges (empty and whitespace-
  only count as no key, interior tab
  preserved verbatim, padded single token
  trimmed). Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/765/
  766/767 precedent). Suites: 753 default
  / 790 http green; release http build ok;
  mock oracles OK then 0/2. Dogfood cycle
  768 recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/769 projects.
- Perf-line parser copies gain agreement
  pin tests (benchmarks test-only, no
  production change): the local runner's
  parse_perf and the official runner's
  perf_metrics share the same last-match-
  wins perf regex (the anti-inflation
  rule from cycle 626) but were pinned
  only separately, so a drift in either
  copy desyncs local-bench accounting
  from official accounting on identical
  agent output. Pinned: exact agreement
  on every shared key (tool_calls,
  prompt/completion tokens, cost_usd
  rounded to 6dp, reasoning_tokens,
  reasoning_dropped) over generated perf-
  line variants - tok segment present and
  absent, cached counts, reasoning tokens,
  reasoning=dropped, both combined, cost
  shapes ($1, $0.5, six-decimal rounding),
  multiple perf-shaped lines with last-
  match-wins in both parsers, no-match
  zero defaults, and lines embedded in
  surrounding noise text. Bench suites:
  318 tests OK across six modules (was
  316); mock oracles OK then 0/2. Dogfood
  cycle 769 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/770 projects.
- validate() refusal precedence and
  calendar edges gain pin tests
  (benchmarks test-only, no production
  change): the per-rule pins (cycle 708)
  check each rule alone, but the order in
  which simultaneous violations refuse
  (missing before unknown, tool_errors
  before result before date before text
  fields in declared order, int keys in
  declared order before cost) and the
  exact emitted key lists were unpinned,
  and two calendar forms that pass the
  digit-shape regex (unicode decimal
  digits, year 0000) were untested.
  Pinned: missing-keys refusal names keys
  in REQUIRED order and precedes unknown-
  keys (which lists sorted); the full
  precedence chain tool_errors, result,
  date, project-control, project-empty;
  int-key order with the type-vs-negative
  message split and cost checked last;
  unicode-digit and year-0000 dates
  refused through strptime; non-dict
  records pinned to current behavior
  (empty list refuses naming every
  required key, None raises TypeError).
  Bench suites: 323 tests OK across six
  modules (was 318); mock oracles OK then
  0/2. Dogfood cycle 770 recorded as FAIL
  on infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/771 projects.
- Diff LCS fallback threshold gains pin
  tests (test-only, no production
  change): the cycle-652 fuzz shapes were
  small, so the bounded fallback for
  middles over 4,000,000 LCS cells
  (coarse remove-all/add-all, preview-
  grade) never fired in tests. Pinned at
  the exact boundary: a 2100x2100 wholly-
  changed middle takes the fallback with
  replay-exact output (Context+Remove
  rebuilds old, Context+Add rebuilds new)
  and quantified render markers (2094
  removed/added lines); exactly
  4,000,000 cells (2000x2000 with a
  1998-line common subsequence) still
  takes the LCS path and keeps every
  common line; 2001x2001 cells falls back
  and drops even a 1999-line common
  subsequence, pinning the disclosed
  preview-grade tradeoff at the threshold.
  Result: clean — all pins agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770
  precedent). Suites: 754 default / 791
  http green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 771
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/772 projects.
- render_diff global budget boundaries
  gain exact-accounting pin tests
  (test-only, no production change): the
  alternating-changes test bounded output
  loosely (at most 260 lines, marker
  carrying some digit), leaving the exact
  elision arithmetic unpinned - the check
  that emits the global marker counts diff
  lines actually emitted excluding
  markers, the per-run marker itself
  consumes a budget slot, and exhaustion
  inside a long run head still emits that
  run marker before the global one.
  Pinned: exactly-at-budget renders (240
  diff lines) have no marker; one pair
  over elides exactly 3 with the exact
  marker line and 241 total lines; 900
  diff lines elide exactly 660; mid-run
  exhaustion after 235 emitted lines
  merges the last pair remove into a
  101-line run, emits 3 head lines plus
  its quantified marker plus 1 tail line,
  then the global marker quantifying 198
  elided of 437 total diff lines (241
  rendered lines). One test-oracle
  arithmetic fix in the new net (initial
  expectation forgot the run marker
  consumes budget and that DP merges the
  boundary remove into the long run;
  corrected after the failure diff).
  Result: clean — all pins agreed. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770/771
  precedent). Suites: 755 default / 792
  http green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 772
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/773 projects.
- Secret-redaction copies gain agreement
  pin tests (benchmarks test-only, no
  production change): the local runner's
  and official runner's redact helpers
  are identical env-key scrubbers pinned
  only separately (cycle 709 differential
  for one copy, bounded-patch interplay
  tests for the other), so drift in
  either copy leaks the env key into
  stored records or console output on one
  surface only. Pinned under controlled
  env: key present replaces every
  occurrence in both copies; empty-string
  and unset key pass text through
  unchanged in both; replacement is
  literal string replacement, not regex
  (a metacharacter key matches only
  itself); overlapping occurrences follow
  left-to-right replacement semantics
  identically; a unicode key redacts
  identically. Bench suites: 327 tests OK
  across six modules (was 323); mock
  oracles OK then 0/2. Dogfood cycle 773
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/774 projects.
- Argparse typed-value wiring gains
  CLI-surface pin tests (benchmarks
  test-only, no production change): the
  bounded worker-count and positive-int
  converters were pinned as functions
  (cycles 758/763), but their registration
  in both runners' main() parsers was
  unpinned - a wiring slip (wrong callable,
  dropped range) would silently accept 0
  timeouts or unbounded worker counts at
  the real CLI. Pinned through both main()
  entry points with patched argv: invalid
  jobs values refuse with argparse exit
  code 2 and the exact range message on
  stderr before any file access; zero
  timeout/trial values refuse with the
  positive-integer message; non-numeric
  positive values surface as argparse
  invalid-value errors; a valid jobs=32
  parses cleanly, proven by a later bad
  argument being the one refused in both
  argv orders. Bench suites: 331 tests OK
  across six modules (was 327); mock
  oracles OK then 0/2. Dogfood cycle 774
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/775 projects.
- Regrade flag-combination refusal
  precedence gains pin tests (benchmarks
  test-only, no production change): the
  three incoherent-combination refusals
  in main (regrade-out without regrade,
  verify-oracles with regrade, tasks with
  regrade) were pinned individually, but
  their precedence when several apply at
  once was unpinned - the first-named
  refusal is what operators act on, and a
  reordered check would misdirect them.
  Pinned: regrade-out refusal precedes
  verify-oracles when no regrade is
  present and writes nothing; verify-
  oracles refusal precedes the tasks
  refusal when both combine with regrade;
  with regrade-out satisfied by a real
  regrade, the tasks refusal fires and the
  out file is not created. Bench suites:
  332 tests OK across six modules (was
  331); mock oracles OK then 0/2. Dogfood
  cycle 775 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/776 projects.
- Main dispatch action arms gain
  writer-seam pin tests over a behavior-
  identical extraction (test-only plus a
  pure extraction, no behavioral change):
  the Version, Doctor and Init arms in
  main() wrote straight to locked
  stdout/stderr, so only init_project
  itself was pinned (cycles 703 and
  neighbours) while the printed lines,
  exit codes and write-failure tolerance
  of the arms were unpinned - a slip
  silently changes CLI output or exit
  status for whole subcommands. The arms
  now delegate to writer-parameterized
  helpers with identical output. Pinned:
  version line exact bytes with SUCCESS
  even on a failing writer; doctor arm
  emits paint(doctor(cfg)) plus newline
  with SUCCESS even on a failing writer;
  init Created and AlreadyExists lines
  exact with template effects verified on
  disk, Created tolerating a dead stdout
  while still creating the file; symlinked
  .autobuild dir refuses as FAILURE with
  the named error on stderr, nothing on
  stdout, and no config written through
  the link. Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775 precedent). Suites:
  756 default / 793 http green; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 776 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/777 projects.
- Main override application and parse-
  error/help arms gain pin tests over a
  behavior-identical extraction (test-only
  plus pure extraction, no behavioral
  change): parse_args itself was fuzzed
  at cycle 654, but applying ParsedArgs to
  Config in main() was unpinned wiring
  (which fields each flag touches, trust
  promotion from presence alone, blank-
  identity keep-current through set(),
  max_turns clamping through set(), and
  allow_shell never being cleared by an
  absent flag), as were the parse-error
  envelope with exit code 2 and the help
  arm output. The override block and both
  arms now delegate to writer-parameterized
  helpers with identical behavior. Pinned:
  defaults leave cfg untouched including a
  preset allow_shell; each override lands
  (model trimmed by set(), provider case
  preserved for the factory to normalize,
  endpoint and max_turns via set() with
  clamps 0 to 1 and 9999 to 200);
  verify/lessons trust follows flag
  presence even for blank values; parse
  errors render the exact prefixed
  envelope plus HELP on stderr with exit
  2; help writes HELP verbatim with
  SUCCESS even on a failing writer.
  Result: clean — all pins agreed on first
  run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775/776 precedent). Suites: 757 default
  / 794 http green; release http build ok;
  mock oracles OK then 0/2. Dogfood cycle
  777 recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/778 projects.
- One-shot dispatch arm gains writer-
  seam pin tests over a behavior-identical
  extraction (test-only plus pure
  extraction, no behavioral change): the
  Once arm in main() (seed from session
  store only where one exists, run the
  agent, append the turn back only when
  seeded, render the turn, emit undo-depth
  and reasoning-drop notes, always
  SUCCESS) was unpinned end to end, and
  its pristine-workspace rule (fresh one-
  shot and benchmark workspaces must not
  gain a session store) is load-bearing
  for benchmark reproducibility. The arm
  now delegates to a writer-parameterized
  helper with identical behavior, and
  render_turn_to accepts unsized writers.
  Pinned with a mock provider: a fresh
  workspace stays pristine (no store file
  created, turn rendered with prompt and
  perf line, no notes, SUCCESS); a pre-
  seeded store appends user prompt and
  assistant summary after the seeded pair;
  a dead stdout still yields SUCCESS with
  appends landed. One compile fix
  (unsized writer bound on render_turn_to)
  and one test-fixture fix (seeding
  requires a complete turn pair, so a lone
  user entry seeds zero and appends
  nothing; fixture corrected to a full
  pair). Result: clean — all pins agreed.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-777
  precedent). Suites: 758 default / 795
  http green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 778
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/779 projects.
- MCP serve-loop remaining arms gain pin
  tests (test-only, no production change):
  traced-vs-untraced byte parity, broken-
  pipe survival and invalid-UTF8 resync
  were pinned earlier, but the loop-level
  edges were not - immediate EOF, an
  unterminated final line still answered,
  the over-cap line exact parse-error body
  with resync to the next request, a write
  failure after successes stopping the loop
  with input unconsumed, and a flush
  failure stopping after the first
  response. Pinned exactly those arms
  through serve_io with counting writers
  (the over-cap body byte-exact including
  the 16777216 limit rendering, resync
  proven by the following ping answer).
  One test-fixture adjustment (each
  response emits in two write calls on
  this toolchain, so the fail-after budget
  is expressed in calls with the landing
  response counted in the comment).
  Result: clean — all pins agreed. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-778
  precedent). Suites: 759 default / 796
  http green; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 779
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/780 projects.
- MCP trace gating and trace fields gain
  pin tests over extracted pure cores
  (test-only plus pure extraction, no
  behavioral change): the trace env gate
  and the stderr trace label (method/id
  extraction with control-char stripping
  so a hostile line cannot inject terminal
  escapes into the operator console) were
  inline in serve plumbing with no pins -
  serve-loop wire responses were pinned
  at cycle 779, but trace only writes
  stderr, so its gating and label
  sanitization had no coverage at all.
  The env name is now a const, the bool
  mapping is a pure function over the same
  boolean spellings pinned at cycle 750,
  and trace_fields is the extracted label
  computation. Pinned: env name literal;
  unset/empty/unrecognized values off,
  1/true/yes/on (any case, padded) on;
  missing method renders empty and missing
  id renders null (the extract default);
  ESC/NUL/DEL bytes stripped from both
  fields. One test-oracle fix (initial
  expectation for the empty line missed
  the null id default; corrected after the
  failure diff) and one unused-variable
  warning fix (id bound asserted instead
  of ignored; suites restored to zero
  warnings and re-verified). Result:
  clean — all pins agreed. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-779
  precedent). Suites: 760 default / 797
  http green, zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 780 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/781 projects.
- Process-level MCP serve pins added as
  integration tests (test-only, no
  production change): the stdio server
  path (binary spawn, stdin/stdout wiring
  in serve(), EOF shutdown, trace env
  plumbing from main dispatch) had only
  in-process serve_io coverage (cycles
  690/779/780), so the production wiring
  that connects the serve action to the
  locked streams was unpinned - a wiring
  slip (wrong stream, missing lock, lost
  trace flag) would only surface for real
  MCP clients. New tests/mcp_serve.rs
  spawns the built binary via
  CARGO_BIN_EXE with poll-with-timeout EOF
  handling: initialize/ping/tools-list
  are answered in order with the
  notification silent, exit is success on
  EOF with empty untraced stderr, and the
  trace env adds method/id trace lines on
  stderr while stdout stays identical in
  shape. Result: clean — all pins agreed
  on first run in both feature sets. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-780
  precedent). Suites: 762 default / 799
  http green (incl. the 2 new process
  tests in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 781 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/782 projects.
- CLI subcommand surface gains process-
  level pin tests (test-only, no
  production change): main() dispatch
  wiring for version/help/parse-error/
  doctor/init/traces was pinned only in-
  process through extracted helpers
  (cycles 754/776/777/778) or not at the
  printed-line level, so the actual binary
  surface users and scripts depend on had
  no end-to-end coverage. New
  tests/cli_subcommands.rs spawns the
  built binary via CARGO_BIN_EXE with
  timeout-guarded waits: --version prints
  the exact crate-version line with exit
  0 and empty stderr; --help prints
  usage/flags with exit 0; an unknown flag
  exits 2 with the prefixed envelope and
  usage on stderr and nothing on stdout;
  doctor exits 0 naming provider and api-
  key segments; init creates then reports
  already-exists with template bytes
  preserved; traces exports nothing on a
  missing store and both seeded entries as
  JSONL when present. Result: clean — all
  pins agreed on first run in both feature
  sets. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-781 precedent). Suites: 766 default
  / 803 http green (incl. 4 new process
  tests in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 782 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/783 projects.
- One-shot and interactive dispatch arms
  gain process-level pin tests (test-only,
  no production change): the Once arm was
  seamed and pinned in-process at cycle
  778 and the interactive loop was pinned
  through run_session_io at cycles
  745-748, but the spawned-binary path
  (flag parsing to provider selection to
  Agent construction wiring, stdin lock
  into run_session, pristine-workspace
  rule at the process level) had no
  coverage - a wiring slip there breaks
  the primary invocation surface silently.
  Extended tests/cli_subcommands.rs with
  a stdin-capable runner: --provider mock
  with a prompt exits 0 rendering prompt
  and perf line with empty stderr and
  creates no session store in a fresh
  workspace; with a pre-seeded pair store
  the turn appends user and assistant
  entries; piped interactive stdin drives
  one mock turn (draft summary rendered)
  and /exit ends cleanly. Result: clean —
  all pins agreed on first run in both
  feature sets. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-782 precedent).
  Suites: 768 default / 805 http green
  (incl. the 2 new process tests in both),
  zero warnings; release http build ok;
  mock oracles OK then 0/2. Dogfood cycle
  783 recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/784 projects.
- TUI interactive and env-layer provider
  selection gain process-level pin tests
  (test-only, no production change): the
  framed interactive session was pinned
  in-process at cycles 747/748 and the
  config env mapping at cycle 750, but
  the spawned-binary wiring (the tui flag
  forcing framed mode on piped streams,
  stdin lock into run_session) and the
  env-layer provider selection at the real
  CLI (env provider selecting mock without
  any flag) had no end-to-end coverage.
  Extended tests/cli_subcommands.rs with
  env support in the runner: the tui flag
  with piped stdin renders the framed
  splash and the mock draft turn and exits
  0 on /exit; the env provider with a bare
  prompt exits 0 rendering prompt and perf
  line. Result: clean — all pins agreed on
  first run in both feature sets. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-783
  precedent). Suites: 770 default / 807
  http green (incl. 2 new process tests in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 784 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/785 projects.
- Sweep root handling and multi-term
  reporting gain pin tests (benchmarks
  test-only, no production change): the
  end-to-end sweep nets always pass an
  explicit root, leaving three operator-
  visible behaviors unpinned - a missing
  root must fail closed as INCOMPLETE (it
  does, naming '.' for the root itself via
  the walk-error relative path), the
  no-argument default root is the process
  cwd, and a file containing several
  banned terms reports one hit line per
  term in avoid-list order (not text
  order) with substring semantics. Pinned:
  missing-root INCOMPLETE with the '.'
  entry and exit 1 (verified empirically
  before pinning); default-root cwd
  behavior for both clean and banned
  trees; multi-term hit lines in avoid-
  list order with exact rel-path format;
  terms embedded inside larger words still
  hit. Bench suites: 336 tests OK across
  six modules (was 332); mock oracles OK
  then 0/2. Dogfood cycle 785 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net lands
  on suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/786 projects.
- Sweep verdict message exactness gains
  pin tests (benchmarks test-only, no
  production change): earlier sweep nets
  assert substrings, leaving the exact
  emitted forms unpinned - the oversize
  entry byte count, the exactly-20
  unreadable boundary (no overflow
  suffix), the domain term double-report
  (its text contains the short term, so
  both hit lines fire in avoid-list
  order), and skip-name matching being
  exact-name case-sensitive (lowercase
  notice and NOTICE.txt are scanned,
  unlike the exact skip basenames).
  Pinned: oversize entry carries the exact
  byte count (cap+1 rendered) and an
  oversize file containing a banned term
  at offset zero still reports INCOMPLETE
  never FAILED (oversize entries are
  skipped before scanning); exactly 20
  unreadable entries all listed with no
  overflow suffix; domain-term file
  produces both hit lines short-term first
  and no unrelated term line; lowercase
  notice and suffixed NOTICE.txt both scan
  and hit. Bench suites: 340 tests OK
  across six modules (was 336); mock
  oracles OK then 0/2. Dogfood cycle 786
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/787 projects.
- Sweep hit-list completeness gains pin
  tests (benchmarks test-only, no
  production change): the unreadable list
  truncates at 20 entries with an overflow
  suffix, but the hits list cap behavior
  was unpinned - exactly 21 unreadable
  entries overflow by the singular suffix,
  25 hit files must all print their hit
  lines with no truncation, and unicode
  filenames are reported verbatim (only
  Cc controls are stripped from verdict
  lines). Pinned: 21-fifo tree reports
  INCOMPLETE with the 20th entry present,
  the 21st absent as its own line, and the
  singular overflow suffix; 25 banned files
  produce 25 hit lines and no overflow
  suffix; an accented filename appears
  verbatim in its hit line. Bench suites:
  343 tests OK across six modules (was
  340); mock oracles OK then 0/2. Dogfood
  cycle 787 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/788 projects.
- Sweep root-shape handling gains pin
  tests (benchmarks test-only, no
  production change): earlier sweep nets
  use a readable directory root; a
  chmod-0 root and a regular-file root
  both fail closed as INCOMPLETE naming
  '.' (the walk-error relative name of the
  root itself, same shape as the missing-
  root net), and a trailing-slash root
  argument still reports clean relative
  paths with no dot-slash prefix. Pinned:
  locked root INCOMPLETE with the '.'
  entry and exit 1; file-as-root
  INCOMPLETE exit 1; trailing-slash root
  hit line uses the bare relative
  filename. Bench suites: 346 tests OK
  across six modules (was 343); mock
  oracles OK then 0/2. Dogfood cycle 788
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/789 projects.
- Sweep skip semantics gain pin tests
  (benchmarks test-only, no production
  change): skipped directories are pruned
  during traversal before descent, skip
  matching for directories is by exact
  name at any depth, a regular file named
  like a skipped dir is still scanned,
  and a directory named like a skipped
  file is still descended (skip-files
  matches basenames of files only).
  Pinned: a chmod-0 docs tree is never
  opened (clean verdict despite a banned
  term inside and no walk error); a regular
  file named target is scanned and hits; a
  NOTICE directory is descended and its
  inner file hits. Bench suites: 349 tests
  OK across six modules (was 346); mock
  oracles OK then 0/2. Dogfood cycle 789
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/790 projects.
- Jobs-plus-regrade refusal and its
  precedence gain pin tests (benchmarks
  test-only, no production change): the
  fourth incoherent-combination guard in
  main (jobs cannot combine with regrade,
  firing only when jobs != 1) had zero
  test references while its three sibling
  guards were pinned at cycles 725/775,
  and its precedence relative to the
  verify-oracles and tasks guards was
  unpinned. Pinned: jobs=2 with regrade
  refuses by name with nothing written;
  explicit jobs=1 (the sequential default
  value) regrades normally to exit 0;
  tasks guard precedes jobs guard and
  verify-oracles guard precedes jobs guard
  when several combinations apply at once.
  Bench suites: 350 tests OK across six
  modules (was 349); mock oracles OK then
  0/2. Dogfood cycle 790 recorded as FAIL
  on infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/791 projects.
- Official-runner prune-work disk reclaim
  gains pin tests (benchmarks test-only,
  no production change): the prune flag
  had zero test references while its
  sibling guards and paths were pinned.
  The contract pinned here is the ordering
  guarantee in record(): the summary is
  persisted before the per-instance work
  dir is removed, so pruning can never lose
  cohort results. Pinned through main()
  runs with a stubbed run_instance that
  creates marker work dirs: with the flag,
  all three instance dirs are removed, the
  output file still holds all records, and
  the prune banner prints once per
  instance; without the flag dirs are
  retained; dirs never created are
  tolerated silently; under strict with one
  unresolved instance the exit is still 1
  after pruning and persisting. Bench
  suites: 351 tests OK across six modules
  (was 350); mock oracles OK then 0/2.
  Dogfood cycle 791 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/792 projects.
- Official summary aggregation edges gain
  pin tests (benchmarks test-only, no
  production change): the happy-path main
  test asserts total_tokens on uniform
  records, but build_summary aggregation
  edges were unpinned - seconds rounding
  half-even to 1dp, cost rounding at 6dp,
  total_tokens summing only
  prompt+completion (a record's reported-
  total field excluded), resolved counting
  by truthiness, infra_fail counting by
  exact status, reasoning_dropped_runs
  counting, and missing metric fields
  defaulting to zero. Pinned through
  main() runs with stubbed run_instance:
  mixed records (2.25s half-even to 2.2,
  cost 0.1234567 to 0.123457, reported-
  total 999999 excluded from totals,
  resolved=1 counts, one infra_fail status
  counted, one dropped run counted) and a
  minimal-record run where every metric
  defaults to zero without crashing the
  summary. Bench suites: 352 tests OK
  across six modules (was 351); mock
  oracles OK then 0/2. Dogfood cycle 792
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/793 projects.
- Per-instance exception isolation gains
  pin tests (benchmarks test-only, no
  production change): the official
  runner's run_one wrapper catches
  unexpected run_instance exceptions and
  records an infra_fail with stage
  exception and a key-redacted 1500-char-
  truncated tail so the cohort continues -
  the summary writes only at the end, so
  an uncaught exception would lose every
  record collected so far. This isolation
  wrapper and its exact record shape were
  unpinned while sibling main paths were
  pinned at cycles 722/791/792. Pinned: a
  raising instance records status
  infra_fail with stage exception, trial
  and agent carried through, infra_fail
  summary count 1, the healthy instance
  still resolves, the long exception tail
  is exactly its last 1500 chars, a short
  exception tail shows the env key replaced
  by the redaction marker (proving
  redaction, not truncation, sanitizes),
  and strict mode exits 1 on the resulting
  unresolved cohort. Bench suites: 353
  tests OK across six modules (was 352);
  mock oracles OK then 0/2. Dogfood cycle
  793 recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/794 projects.
- Incremental persistence under interrupt
  gains pin tests (benchmarks test-only,
  no production change): the official
  runner persists the summary after every
  instance, so a KeyboardInterrupt mid-
  cohort loses only the in-flight instance
  - but this ordering guarantee was
  unpinned, and the per-instance isolation
  deliberately does not catch
  BaseException. Pinned: a
  KeyboardInterrupt raised by the second
  instance propagates out of main(), and
  the output file already holds exactly
  the first completed record with matching
  summary counts. Bench suites: 354 tests
  OK across six modules (was 353); mock
  oracles OK then 0/2. Dogfood cycle 794
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/795 projects.
- Parallel interrupt path gains pin tests
  (benchmarks test-only, no production
  change): the sequential interrupt pin
  covers record() persistence before the
  interrupt, but the jobs>1 branch has its
  own KeyboardInterrupt handler (executor
  shutdown with pending futures cancelled
  then re-raise) that was unpinned - a
  slip there could hang the cohort on
  shutdown or lose completed records.
  Pinned: with jobs=2, the fast instance
  completes and is recorded on the main
  thread, the slow worker surfaces
  KeyboardInterrupt through its future,
  the handler cancels pending work and
  re-raises, and the output file already
  holds exactly the completed record with
  matching summary counts. Bench suites:
  355 tests OK across six modules (was
  354); mock oracles OK then 0/2. Dogfood
  cycle 795 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/796 projects.
- Local bench parallel interrupt path
  gains pin tests (benchmarks test-only,
  no production change): the official
  runner parallel interrupt was pinned at
  cycle 795 and both runners persist
  incrementally, but the local runner
  jobs>1 branch (thread pool over tasks,
  record() write per completion,
  KeyboardInterrupt -> shutdown with
  pending futures cancelled -> re-raise)
  was unpinned. Pinned: with jobs=2 the
  fast task completes and is recorded on
  the main thread, the slow worker
  surfaces KeyboardInterrupt through its
  future, the handler cancels pending work
  and re-raises, the output file already
  holds exactly the completed record, and
  the still-running third task never
  appears in results. One fixture
  adjustment during development (the third
  task initially returned instantly on the
  freed worker and completed before the
  interrupt; it now blocks so the interrupt
  lands first, matching the intended
  still-running state). Bench suites: 356
  tests OK across six modules (was 355);
  mock oracles OK then 0/2. Dogfood cycle
  796 recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/797 projects.
- Sequential exception isolation and
  interrupt pins for the local bench
  runner (benchmarks test-only, no
  production change): the per-task wrapper
  catches Exception into a runner-exception
  record with redacted truncated checker
  text and continues the cohort, while
  KeyboardInterrupt (BaseException)
  propagates after completed records
  persist incrementally - the sequential
  counterparts of the cycle-793 official
  isolation and cycle-796 parallel pins
  were unpinned for this runner. Pinned
  through main() runs with a stubbed
  run_task: a raising middle task records
  a failure with the env key redacted from
  its checker text (short-message case
  proving redaction rather than truncation
  sanitizes), the long-message case
  truncates to exactly the last 1500
  chars, healthy tasks before and after
  still record, and a KeyboardInterrupt on
  the second task propagates with exactly
  the first record persisted. One test-
  oracle fix during development (the
  1500-char tail of a long message is
  entirely filler, so the runner-exception
  prefix is truncated away; assertions
  corrected to the exact tail with a
  separate short-message redaction case).
  Bench suites: 357 tests OK across six
  modules (was 356); mock oracles OK then
  0/2. Dogfood cycle 797 recorded as FAIL
  on infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/798 projects.
- Runner-exception record shape and local
  summary aggregation gain pin tests
  (benchmarks test-only, no production
  change): the local runner isolation
  behavior was pinned at cycle 797, but
  not the exact synthetic record shape or
  the summary field arithmetic over a
  mixed cohort. Pinned: the exception
  record equals the exact zeroed dict
  (runner-exception checker text with the
  exception type name, agent_exit None,
  zeroed metrics), and the summary over
  the mixed cohort reports passed 2 of 3,
  pass_rate 0.667 (3dp), mean_seconds 0.0,
  mean_tool_calls 0.7 (1dp rounding of
  2/3), total_tokens 4, and zeroed error/
  cost/dropped totals. Bench suites: 358
  tests OK across six modules (was 357);
  mock oracles OK then 0/2. Dogfood cycle
  798 recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/799 projects.
- Empty-cohort summary and mean rounding
  gain pin tests (benchmarks test-only,
  no production change): build_summary
  over zero results returns integer zeros
  (pass_rate 0, mean_seconds 0 - not
  floats) and the pass@1 line renders 0/0
  with a degenerate 0%-0% interval, while
  mean_seconds rounds half-even at 1dp on
  a mixed cohort - both reachable only
  through main() with an empty task set or
  mixed timings, previously unpinned.
  Pinned: empty task-dir run exits 0 with
  passed/total/pass_rate/means all zero
  (integer zeros), empty results list, and
  the exact 0/0 headline line; a mixed
  cohort with a 2.25s task reports
  mean_seconds 0.8 (round-half-even of
  0.75) and pass_rate 1.0. (Erratum: the
  cycle-799 dogfood record's features text
  contains a stray token from drafting;
  the record is append-only and left as-is
  with this note.) Bench suites: 359 tests
  OK across six modules (was 358); mock
  oracles OK then 0/2. Dogfood cycle 799
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/800 projects.
- Verify-oracles cohort wiring gains pin
  tests (benchmarks test-only, no
  production change): verify_oracle itself
  was pinned at cycle 740, but its
  invocation loop in main (per selected
  task in order, oracle-OK line per pass,
  refusal aborts before any agent run)
  was unpinned at the main level. Pinned:
  a refusal on the second task propagates
  by name after the first oracle check
  ran, with run_task never called; on full
  success both oracle-OK lines print in
  task order before any task runs and the
  cohort then proceeds normally. Bench
  suites: 360 tests OK across six modules
  (was 359); mock oracles OK then 0/2.
  Dogfood cycle 800 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/801 projects.
- Regrade-out write failure gains pin
  tests (benchmarks test-only, no
  production change): the regrade branch
  converts a write_atomic OSError into a
  named SystemExit - the success path is
  pinned but the refusal arm was not, so a
  regression would surface as a raw
  traceback or a silently unwritten publish
  file. Pinned: regrade-out into a missing
  directory refuses by name with the full
  output path in the message, creates
  neither the output file nor its temp
  sibling, and leaves the source results
  file untouched. Bench suites: 361 tests
  OK across six modules (was 360); mock
  oracles OK then 0/2. Dogfood cycle 801
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/802 projects.
- Cohort write-failure propagation gains
  pin tests (benchmarks test-only, no
  production change): unlike the regrade-
  out arm (named SystemExit, cycle 801),
  the cohort path incremental write in
  record() is unwrapped, so an OSError
  from a read-only output directory
  propagates raw out of main() after the
  first task completes; the final summary
  write shares the same unwrapped shape.
  Pinned as current semantics: with the
  output directory chmodded read-only,
  main() raises PermissionError (not
  SystemExit) and no output file appears.
  One test-fixture fix during development
  (an addCleanup chmod raced tearDown
  rmtree and raised FileNotFoundError;
  cleanup now happens in a finally block
  before assertions). Bench suites: 362
  tests OK across six modules (was 361);
  mock oracles OK then 0/2. Dogfood cycle
  802 recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/803 projects.
- Official cohort write-failure propagation
  gains pin tests (benchmarks test-only,
  no production change): the official
  runner record() incremental write is
  likewise unwrapped, so an OSError from a
  read-only output directory propagates raw
  out of main() after the first instance
  completes (the startup mkdir probe passes
  because the directory exists; only the
  write fails) - the official counterpart
  of cycle 802, previously unpinned while
  its named startup refusals were pinned
  at cycle 722. Pinned: with the output
  directory chmodded read-only, main()
  raises PermissionError (not SystemExit)
  and no output file appears, with
  permissions restored in a finally block
  before assertions. Bench suites: 363
  tests OK across six modules (was 362);
  mock oracles OK then 0/2. Dogfood cycle
  803 recorded as FAIL on infrastructure
  again (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/804 projects.
- Config trust layers gain a process-level
  pin test (test-only, no production
  change): the three-layer load composition
  (trusted HOME config, untrusted workspace
  config, trusted env) was pinned in-
  process over load_from at cycle 751 and
  the env mapping at cycle 750, but the
  HOME env wiring through home_dir() into
  Config::load in the real binary was
  unpinned - a wiring slip (wrong home
  path, skipped layer) would silently
  apply repo-supplied settings. Pinned by
  spawning doctor with a temp HOME and
  workspace: the workspace model applies
  over the home model, the home endpoint
  survives while the workspace endpoint
  redirect is refused, and the workspace
  shell grant does not appear in doctor
  output. Result: clean — all pins agreed
  on first run in both feature sets. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-803
  precedent). Suites: 771 default / 808
  http green (incl. 1 new process test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 804 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/805 projects.
- Env and flag precedence gains a process-
  level pin test (test-only, no production
  change): Config::load layers home then
  workspace then env, then main applies CLI
  flags on top - each layer was pinned in-
  process (cycles 750 env mapping, 751
  load_from composition, 777 flag
  application), but the assembled precedence
  chain through the real binary (env beats
  workspace and home, flag beats env, empty
  HOME treated as absent) was unpinned.
  Pinned by spawning doctor with temp
  HOME/workspace configs: env model wins
  over both files, the model flag wins over
  env, and empty HOME skips the home layer
  cleanly with the workspace model applying.
  Result: clean — all pins agreed on first
  run in both feature sets. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-804
  precedent). Suites: 772 default / 809
  http green (incl. 1 new process test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 805 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/806 projects.
- Doctor verify/lessons trust labels gain
  process-level pin tests (test-only, no
  production change): doctor renders gate-
  consent state (trusted, shell allowed,
  needs shell consent for verify;
  trusted/untrusted for lessons) from
  layered config, pinned in-process at
  cycles 689/750/751/777, but the assembled
  labels through the real binary
  (workspace values untrusted, env values
  trusted, flag promotion, shell-consent
  wording) were unpinned. Pinned by
  spawning doctor with temp HOME/workspace
  configs and env/flag overrides: workspace
  verify renders needs-shell-consent and
  workspace lessons renders missing-
  untrusted; env verify and lessons render
  trusted; the verify flag promotes over
  the workspace value to trusted; the
  allow-shell env flips the untrusted
  verify label to shell allowed. Result:
  clean — all pins agreed on first run in
  both feature sets. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-805 precedent).
  Suites: 773 default / 810 http green
  (incl. 1 new process test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 806
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/807 projects.
- Doctor presence-only suffixes gain
  process-level pin tests (test-only, no
  production change): the suffix segments
  (config-file notes for silently-ignored
  config files, NOTES.md resume state with
  unchecked count and next item, session-
  store entry count, undo-journal depth)
  were pinned in-process at cycles
  664/689/762, but the assembled doctor
  line through the real binary was
  unpinned. Pinned by spawning doctor in a
  workspace with a seeded session pair, one
  undo frame and an unchecked NOTES item:
  the line carries the unchecked count with
  next item, the exact session count, and
  the undo depth, with no config_files
  segment when configs are absent or valid;
  a second spawn with an invalid-UTF-8
  workspace config names it in the
  config_files segment. Result: clean —
  all pins agreed on first run in both
  feature sets. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-806 precedent).
  Suites: 774 default / 811 http green
  (incl. 1 new process test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 807
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/808 projects.
- Blocked-state and usage doctor suffixes
  gain process-level pin tests (test-only,
  no production change): the presence-only
  suffix segments were pinned in-process
  at cycles 664/689/762/807, but the
  blocked renderings through the real
  binary (non-regular session store renders
  sessions=blocked instead of a misleading
  zero, a directory in place of the undo
  journal renders the blocked undo segment,
  invalid-UTF-8 HOME config named in
  config_files) and the REPL usage suffix
  after a completed turn were unpinned at
  the process level. Pinned by spawning
  doctor in a workspace with a FIFO session
  store, a directory undo journal and an
  invalid-UTF-8 home config (all three
  named segments present), and by driving
  one mock REPL turn then /doctor
  (usage=1 turn(s) appears). Result: clean
  — all pins agreed on first run in both
  feature sets. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-807 precedent).
  Suites: 776 default / 813 http green
  (incl. 2 new process tests in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 808
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/809 projects.
- Capped and oversize doctor segments gain
  process-level pin tests (test-only, no
  production change): the sessions capped
  suffix with its plus marker (a segment
  over the 16MiB counting cap followed by
  more data, where a final over-cap segment
  ending the file correctly does NOT cap
  per count_capped semantics pinned at
  cycle 754) and the config_files truncated-
  at-256KiB note for an oversize workspace
  config were pinned in-process at cycles
  664/696/752 but not through the assembled
  doctor line in the real binary. Pinned by
  spawning doctor with a sparse over-cap
  session store (segment plus following
  line) and a 300KiB comment-only workspace
  config: the capped sessions segment
  renders with the plus marker and the
  first-16MiB disclosure, and the oversize
  config is named truncated at 256KiB.
  Result: clean — all pins agreed on first
  run in both feature sets. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-808
  precedent). Suites: 777 default / 814
  http green (incl. 1 new process test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 809 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/810 projects.
- Comparison output write failures gain
  pin tests (benchmarks test-only, no
  production change): both output writes
  in main share one named refusal and the
  markdown is written BEFORE the JSON
  sidecar, so a second-write failure leaves
  a fresh markdown beside an absent or
  stale sidecar (partial publish). The
  success rendering is pinned byte-exact
  at cycle 719; the failure arms were
  unpinned. Pinned: a read-only results
  directory refuses by name creating
  nothing (restored writable in a finally
  block); a first-write failure creates
  neither output; a second-write failure
  (mocked write failing on the sidecar
  call) leaves the new markdown in place
  with no sidecar written, and the refusal
  names the outputs directory. Bench
  suites: 366 tests OK across six modules
  (was 363); mock oracles OK then 0/2.
  Dogfood cycle 810 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/811 projects.
- Official cohort write-failure propagation
  gains pin tests (benchmarks test-only,
  no production change): record()
  incremental write_atomic in the official
  runner is unwrapped like the local
  runner (cycle 802), so an OSError from a
  read-only output directory propagates raw
  out of main() after the first instance
  completes (the startup mkdir probe passes
  because the directory exists; only the
  write fails). This official counterpart
  was unpinned while its named startup
  refusals were pinned at cycle 722.
  Pinned: with the output directory
  chmodded read-only, main() raises
  PermissionError (not SystemExit) and no
  output file appears, with permissions
  restored in a finally block before
  assertions. Bench suites: 367 tests OK
  across six modules (was 366); mock
  oracles OK then 0/2. Dogfood cycle 811
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/812 projects.
- Final summary write failures gain pin
  tests for both runners (benchmarks
  test-only, no production change): after
  the cohort loop, both mains write the
  summary once more through the same
  unwrapped atomic write - a failure there
  propagates raw, but every record was
  already persisted incrementally by
  earlier writes, so the cohort data
  survives. The final-write arm was
  unpinned in both runners (record-time
  failures pinned at cycles 802/803).
  Pinned with a counting write mock that
  fails exactly on the last call: local
  runner (3 tasks + final) and official
  runner (2 instances + final) both
  propagate the OSError, and the output
  file still holds every completed record
  from the incremental writes. Bench
  suites: 369 tests OK across six modules
  (was 367); mock oracles OK then 0/2.
  Dogfood cycle 812 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/813 projects.
- Merge output write failures gain pin
  tests (benchmarks test-only, no
  production change): merge main wraps
  output-directory creation in a named
  refusal (rc 1, stderr) but the atomic
  publish itself is unwrapped, so a read-
  only output directory surfaces a raw
  PermissionError instead of a named
  refusal - an asymmetry with the
  comparison publisher (named) and the
  cohort writers (raw, cycles 802/803/812).
  Pinned: uncreatable output parent (a file
  in the path) refuses by name with rc 1
  and nothing merged; read-only output dir
  propagates PermissionError raw and leaves
  the prior destination bytes untouched
  (temp+rename never landed). Bench
  suites: 371 tests OK across six modules
  (was 369); mock oracles OK then 0/2.
  Dogfood cycle 813 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/814 projects.
- Recorder main write failures gain pin
  tests (benchmarks test-only, no
  production change): write_named itself
  was pinned at cycle 759, but its wiring
  through main() --add flow was unpinned -
  JSON-store write failure refuses by name
  before anything lands, markdown write
  failure after a successful JSON append
  leaves the new record persisted with the
  markdown stale (partial publish, JSON
  first), and bare regeneration failure
  leaves the store byte-untouched. Pinned:
  unwritable JSON path refuses naming the
  path and creates neither file; unwritable
  markdown path after a successful append
  refuses naming the markdown path while
  the JSON store already holds both
  records and no markdown appears; bare run
  with unwritable markdown refuses by name
  with store bytes unchanged. Bench
  suites: 372 tests OK across six modules
  (was 371); mock oracles OK then 0/2.
  Dogfood cycle 814 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/815 projects.
- Unknown-provider one-shot surface gains
  a process-level pin test (test-only, no
  production change): the factory error
  provider path was pinned in-process at
  cycles 97/768 (selection, message
  spelling) and the agent provider-error
  summary composition in-process, but the
  assembled flag-to-factory-to-loop-to-
  render chain through the real binary was
  unpinned - a wiring slip (wrong provider
  name in the summary, nonzero exit on
  handled errors) would only surface for
  real invocations. Pinned by spawning
  with an unknown provider: exit 0
  (one-shot always succeeds - the error is
  the turn result), stdout carries the
  Provider error (error / <model>) summary
  naming the unknown provider verbatim
  plus the perf line. Result: clean — all
  pins agreed on first run in both feature
  sets. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-801/802-814 precedent). Suites: 778
  default / 815 http green (incl. 1 new
  process test in both), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 815 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net lands
  on suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/816 projects.
- Interactive unknown-provider and
  keyless-http fallback gain process-level
  pin tests (test-only, no production
  change): the factory error path was
  pinned one-shot at cycle 815 and in-
  process at cycles 97/768, but the REPL
  loop continuation after provider errors
  (each turn surfaces the error summary and
  the session keeps accepting prompts until
  /exit) and the keyless-http-to-mock
  factory fallback through the real binary
  (no key in env, http provider completes
  offline as mock with no provider error)
  were unpinned. Pinned by spawning the
  binary: two bogus-provider turns each
  render the provider error summary naming
  the unknown provider, then /exit ends
  cleanly at exit 0; and a keyless http
  one-shot renders the prompt and perf
  line with no provider error. Result:
  clean — all pins agreed on first run in
  both feature sets. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-815 precedent).
  Suites: 780 default / 817 http green
  (incl. 2 new process tests in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 816
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/817 projects.
- Interactive EOF semantics gain process-
  level pin tests (test-only, no production
  change): the REPL loop EOF paths were
  pinned in-process through run_session_io
  at cycles 745-748, but the stdin-lock EOF
  wiring through the real binary was
  unpinned - immediate EOF, a mid-line EOF
  after a completed turn without /exit, and
  the splash-only first screen. Pinned by
  spawning the binary with piped stdin:
  empty stdin exits 0 after the splash with
  no turn rendered and no perf line; one
  mock turn followed by EOF (no /exit)
  renders the turn and still exits 0.
  Result: clean — all pins agreed on first
  run in both feature sets. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-816
  precedent). Suites: 781 default / 818
  http green (incl. 1 new process test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 817 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/818 projects.
- Interactive oversized-line discard gains
  a process-level pin test (test-only, no
  production change): the bounded line
  reader discards over-16MiB pastes whole
  without materializing them, pinned in-
  process at cycles 691/745 through
  run_session_io, but the stdin-lock wiring
  through the real binary (an over-cap line
  followed by /exit still ends the session
  cleanly with no turn rendered) was
  unpinned. Pinned by spawning the binary
  with a 16MiB+10 byte stdin line followed
  by /exit: exit 0, splash present, no perf
  line, no draft turn rendered. Result:
  clean — all pins agreed on first run in
  both feature sets. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-817 precedent).
  Suites: 782 default / 819 http green
  (incl. 1 new process test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 818
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/819 projects.
- REPL line-edge semantics gain process-
  level pin tests (test-only, no production
  change): the bounded reader discard arms
  were pinned in-process at cycles
  691/745/818, but the remaining LineRead
  arms through the real binary were
  unpinned - invalid UTF-8 ends the session
  immediately (the fallthrough arm breaks
  the loop and later valid lines are never
  processed), an over-cap line prints the
  discard notice naming the byte limit and
  resyncs to the next line which still runs
  a turn, and CRLF-terminated lines run a
  normal turn. Pinned by spawning the
  binary with piped stdin in all three
  shapes. Result: clean — all pins agreed
  on first run in both feature sets. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-818
  precedent). Suites: 783 default / 820
  http green (incl. 1 new process test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 819 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/820 projects.
- REPL alias and blank-line handling gain
  process-level pin tests (test-only, no
  production change): slash-delete dispatch
  was pinned in-process at cycles 745/661
  (exit spellings, case-insensitivity,
  suggestion), but the stdin-lock wiring
  through the real binary for the alias
  spellings and blank-line skip was
  unpinned. Pinned by spawning the binary
  with piped stdin: blank and whitespace-
  only lines are skipped without a turn
  (no perf line, no draft), /quit after one
  turn exits 0 with exactly one rendered
  turn, bare /q exits 0 with no turn, and
  uppercase /EXIT is accepted case-
  insensitively after a turn. Result:
  clean — all pins agreed on first run in
  both feature sets. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-819 precedent).
  Suites: 784 default / 821 http green
  (incl. 1 new process test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 820
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/821 projects.
- Unknown-slash handling gains process-
  level pin tests (test-only, no production
  change): suggestion dispatch was pinned
  in-process at cycles 661/745/748, but the
  stdin-lock wiring through the real binary
  for the unknown-command arms was
  unpinned. Pinned by spawning the binary
  with piped stdin: a near-miss spelling
  renders the suggestion naming the
  intended command, a distant spelling
  renders the bare unknown-command message
  with no suggestion, a known command with
  trailing words is refused by name, and
  the help command prints the command list
  - all without running a turn. Result:
  clean — all pins agreed on first run in
  both feature sets. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-820 precedent).
  Suites: 785 default / 822 http green
  (incl. 1 new process test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 821
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/822 projects.
- REPL info-command arms gain process-
  level pin tests (test-only, no production
  change): model/theme/clear/undo dispatch
  was pinned in-process at cycles 743-748,
  but the stdin-lock wiring through the
  real binary was unpinned. Pinned by
  spawning the binary with piped stdin:
  the model command renders the provider
  and model line, the theme command prints
  the palette header, clear reports the
  honest cleared message, and undo on a
  fresh session reports nothing to undo -
  all without running a turn. Result:
  clean — all pins agreed on first run in
  both feature sets. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-821 precedent).
  Suites: 786 default / 823 http green
  (incl. 1 new process test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 822
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/823 projects.
- Remaining REPL info arms gain process-
  level pin tests (test-only, no production
  change): tools syntax generation, usage
  accumulation and interactive traces
  export were pinned in-process at cycles
  743-748/386, but the stdin-lock wiring
  through the real binary was unpinned
  (the traces subcommand pin at cycle 782
  covers only the flag path). Pinned by
  spawning the binary with piped stdin:
  the tools command prints the generated
  syntax line, usage on a fresh session
  reports zero turns, and traces in a
  resumed session exports the stored turn
  lines verbatim (including the stored
  draft text) without running a new turn.
  One test-oracle correction during
  development (the export legitimately
  contains the stored draft text). Result:
  green on rerun in both feature sets.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-822
  precedent). Suites: 787 default / 824
  http green (incl. 1 new process test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 823 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/824 projects.
- MCP malformed-input arms gain process-
  level pin tests plus a test-harness
  isolation fix (test-only, no production
  change): non-JSON, invalid-UTF8 and over-
  cap lines earning the parse-error
  response with resync were pinned in-
  process at cycles 690/779, but the stdin
  wiring through the real serve binary was
  unpinned. The new test exposed a real
  harness bug: the serve runner used a
  pid-only temp dir shared by parallel
  test threads in one process, so
  concurrent spawns collided (the default-
  features run failed once; http passed by
  luck); fixed with a per-call atomic
  sequence suffix. Pinned: each malformed
  shape earns exactly one parse-error line
  and the following valid ping is still
  answered. Result: green on rerun in both
  feature sets. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-823 precedent).
  Suites: 788 default / 825 http green
  (incl. 1 new process test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 824
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/825 projects.
- MCP dispatch arms gain process-level pin
  tests (test-only, no production change):
  tools/call execution, unknown-method,
  batch-payload and unknown-tool errors
  were pinned in-process at cycles
  692/779, but the stdio wiring through
  the real serve binary was unpinned for
  these arms (happy-path session pinned at
  cycle 781, parse arms at 824). Pinned by
  spawning the binary: a call for the list
  tool returns a result against the spawn
  workspace, an unknown method earns the
  method-not-found code, a batch payload
  earns the invalid-request code, and an
  unknown tool earns the invalid-params
  code naming the tool. Result: clean —
  all pins agreed on first run in both
  feature sets. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-824 precedent).
  Suites: 789 default / 826 http green
  (incl. 1 new process test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 825
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/826 projects.
- MCP cursor and call-argument arms gain
  process-level pin tests (test-only, no
  production change): the list cursor
  refusal and call argument extraction
  were pinned in-process at cycles
  692/779, but the stdio wiring through
  the real serve binary was unpinned.
  Pinned by spawning the binary: the list
  method with a cursor earns the invalid-
  params code naming the non-paginating
  refusal, and a call with explicit path
  arguments returns a result against the
  spawn workspace. Result: clean — all
  pins agreed on first run in both feature
  sets. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-825 precedent). Suites: 790 default
  / 827 http green (incl. 1 new process
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 826 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/827 projects.
- MCP approval gating gains a process-level
  pin test (test-only, no production
  change): write/append/edit/shell denials
  without operator config were pinned in-
  process at cycle 692, but the stdio
  wiring through the real serve binary was
  unpinned. Pinned by spawning the binary:
  a write call is denied naming the
  approval gate and creates no file in the
  spawn workspace (filesystem side effect
  asserted), and a shell call is denied
  naming its gate. Result: clean — all
  pins agreed on first run in both feature
  sets. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-826 precedent). Suites: 791 default
  / 828 http green (incl. 1 new process
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 827 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/828 projects.
- Undo-journal base64 decoder gains a
  differential fuzz net (test-only, no
  production change): the snapshot decoder
  had zero direct test references (only a
  few shapes through journal replay),
  leaving its lenient edge semantics
  unpinned - lengths congruent 1 mod 4
  refused, equals only as trailing padding
  per chunk, unpadded tails, all-pad
  chunks emitting a zero byte. Pinned
  against an independent oracle over hand
  cases, six thousand seeded mutations and
  encode/decode round-trips for lengths
  zero through sixty-four: clean
  agreement. One unused-variable warning
  in the new test fixed before landing.
  Result: green. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-827 precedent).
  Suites: 792 default / 829 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Two transient
  billing-test flakes in the first http
  run, targeted and full reruns green,
  disclosed. Dogfood cycle 828 recorded
  as FAIL on infrastructure again
  (expired key, 401 before any tool
  call): net lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/829 projects.
- Embedded error-status reader gains
  direct pin tests (test-only, no
  production change): the reader had zero
  direct test references (exercised only
  through stub-server billing nets),
  leaving its precedence and range edges
  unpinned. Pinned over nineteen hand
  cases: top-level error wins over
  choices-level (a codeless top-level
  error yields nothing even when a choices
  error carries a code), numeric codes
  must fit the status range (65535 ok,
  65536 and 70000 refused), string codes
  parse as the status type (leading zeros
  ok), negatives/floats/bools/garbage
  refused, null error and empty choices
  refused. Result: clean — all pins agreed
  on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-828 precedent).
  Suites: 792 default / 830 http green
  (incl. 1 new http-gated test), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 829
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/830 projects.
- Cost reader gains direct pin tests
  (test-only, no production change): the
  reader guards perf-line totals against
  non-finite poisoning yet had zero direct
  test references. Pinned: plain numbers
  and trimmed numeric strings count;
  NaN/inf/overflow strings, negatives,
  nulls, bools, arrays, objects and
  garbage all read as zero; an overflowing
  bare JSON number is rejected by the
  parser before the reader ever sees it
  (boundary pinned). One test-oracle
  correction during development (the
  overflow-parse assumption). Result:
  green on rerun. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-829 precedent).
  Suites: 792 default / 831 http green
  (incl. 1 new http-gated test), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 830
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/831 projects.
- Reasoning-token reader gains direct pin
  tests (test-only, no production change):
  the reader had no direct tests while its
  cached-tokens sibling did, leaving the
  spelling precedence unpinned. Pinned:
  completion-details wins over output-
  details wins over top-level; an unusable
  higher-precedence value (fractional
  float) falls through to the next spelling;
  string and integral-float encodings
  count; missing/null/non-object shapes
  read as zero. Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-830 precedent).
  Suites: 792 default / 832 http green
  (incl. 1 new http-gated test), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 831
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/832 projects.
- Session quote locator gains direct pin
  tests (test-only, no production change):
  the depth-aware locator behind the
  session decoder had no direct tests,
  only decoder-level coverage. Pinned the
  returned byte index over hand cases:
  depth-one keys, nested keys skipped,
  key-as-value skipped (falls through to
  the real key), escaped quotes,
  whitespace around the colon, non-string
  values refused immediately, braceless
  input refused, case sensitivity, and
  unterminated values still returning the
  opening-quote index (decoding fails
  downstream). Two test-oracle corrections
  during development (first-occurrence-is-
  the-key and unterminated-value
  semantics). Result: green on rerun.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-831
  precedent). Suites: 793 default / 833
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 832 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/833 projects.
- MCP value-end scanner gains direct pin
  tests (test-only, no production change):
  the scanner had no direct tests (only
  composed coverage through the top-level
  value range helper), leaving its
  exclusive-end contract unpinned. Pinned
  over fourteen hand cases: scalars end at
  a depth-zero comma or closer, strings
  end after their closing quote (escapes
  and brace-containing strings handled),
  compounds end at the following comma,
  mismatched closers end immediately,
  unterminated values run to end of line,
  and a start at end-of-line returns the
  length. Result: clean — all pins agreed
  on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-832 precedent).
  Suites: 794 default / 834 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 833
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/834 projects.
- Regex-shape heuristic gains direct pin
  tests (test-only, no production change):
  the heuristic gating the empty-grep hint
  had no direct tests. Pinned as a plain
  nine-token substring scan: alternation,
  dot-star, digit/word/space classes, word
  boundary, escaped dot, inline-flag
  opener and anchors count anywhere
  including mid-string; a lone dot, star,
  backslash, paren, question mark,
  brackets or quantifier braces do not;
  the empty needle is false. Result:
  clean — all pins agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-833
  precedent). Suites: 795 default / 835
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 834 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/835 projects.
- Case-insensitive occurrence mapping
  gains Unicode pin tests (test-only, no
  production change): the mapper and its
  lowered-width helper had no direct
  tests (only composed grep coverage),
  leaving widened-lowercase mappings
  unpinned. Pinned: byte offsets inside a
  widened char (dotted capital I
  lowercases to two chars) map back to
  that char; the final-sigma context rule
  means a double-sigma needle misses a
  double-sigma haystack while a lone
  sigma before a letter matches; final
  sigma never matches sigma; empty needle
  finds offset zero at the mapper level
  (grep refuses it upstream). One test-
  oracle correction during development
  (final-sigma rule). Result: green on
  rerun. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-834 precedent). Suites: 796 default
  / 836 http green (incl. 1 new lib test
  in both), zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 835 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/836 projects.
- Edit-error elision and similar-lines
  message gain direct pin tests (test-only,
  no production change): the elision clip
  and the not-found message had no direct
  tests (only composed edit coverage).
  Pinned: char-counted elision with
  quantified remainder (Unicode-safe),
  token threshold of three chars, case-
  insensitive deduped scoring, score-
  descending then line-ascending ranking,
  three-line cap, section omitted when no
  token qualifies, and header elision at
  two hundred chars. Result: clean — all
  pins agreed on first run. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-835
  precedent). Suites: 797 default / 837
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 836 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/837 projects.
- Transcript brief and first-token helpers
  gain direct pin tests (test-only, no
  production change): both helpers had no
  direct tests. Pinned: brief key priority
  path over pattern over command with
  eighty-char truncation (quantified
  marker), empty brief when none of the
  three keys is present, and first-token
  trimming with surrounding quote/backtick
  stripping (interior quotes preserved,
  empty input empty). Result: clean — all
  pins agreed on first run. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-836
  precedent). Suites: 798 default / 838
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 837 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/838 projects.
- Retrieval prefetch no longer panics on
  multibyte-led tokens (production fix):
  the occurrence counter and the
  definition-bonus closures advanced their
  scan offset by one byte after a match;
  for a token starting with a multibyte
  char (salient tokens split on Unicode
  alphanumeric, so accented identifiers
  qualify) the next slice landed mid-char
  and panicked the agent mid-turn.
  Reproduced RED through the composed
  retrieval path (mid-char byte index),
  then advanced all three sites by one
  full char instead of one byte. ASCII
  behavior unchanged (one char is one
  byte). Kept as a verified fix. Suites:
  799 default / 839 http green (incl. 1
  new regression test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 838
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  fix lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/839 projects.
- Byte-advance slice audit follow-up to
  the retrieval panic fix (production
  hardening, behavior-identical): sweeping
  every find-loop advance in src/ found
  the two decisive-marker scanners still
  advancing one byte past rejected
  matches - safe only because their
  tokens are a fixed ASCII list, fragile
  by construction. Both now advance one
  full char like the retrieval sites (the
  tools occurrence loops already did;
  test oracles are char-indexed). Pinned
  with multibyte-prefix rejected-match
  cases (char-accurate positions after
  skips); the decisive differential net
  stays green. Kept as verified hardening.
  Suites: 800 default / 840 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 839
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  hardening lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/840 projects.
- Byte-offset slice audit completes with
  pins (test-only, no production change):
  following the retrieval panic class,
  every manual slice and find-loop advance
  in src/ was audited. Verdicts: tools
  word/occurrence loops already char-
  advance; direct-grammar fixed offsets
  are guarded by ASCII prefixes so offsets
  land on boundaries; the case-insensitive
  extractor maps lowered offsets per char
  with a sentinel. No live hazards found.
  Pinned the remaining composed surfaces:
  the word matcher with multibyte
  rejected-then-accepted occurrences in
  both case modes, and the extractor's
  widened-lowercase offset mapping
  including end-of-string. Result: clean
  — all pins agreed on first run. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-839
  precedent). Suites: 802 default / 842
  http green (incl. 2 new lib tests), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 840
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  audit pins land on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/841 projects.
- Undo snapshot capture gains direct pin
  tests (test-only, no production change):
  capture and frame serialization had only
  composed undo coverage. Pinned: missing
  files record an absence marker; regular
  files up to the one-megabyte bound
  record their bytes; oversized or non-
  regular targets record nothing at all
  (undo cannot restore them - asymmetry
  now explicit); first snapshot of a
  normalized path wins even across ./
  spellings and later edits; jail escapes
  and empty paths skipped. Frame lines
  pinned byte-exact including JSON
  escaping of paths. Result: clean — all
  pins agreed on first run. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-840
  precedent). Suites: 803 default / 843
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 841 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/842 projects.
- Undo journal line appender gains direct
  pin tests (test-only, no production
  change): torn-tail repair and blocked
  refusal had only composed coverage.
  Pinned: fresh append creates the
  journal, clean tail gains no blank line,
  torn tail gains exactly one repair
  newline, empty file takes just the line,
  and a symlinked journal target stays
  byte-identical. Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-841 precedent).
  Suites: 804 default / 844 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 842
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/843 projects.
- Recent-reads survivor helpers gain
  direct pin tests (test-only, no
  production change): detection and
  replacement had only composed compaction
  coverage. Pinned: detection needs the
  system role plus the marker prefix (a
  user message quoting the marker does not
  count), replacement removes every prior
  survivor however stacked, preserves all
  other messages in order, and appends the
  fresh block last (never stacks). Result:
  clean — all pins agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-842
  precedent). Suites: 805 default / 845
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 843 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/844 projects.
- Recent-reads survivor block builder
  gains edge pin tests (test-only, no
  production change): per-file dedupe and
  headers were covered by one composed
  test; the five-slot cap, skip rules and
  bare-header fallback were not. Pinned:
  empty input and ERROR-only results yield
  no block, bodies at exactly the minimum
  length are skipped (strictly-greater
  rule), other tools never qualify, seven
  mapped files keep the newest five in
  chronological order, unmapped duplicate
  results dedupe by content under a bare
  header, and oversized bodies are
  head/tail clipped inside the block.
  Result: clean — all pins agreed on first
  run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-843 precedent). Suites: 806 default
  / 846 http green (incl. 1 new lib test
  in both), zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 844 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/845 projects.
- Undo journal compaction gains direct
  pin tests (test-only, no production
  change): only the composed over-cap
  rewrite was covered. Pinned: missing
  journal compacts to an empty published
  file, garbage-only content drops to
  empty (incomplete frames never survive
  a rewrite), valid frames survive
  byte-identically while junk lines
  between them vanish, and a symlinked
  workspace dir blocks compaction leaving
  the target bytes untouched. Result:
  clean — all pins agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-844
  precedent). Suites: 807 default / 847
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 845 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/846 projects.
- Undo journal loader gains direct pin
  tests (test-only, no production change):
  replay rules had composed differential
  coverage; here the specific state
  machine is pinned - pop lines discard
  pending plus the last committed frame
  (no-op when empty), a bad base64 payload
  or a missing exists spelling poisons
  (clears) only the pending frame,
  unterminated trailing frames are
  dropped, exists:false records an absence
  marker, and the twenty-frame cap drops
  the oldest. One compile fix during
  development (ambiguous empty-vector
  assertions). Result: green on rerun.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-845
  precedent). Suites: 808 default / 848
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 846 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/847 projects.
- Undo restore writer gains direct pin
  tests (test-only, no production change):
  the byte-exact restore path had only
  composed undo coverage. Pinned: all byte
  values round-trip exactly (no lossy text
  conversion on the undo path), missing
  parents are created, overwrite truncates
  wholly, empty payload creates an empty
  file, and jail escapes are refused
  without touching the outside path.
  Result: clean — all pins agreed on first
  run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-846 precedent). Suites: 809 default
  / 849 http green (incl. 1 new lib test
  in both), zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 847 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/848 projects.
- Undo skipped-restore reporting gains
  sabotage pin tests (test-only, no
  production change): the read-only-target
  skip was already pinned; here both
  directory-target shapes are pinned - a
  byte restore landing on a directory
  reports skipped, a creation-removal
  landing on a directory reports skipped,
  the frame is popped either way, and both
  pops persist in the journal. Development
  caught a real test-infra hazard: the new
  test initially reused the existing
  skipped-restore test temp dir name, so
  parallel runs collided intermittently
  (one failure); renamed to a unique dir
  and verified stable over repeated
  parallel runs. Result: green. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-847
  precedent). Suites: 810 default / 850
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 848 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/849 projects.
- Test temp-dir collisions fixed (test-
  only renames, no production change):
  following the cycle-848 collision, a
  scan of every pid-only temp dir name in
  the suites found five pairs of distinct
  tests sharing one directory - append
  (tools append vs session-store torn-
  tail), docdisp (two doctor display
  tests), greplink (two grep symlink
  tests), listshallow (agent vs tools
  shallow-list), shellcwd (two shell-cwd
  tests). All run in one lib test binary
  under parallel threads, so each pair
  could corrupt the other intermittently.
  Second site of each pair renamed
  uniquely; affected tests verified
  repeatedly green under parallel runs.
  Suites: 810 default / 850 http green
  (counts unchanged, renames only), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 849
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  fix lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/850 projects.
- Temp-dir uniqueness guard test added
  (test-only, no production change): after
  the collision fixes, a guard scans every
  format ab- literal across src/ and
  tests/ sources and fails if any pid-only
  temp-dir name repeats - two tests in one
  binary share a pid, so a reused name is
  a latent parallel-corruption hazard.
  The audit also confirmed the remaining
  shared-looking names are safe (a shared
  subdir name under unique per-test bases;
  sequence/pointer-suffixed names unique
  by construction; integration workspace
  tags all distinct). Result: clean — the
  guard passes on the current tree. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-849
  precedent). Suites: 811 default / 851
  http green (incl. 1 new integration test
  in both), zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 850 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): guard lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/851 projects.
- Temp-dir uniqueness guard extended to
  tag-helper call sites (test-only, no
  production change): the guard scanned
  only format literals, missing the tag-
  parameterized helpers (in the codebase,
  agent-loop and CLI integration suites)
  whose pid-suffixed dirs collide
  identically when a tag repeats within a
  file. The guard now also collects those
  literal call-site tags per file (file-
  scoped keys, so same-named helpers in
  different binaries stay legal). Audit
  confirmed all current tags distinct.
  Result: clean — extended guard passes on
  the current tree. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-850 precedent).
  Suites: 811 default / 851 http green
  (guard extended, counts unchanged), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 851
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  guard extension lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/852 projects.
- Undo journal blocked predicate gains
  matrix pin tests (test-only, no
  production change): only the symlinked-
  file append case was pinned. Pinned:
  missing and readable-regular journals
  are open; a directory journal, an
  unreadable regular journal, a symlinked
  journal file, and a symlinked workspace
  state directory are all blocked, load
  empty, and append nothing. Result:
  clean — all pins agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-851
  precedent). Suites: 812 default / 852
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 852 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/853 projects.
- Undo journal tail-window loading gains
  a direct pin test (test-only, no
  production change): past the sixteen-
  megabyte cap the loader seeks into the
  tail and skips the first partial line -
  only exercised composed through the
  over-cap compaction test. Pinned with a
  seventeen-megabyte journal (complete old
  frame, filler, complete new frame): only
  the newest frame loads, the pre-window
  frame never resurrects, and the partial
  first line is skipped cleanly. Result:
  clean — all pins agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-852
  precedent). Suites: 813 default / 853
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 853 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/854 projects.
- Billing fail-fast classifier gains
  direct pin tests (test-only, no
  production change): the classifier had
  no direct tests (only stub-server
  billing nets end to end). Pinned: all
  six billing/spend/quota string codes
  count, the insufficient-quota type
  counts, the choices-level error is
  consulted when the top level does not
  match, numeric codes and case variants
  do not count, and malformed/empty bodies
  are false. Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-853 precedent).
  Suites: 814 default / 854 http green
  (incl. 1 new http-gated test), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Two transient
  billing-test flakes in the first http
  runs, targeted and full reruns green,
  disclosed. Dogfood cycle 854 recorded
  as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/855 projects.
- Session blocked predicates gain direct
  pin tests (test-only, no production
  change): the symlink/non-regular guards
  behind every store operation had only
  composed matrix coverage. Pinned: missing
  components are neither symlinks nor non-
  regular; symlink-metadata semantics
  (dangling links count as symlinks and
  non-regular); the blocked check walks
  file, parent, and grandparent so a link
  at any level blocks; refusal errors
  carry exact kinds and messages. Result:
  clean — all pins agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-854
  precedent). Suites: 813 default / 855
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 855 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/856 projects.
- Pre-open regular-file gate gains direct
  pin tests (test-only, no production
  change): the gate behind every text read
  had only composed coverage. Pinned:
  regular files open and read; missing
  paths surface as Io; directories refuse
  by name; FIFOs refuse by metadata before
  any open that could block; symlinks
  refuse even when the target is a regular
  file. Result: clean — all pins agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-855 precedent). Suites: 814 default
  / 856 http green (incl. 1 new lib test
  in both), zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 856 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/857 projects.
- Shared workspace walker gains direct
  pin tests (test-only, no production
  change): the walker behind list and
  retrieval had only composed coverage.
  Pinned: prune-name accounting (target
  and .git counted and skipped),
  symlinked dirs listed but never
  descended, depth-cap semantics (one is
  root level only, two reaches one subdir
  level), exact-cap honesty (a pruned-
  only remainder is not truncation; a real
  remainder is), and missing-workspace
  accounting (one unreadable dir, empty
  result). Result: clean — all pins agreed
  on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-856 precedent).
  Suites: 815 default / 857 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 857
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/858 projects.
- Binary-content refusal message gains
  direct pin tests (test-only, no
  production change): the shared refusal
  had only composed coverage through read
  paths. Pinned byte-exact: the Denied
  error names the path, states the NUL
  finding, and gives the shell-inspection
  remedy. Result: clean — all pins agreed
  on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-857 precedent).
  Suites: 816 default / 858 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 858
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/859 projects.
- Entry metadata accessors gain direct
  pin tests (test-only, no production
  change): ctime/btime/link-count/inode
  helpers behind stat and list filters
  had only composed coverage. Pinned:
  exact unix field mapping (ctime pair
  with sub-second bound, nlink, ino),
  birth-time consistency with std
  created(), and the missing-path
  fallbacks filters rely on (link count
  zero, inode u64::MAX sentinel). Result:
  clean — all pins agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-858
  precedent). Suites: 817 default / 859
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 859 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/860 projects.
- Owner/device entry accessors gain
  direct pin tests (test-only, no
  production change): uid/gid/dev helpers
  behind the user/group filters had only
  composed coverage. Pinned: exact unix
  field mapping against MetadataExt,
  symlink own-identity semantics (the
  link inode differs from its target),
  and the u64::MAX missing-path sentinel
  shared by all three. Result: clean —
  all pins agreed on first run. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-859
  precedent). Suites: 818 default / 860
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 860 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/861 projects.
- Entry predicates gain direct pin tests
  (test-only, no production change):
  emptiness and mode-bit/symlink
  predicates behind the list filters had
  only composed coverage. Pinned:
  emptiness never follows symlinks (a link
  to an empty file is not empty), mode
  bits use the any-of-bits sense per
  class (owner-x alone is executable-
  only), missing paths are false
  everywhere, and dangling symlinks still
  count as symlinks. Result: clean — all
  pins agreed on first run. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-860
  precedent). Suites: 819 default / 861
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 861 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/862 projects.
- Entry mode accessor gains direct pin
  tests (test-only, no production change):
  the low-twelve-bit mode mask behind mode
  filters had only composed coverage.
  Pinned: every mode class round-trips
  through chmod (000 through 7777 incl.
  setuid/setgid/sticky), symlinks report
  their own mode bits, and missing paths
  report 0 (distinct from the inode MAX
  sentinel). Development caught the new
  test reusing a pre-existing temp-dir
  name, tripping the uniqueness guard -
  renamed and re-verified (the guard
  working as intended). Result: green.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-861
  precedent). Suites: 820 default / 862
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 862 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/863 projects.
- Scoped-directory resolver gains direct
  pin tests (test-only, no production
  change): list/grep scope resolution had
  only composed coverage. Pinned: None
  passes the workspace through untouched
  (even a missing one), existing dirs
  resolve through the jail, files and
  missing paths refuse by exact name
  message with the original spelling,
  jail escapes error, and symlinks to in-
  workspace dirs resolve. Result: clean —
  all pins agreed on first run. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-862
  precedent). Suites: 821 default / 863
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 863 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/864 projects.
- Grep excerpt window and accounting
  markers gain direct pin tests (test-only,
  no production change): the window and
  its helpers had only composed coverage.
  Pinned: char-counted (not byte)
  windowing with the 150-char lookbehind
  clamped to the tail, always-quantified
  elision suffix, prefix ellipsis only
  when the window starts mid-line, exact
  cap-marker text, and hit counting that
  excludes skipped/hint marker lines (a
  bare skippedness line still counts).
  Result: clean — all pins agreed on first
  run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-863 precedent). Suites: 822 default
  / 864 http green (incl. 1 new lib test
  in both), zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 864 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/865 projects.
- Match-anchored excerpt wrappers gain
  direct pin tests (test-only, no
  production change): the around-match
  windows had only composed grep
  coverage. Pinned: the window centers
  150 chars before the first match
  clamped to the tail so a deep match
  stays visible, absent needles and
  matches at zero take the head window,
  empty needles take the head window, and
  the CI variant maps positions through
  lowered widths over multibyte prefixes.
  Result: clean — all pins agreed on first
  run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-864 precedent). Suites: 823 default
  / 865 http green (incl. 1 new lib test
  in both), zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 865 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/866 projects.
- Head-clip excerpt gains direct pin
  tests (test-only, no production change):
  the head-window clip had only composed
  coverage. Pinned: identity at and below
  the 500-char cap, quantified remainder
  past it, and char-counted (not byte)
  clipping over multibyte text. Result:
  clean — all pins agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-865
  precedent). Suites: 824 default / 866
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 866 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/867 projects.
- Raw top-level value extraction gains
  direct pin tests (test-only, no
  production change): the extractor behind
  id/method/cursor handling had no direct
  tests (only composed handler coverage).
  Pinned: scalar/string/object/array raw
  slices preserved verbatim (trim-end
  only), nested keys invisible, missing
  keys and empty input refused, escaped
  quotes and brace-containing strings
  handled by the depth scanner. Result:
  clean — all pins agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-866
  precedent). Suites: 825 default / 867
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. One
  transient billing-test flake in the
  first http run, targeted and full reruns
  green, disclosed. Dogfood cycle 867
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/868 projects.
- ID and method extractors gain direct
  pin tests (test-only, no production
  change): both had only composed handler
  coverage. Pinned: id echoes the raw
  token verbatim (quotes kept) and
  defaults to null when missing or nested-
  only; method strips only the outer
  quotes (interior escapes survive
  verbatim), and non-string or missing
  methods refuse. Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-867 precedent).
  Suites: 826 default / 868 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 868
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/869 projects.
- MCP trace cores gain direct pin tests
  (test-only, no production change): the
  extracted pure cores had only composed
  serve-loop coverage. Pinned: the env
  gate shares the config truthy set
  (1/true/yes/on case-insensitively,
  trimmed; everything else off incl.
  unset), and trace fields strip control
  chars from raw method/id tokens while
  escapes survive verbatim, with missing
  method rendering empty and missing id
  rendering null. Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-868 precedent).
  Suites: 827 default / 869 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 869
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/870 projects.
- Grep tool schema was malformed JSON
  (production fix): an extra closing
  brace after context_after closed the
  properties object early, and the
  pattern_file description was missing
  its closing quote, so the generated
  tools/list payload failed strict JSON
  parsing (verified at the process level).
  Both defects fixed; the schema now
  parses with all 24 grep properties.
  Found by the new tools-list structure
  pin test (RED before the fix), which
  also pins names, schemas, gating-suffix
  descriptions, and annotation classes
  for all eight tools. Suites: 828
  default / 870 http green (incl. 1 new
  http-gated test), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 870 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): fix lands on
  suite plus process evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/871 projects.
- Tool schema validity guard added
  (test-only, no production change beyond
  the cycle-870 fix): the malformed grep
  schema showed raw hand-written parameter
  strings can rot silently. The new guard
  parses every tool definition parameters
  string as strict JSON at the source and
  pins the top-level shape (object type,
  properties object, closed
  additionalProperties) plus the grep
  24-property count and the word /
  suppress_filename keys the cycle-870
  fix restored. Result: clean — all eight
  schemas parse. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-870 precedent).
  Suites: 829 default / 871 http green
  (incl. 1 new http-gated test), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 871
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  guard lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/872 projects.
- Only-matching occurrence core gains
  direct pin tests (test-only, no
  production change): the -o core behind
  grep had only composed coverage.
  Pinned: non-overlapping advance past
  accepted matches, word-mode rejection
  advancing one char (embedded matches
  never count, later boundary hits do),
  original-case substrings with char
  positions, lowered-width mapping for
  widened chars in CI mode, empty needle
  and oversized needle empty results.
  Result: clean — all pins agreed on first
  run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-871 precedent). Suites: 830 default
  / 872 http green (incl. 1 new lib test
  in both), zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 872 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/873 projects.
- Display line helpers gain direct pin
  tests (test-only, no production change):
  clip and bound helpers had composed
  display-net coverage. Pinned: controls
  stripped before counting (tab/newline
  kept, escapes dropped), char-counted
  clipping with quantified remainder,
  head+tail keeping with exact elision
  counts, and the max>=3 clamp (0 and 1
  behave as 3). Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-872 precedent).
  Suites: 831 default / 873 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 873
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/874 projects.
- Terminal-strip and URL-redact helpers
  gain direct pin tests (test-only, no
  production change): composed display and
  doctor coverage existed. Pinned:
  C0/C1/DEL controls drop except
  tab/newline; userinfo password masks to
  the last @ boundary; secret query keys
  (case-insensitive, incl. repeats) mask
  values while keys, other params, and
  fragments survive; valueless secret
  keys untouched. One test-oracle
  correction during development (masking
  runs to the last @, the correct URL
  reading). Result: green on rerun. Kept
  as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-873
  precedent). Suites: 831 default / 874
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 874 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/875 projects.
- Endpoint and workspace display segments
  gain direct pin tests (test-only, no
  production change): composed doctor and
  model coverage existed. Pinned: undialed
  endpoints marked (unused), dialed
  cleartext marked (plaintext) case-
  insensitively after leading whitespace,
  empty endpoints render (empty) with
  suffixes still reading sensibly,
  credentials redacted inside the shown
  endpoint, long endpoints clipped at 120
  chars, and workspace paths marked
  (missing)/(not a directory) honestly.
  Result: clean — all pins agreed on first
  run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-874 precedent). Suites: 832 default
  / 875 http green (incl. 1 new lib test
  in both), zero warnings; release http
  build ok; mock oracles OK then 0/2. One
  transient billing-test flake in the
  first http run, targeted and full reruns
  green, disclosed. Dogfood cycle 875
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/876 projects.
- Provider and model display segments
  gain direct pin tests (test-only, no
  production change): composed doctor and
  model coverage existed. Pinned: empty
  provider renders (default) and empty
  model renders (empty) instead of blanks,
  values pass through with case preserved,
  controls stripped, and over-length
  values clipped at 120 chars with
  quantified remainder. Result: clean —
  all pins agreed on first run. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-875
  precedent). Suites: 832 default / 876
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 876 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/877 projects.
- Doctor notes suffix gains direct pin
  tests (test-only, no production change):
  composed doctor coverage existed.
  Pinned: absent NOTES.md is silent, a
  directory at NOTES.md is named not-a-
  regular-file, an empty file reports
  present-but-nothing-loaded, loaded
  notes report the exact excerpt size the
  loop injects (parity with load_notes),
  and unchecked checklist items report
  count plus the next item. Result: clean
  — all pins agreed on first run. Kept as
  regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-876
  precedent). Suites: 833 default / 877
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 877 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/878 projects.
- Config-file note boundary pins added
  (test-only, no production change): the
  classifier already had composed coverage
  for missing/good/bad-UTF8/dir/oversized;
  the exact-cap boundary and failure
  branches were unpinned. Pinned: exactly
  256KiB valid config is within cap
  (None), one byte over truncates, mode-000
  regular file reports unreadable, and a
  FIFO reports not-a-regular-file from
  metadata alone (never opened, so it
  cannot block). Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-877 precedent).
  Suites: 834 default / 878 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 878
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/879 projects.
- API-key doctor segment gains direct
  pin tests (test-only, no production
  change): composed doctor coverage
  existed (the presence-only suffix
  process pin). Pinned the full truth
  table: no key always reads none/local
  regardless of the other flags; http
  plus sendable reads present; http plus
  unsendable reads malformed; non-http
  reads unused even when sendable.
  Result: clean — all pins agreed on first
  run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-878 precedent). Suites: 835 default
  / 879 http green (incl. 1 new lib test
  in both), zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 879 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/880 projects.
- Slash-suggestion edit distance extracted
  to a testable seam (behavior-identical
  extraction, no production change): the
  distance core was nested inside the
  suggestion picker, reachable only
  composed through the slash differential
  net. Lifted verbatim to module level
  and pinned directly: classic
  Levenshtein over chars (transposition
  costs 2, no discount), empty-string
  edges, symmetry spot-checks, and
  multibyte counted per char. Neighboring
  slash dispatch tests re-verified green
  after the extraction. Result: clean.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-879
  precedent). Suites: 836 default / 880
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 880 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): extraction lands
  on suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/881 projects.
- Retrieval scoring helpers extracted to
  testable seams (behavior-identical
  extraction, no production change):
  occurrence counting, matching, token
  weight (renamed from the nested weight
  helper), and definition bonus were
  nested inside the relevance scorer,
  reachable only composed. Lifted verbatim
  to module level and pinned directly:
  term-bounded occurrence counting (dots
  bound, underscores are identifier
  chars, case-insensitive find with
  boundary rejection incl. the
  OAuth2Login suffix case), weight bonuses
  for underscore/dot, and definition-line
  detection with boundary discipline. One
  test-oracle correction during
  development (suffix occurrence is
  boundary-rejected). The composed
  relevance suite re-verified green after
  the extraction. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-880 precedent).
  Suites: 837 default / 881 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 881
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  extraction lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/882 projects.
- Lesson dedupe key parser extracted for
  direct pins (behavior-identical
  extraction, no production change): the
  key parser was nested inside the dedupe
  folder, reachable only composed through
  the lessons differential net. Lifted
  verbatim to module level and pinned
  directly: only dash-bracketed ASCII-
  digit stamps with a following space
  key, returning the remainder verbatim
  (empty remainder and extra spaces
  preserved); non-digit stamps, missing
  space, unclosed brackets, and non-ASCII
  digits refuse. Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-881 precedent).
  Suites: 838 default / 882 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 882
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  extraction lands on suite evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/883 projects.
- Lesson dedupe folding gains direct pin
  tests (test-only, no production change):
  composed differential coverage existed
  for the excerpt path. Pinned: untouched
  input passes through byte-identically
  (trailing newline included), duplicates
  fold to the last occurrence with a
  count marker in place, interleaved
  freeform lines keep relative order,
  triple repeats count three, distinct
  keys fold independently, and unstamped
  identical freeform lines never fold.
  Result: clean — all pins agreed on first
  run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-882 precedent). Suites: 839 default
  / 883 http green (incl. 1 new lib test
  in both), zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 883 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/884 projects.
- Lessons excerpt sizing gains direct
  pin tests (test-only, no production
  change): composed differential coverage
  existed for the excerpt path. Pinned:
  leading BOM stripped, empty-after-strip
  is None, at-cap (6000 chars) passthrough,
  over-cap head+tail with exact elision
  count, and dedupe-before-sizing (a
  folded duplicate brings over-cap text
  back under cap with no truncation
  marker). Result: clean — all pins agreed
  on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-883 precedent).
  Suites: 840 default / 884 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 884
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/885 projects.
- Checklist counters gain direct pin
  tests (test-only, no production change):
  the unchecked counters shared by the
  finish gate and doctor had composed
  coverage. Pinned: trim-start dash-
  bracket-space prefix counting (case-
  sensitive, mid-line mentions excluded,
  no-space-after-bracket counts), and
  first-unchecked extraction with trimmed
  text incl. the empty-item edge. Result:
  clean — all pins agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-884
  precedent). Suites: 841 default / 885
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 885 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/886 projects.
- Lesson-line suffix and join helpers
  gain direct pin tests (test-only, no
  production change): both one-liners had
  no direct tests. Pinned: shell suffix
  empty at zero mutations and space-
  prefixed count otherwise; join-or-None
  semantics incl. single empty string
  staying Some. Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-885 precedent).
  Suites: 842 default / 886 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 886
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/887 projects.
- Sweep hostile-filename display pin
  added (test-only, no production change):
  the verdict path strips Cc controls
  from filenames before printing, but
  only a unicode-verbatim case was
  pinned. New subprocess test plants a
  filename containing ESC, newline, BEL
  and a C1 control plus a banned term:
  the sweep still fails closed with
  exactly one hit line, no raw control
  bytes anywhere in stdout, and the
  sanitized name intact on that single
  line. Result: clean — pin agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-886 precedent). Suites: bench 373
  tests green across six modules (incl. 1
  new sweep test); mock oracles OK then
  0/2. Dogfood cycle 887 recorded as FAIL
  on infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/888 projects.
- Sweep walk-error naming pin added
  (test-only, no production change): the
  walk-error handler had only a comment
  reference and the missing-root case.
  New subprocess test locks a non-skipped
  subdirectory (mode 000): the sweep
  fails closed INCOMPLETE naming the
  root-relative locked dir, and content
  inside is never scanned or reported as
  a hit. Result: clean — pin agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-887 precedent). Suites: bench 374
  tests green across six modules (incl. 1
  new sweep test); mock oracles OK then
  0/2. Dogfood cycle 888 recorded as FAIL
  on infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/889 projects.
- Salient-token extraction gains direct
  pin tests (test-only, no production
  change): token rules had one composed
  plain-identifier test. Pinned:
  backticked tokens win order and need
  only 4 bytes (multibyte counts by byte
  length), all-digit/dot tokens refuse,
  plain pass needs len 5+ alphabetic
  start outside the stoplist (case-
  insensitive), camel needs initial+later
  uppercase, underscore/dotted forms need
  a non-empty final segment, dedupe is
  exact-case, and output caps at 12.
  Result: clean — all pins agreed on first
  run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-888 precedent). Suites: 843 default
  / 887 http green (incl. 1 new lib test
  in both), zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 889 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/890 projects.
- Grep patterns-arg parser and pattern-
  file loader gain direct pin tests
  (test-only, no production change): both
  had zero test references despite feeding
  grep patterns. Pinned: absent key is
  None, valid arrays decode strict JSON
  escapes incl. surrogate pairs, malformed
  shapes give the one actionable error
  (trailing comma pinned lenient as-is),
  pattern files split on LF with CR
  stripped and final empty segment dropped
  while interior/trailing-blank semantics
  hold, and empty/invalid-UTF-8/over-1MiB/
  missing/escaping paths refuse as
  documented. Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-889 precedent).
  Suites: 845 default / 888 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 890
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/891 projects.
- Decisive-tier scanners and octal mode
  arg gain direct pin tests (test-only,
  no production change): both scanners
  and octal_arg had zero test references.
  Pinned: char-index positions with
  ASCII-alphabetic boundaries
  (digits/underscore/multibyte count as
  boundaries), retry-by-char advancement
  past false matches incl. multibyte-led
  tokens, strong-tier trailing s/ed/ing
  rules (errorless/failsafe/failure
  refuse), and octal_arg absent/3-4-digit/
  non-string semantics with the exact
  actionable error. Result: clean — all
  pins agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-890
  precedent). Suites: 846 default / 889
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 891 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/892 projects.
- Edit diff-preview seam and read-cache
  normalizer gain direct pin tests
  (test-only, no production change): the
  before-image/preview helpers and the
  cache-key normalizer had no direct
  tests. Pinned: missing file is Some
  empty, oversized/non-regular/binary/
  jailed-out previews are None, any
  preview failure keeps the confirmation
  byte-identical, unchanged non-empty
  text renders context lines (two oracle
  corrections during development: context
  rendering and sign-space line format),
  and ./-prefix stripping incl. degenerate
  spellings. Result: clean after oracle
  corrections. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-891 precedent).
  Suites: 847 default / 890 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 892
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/893 projects.
- Paged-read window core and page marker
  gain direct pin tests (test-only, no
  production change): both had zero direct
  test references. Pinned: char-window
  boundary semantics (has_more only when
  a char past cap is probed, exact-cap EOF
  is not has_more, zero-cap probes),
  char-based multibyte paging, lossy
  invalid-byte decoding, line-window
  totals only on EOF incl. empty file and
  past-end start, and the saturating
  continuation offset (one oracle
  correction: an in-window newline probed
  past cap counts as has_more). Result:
  clean after oracle correction. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-892
  precedent). Suites: 848 default / 891
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 893 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/894 projects.
- MCP named-string extraction gains
  direct pin tests (test-only, no
  production change): differential
  coverage existed via the arguments net
  but no direct pins. Pinned: params-own
  scoping (a nested name inside arguments
  cannot misroute the call, nested-only
  name is None), flat legacy fallback to
  the whole line, non-string and missing
  values are None, and the literal
  backslash+char escape semantics (no
  newline or unicode-escape decoding)
  pinned as-is. Result: clean — all pins
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-893 precedent).
  Suites: 849 default / 892 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 894
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/895 projects.
- Required string argument wrapper gains
  direct pin tests (test-only, no
  production change): composed dispatch
  coverage existed but zero direct
  references. Pinned: present string
  (incl. empty and escaped quote decoding)
  is Ok, absent and nested-only keys give
  the exact actionable missing-arg error
  naming tool/requirements/example, and
  present wrong-typed values (number/null)
  give the invalid-arg error. Result:
  clean — all pins agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-894
  precedent). Suites: 850 default / 893
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 895 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/896 projects.
- Compaction middle-segment picker and
  reads-survivor replacer gain direct pin
  tests (test-only, no production change):
  the picker had one composed reference;
  the replacer none direct. Pinned:
  budget under 40 refuses, only
  fully-inside lines are eligible, strong
  tiers claim the cap before weak ones,
  an oversized decisive line windows at
  cap around its marker (two oracle
  corrections during development:
  alphabetic-run markers have no token
  boundary, and production survivor
  blocks always carry the prefix), and
  survivor replacement drops only prior
  prefixed system blocks, appends last,
  and never stacks. Result: clean after
  oracle corrections. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-895 precedent).
  Suites: 851 default / 894 http green
  (incl. 1 new lib test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 896
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/897 projects.
- Recorder atomic-write failure semantics
  gain direct pin tests (test-only, no
  production change): write_named pins
  existed (success and named SystemExit),
  but write_atomic itself never had direct
  pins for its core promise. New tests
  pin: success overwrites byte-exactly
  (incl. unicode) leaving no .tmp residue,
  a blocked .tmp path raises OSError with
  the pre-existing target byte-identical,
  and a missing parent raises OSError
  creating nothing. Result: clean — all
  pins agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-896
  precedent). Suites: bench 377 tests
  green across six modules (incl. 3 new
  record_dogfood tests); mock oracles OK
  then 0/2. Dogfood cycle 897 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/898 projects.
- Official-merge non-finite gate gains
  direct pin tests (test-only, no
  production change): the recursive scan
  inside validate_candidate had only
  mutation-net coverage. Pinned via the
  public validator: NaN/Inf at top level
  and at depth in nested lists/dicts
  refuse with the exact reason, the gate
  precedes field checks, and finite nested
  values (bools, ints, numeric-looking
  strings, 1e308) pass. Result: clean —
  all pins agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-897
  precedent). Suites: bench 378 tests
  green across six modules (incl. 1 new
  merge_official test); mock oracles OK
  then 0/2. Dogfood cycle 898 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/899 projects.
- Dash-dash separator gains a process-
  level pin test (test-only, no production
  change): the CLI parser fuzz covers the
  flag model including prompt_only, but the
  main-arm wiring through the real binary
  was unpinned. New subprocess test runs
  the built binary with -- --help and
  -- --bogus-flag against the mock
  provider: both exit 0 as one-shot
  prompts (the Understand line shows the
  flag-shaped prompt), no USAGE block and
  no unknown-flag error, empty stderr.
  Verified manually against the release
  binary before pinning. Result: clean —
  pin agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-898
  precedent). Suites: 852 default / 895
  http green (incl. 1 new cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 899 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/900 projects.
- Flag value errors gain process-level
  pin tests (test-only, no production
  change): the unknown-flag process arm
  was pinned (exit 2, stderr prefix plus
  USAGE, empty stdout), but missing
  values, flag-like values, and non-
  numeric --max-turns reaching the same
  surface were not. New subprocess test
  pins all three shapes with exact error
  substrings, verified manually against
  the release binary before pinning.
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-899
  precedent). Suites: 853 default / 896
  http green (incl. 1 new cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 900 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/901 projects.
- Flag-applicability guards gain process-
  level pin tests (test-only, no production
  change): the parser fuzz models the guard
  texts, but exit 2 plus stderr shape plus
  empty stdout through the real binary was
  unpinned per guard family. New subprocess
  test pins --yes+doctor, --verify+init,
  --provider+traces, --allow-shell+traces,
  and doctor-with-extra-arg refusals with
  exact substrings, plus a --provider+doctor
  positive control (behavior verified
  manually against the release binary first;
  an earlier --yes+doctor positive-control
  idea was itself guarded and corrected).
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-900
  precedent). Suites: 854 default / 897
  http green on final rerun (one transient
  billing_429 flake failed the first http
  run, passed targeted and full reruns;
  disclosed), zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 901 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/902 projects.
- mcp-serve/init flag-guard exemptions
  gain process-level pin tests (test-only,
  no production change): cycle 901 pinned
  traces/doctor guards, but mcp-serve
  differs (gate flags are legitimate there
  while config/run flags are not) and init
  refuses config flags. New subprocess
  test pins --yes/--model/--verify with
  mcp-serve and --provider with init
  refusals (exact substrings, exit 2,
  empty stdout) plus an --allow-shell
  mcp-serve positive control on closed
  stdin (exit 0, silent clean end),
  verified manually against the release
  binary first. Result: clean — pin agreed
  on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-901 precedent).
  Suites: 855 default / 898 http green
  (incl. 1 new cli_subcommands test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 902 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/903 projects.
- Help/version early-return precedence
  gains process-level pin tests (test-
  only, no production change): the parser
  returns the moment it encounters --help/
  -h or --version/-V, so later tokens are
  never seen. New subprocess test pins
  help winning over incompatible flags,
  subcommand words and even unknown flags
  after it; version winning over extra
  words; and errors before the flag
  (unknown flag, missing --model value)
  still firing with exit 2. Verified
  manually against the release binary
  first. Result: clean — pin agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-902 precedent). Suites: 856 default
  / 899 http green (incl. 1 new
  cli_subcommands test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 903
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/904 projects.
- Env-sourced unknown provider gains a
  process-level pin test (test-only, no
  production change): the flag form is
  pinned (cycle 815) and the env mapping
  in-process (cycle 750), but the env to
  config merge to factory to loop chain
  with an invalid value was unpinned. New
  subprocess test sets AUTOBUILD_PROVIDER
  to bogus with no flag: exit 0, rendered
  Provider error naming unknown provider,
  perf line present, empty stderr
  (behavior verified manually against the
  release binary first). Result: clean —
  pin agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-903
  precedent). Suites: 857 default / 900
  http green (incl. 1 new cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 904 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/905 projects.
- Env numeric parsing gains process-level
  pin tests (test-only, no production
  change): valid env values are pinned
  in-process, but unparseable values being
  silently ignored (defaults stand) and
  parsed values clamping (max_turns
  1..=200, shell_timeout at least 1s) were
  only visible through the doctor line.
  New subprocess test drives doctor under
  nine env shapes (abc/-3 ignored, 0
  clamped to 1, 999999 clamped to 200,
  shell_timeout xyz/-1 ignored to 180s, 0
  clamped to 1s), verified manually
  against the release binary first.
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-904
  precedent). Suites: 858 default / 901
  http green (incl. 1 new cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 905 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/906 projects.
- Env bool parsing gains process-level
  pin tests (test-only, no production
  change): config_bool_enabled truth
  values are pinned in-process, but
  through the env layer garbage/empty/off
  explicitly set false rather than being
  ignored, visible on the doctor line.
  New subprocess test drives doctor under
  nine env shapes for AUTOBUILD_ALLOW_SHELL
  and AUTOBUILD_UNATTENDED (the env name
  for auto_approve; an initial
  AUTOBUILD_AUTO_APPROVE probe was a no-op
  and was corrected from the config
  mapping table), verified manually first.
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-905
  precedent). Suites: 859 default / 902
  http green on final rerun (one transient
  billing_429 flake failed the first http
  run, passed targeted and full reruns;
  disclosed), zero warnings; release http
  build ok; mock oracles OK then 0/2.
  Dogfood cycle 906 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/907 projects.
- TUI EOF gains a process-level pin test
  (test-only, no production change):
  non-TUI EOF is pinned (cycle 817) and
  one framed mock turn is pinned (cycle
  784), but closed stdin on the framed
  session was unpinned. New subprocess
  test runs --tui --provider mock with
  immediate EOF and with blank-lines-then-
  EOF: exit 0, banner/frame on stdout, no
  turn runs (no Draft plan, no perf line),
  empty stderr. Verified manually against
  the release binary first. Result: clean
  — pin agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-906
  precedent). Suites: 860 default / 903
  http green (incl. 1 new cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 907 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/908 projects.
- Equals-form flags and flag-side clamps
  gain process-level pin tests (test-only,
  no production change): space-separated
  forms and env-side clamps are pinned,
  but --flag=value through the real binary
  (valid, empty-value, bad-number) and
  flag-side max_turns clamping on the
  doctor line were unpinned. New
  subprocess test pins --max-turns=5 and
  --model=x acceptance, 999 clamped to 200
  and 0 clamped to 1 via flags, and
  --model=/--provider= empty plus
  --max-turns=abc refusals at exit 2,
  verified manually first. Result: clean
  — pin agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-907
  precedent). Suites: 861 default / 904
  http green (incl. 1 new cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 908 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/909 projects.
- Flag spelling edges gain process-level
  pin tests (test-only, no production
  change): boolean flags reject =value as
  unknown flags (only value flags split on
  equals), repeated value flags are last-
  wins, and an unknown single-dash token
  is an unknown-flag error rather than a
  prompt. New subprocess test pins
  --yes=true and --allow-shell=x refusals,
  -x refusal, and --model/--provider repeat
  last-wins on the doctor line, verified
  manually against the release binary
  first. Result: clean — pin agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-908 precedent). Suites: 862 default
  / 905 http green (incl. 1 new
  cli_subcommands test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 909
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/910 projects.
- Empty-prompt edges gain process-level
  pin tests (test-only, no production
  change): a bare -- with no following
  token yields no prompt parts so the run
  is interactive (banner, clean EOF
  exit); an empty argv prompt is a
  one-shot turn with empty text; after
  --, a literal -- is prompt text. New
  subprocess test pins all three shapes
  through the real binary, verified
  manually first. Result: clean — pin
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-909 precedent).
  Suites: 863 default / 906 http green
  (incl. 1 new cli_subcommands test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 910 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/911 projects.
- Prompt interleaving and the --tui
  guard gain process-level pin tests
  (test-only, no production change):
  flags may appear anywhere in argv with
  prompt parts joined by single spaces, a
  whitespace-only argv prompt is still a
  one-shot turn, and --tui combined with a
  prompt or subcommand is a parse error
  (interactive only). New subprocess test
  pins all three shapes through the real
  binary, verified manually first.
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-910
  precedent). Suites: 864 default / 907
  http green (incl. 1 new cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 911 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/912 projects.
- Subcommand case-insensitivity gains
  process-level pin tests (test-only, no
  production change): doctor/init/traces/
  mcp-serve words match case-insensitively,
  so Doctor/DOCTOR run the doctor arm
  (not a one-shot prompt) and Init/TRACES
  are still recognized as subcommands
  (hence refused with --provider). New
  subprocess test pins both shapes through
  the real binary, verified manually
  first. Result: clean — pin agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-911 precedent). Suites: 865 default
  / 908 http green (incl. 1 new
  cli_subcommands test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 912
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/913 projects.
- Subcommand position sensitivity gains
  process-level pin tests (test-only, no
  production change): only the first bare
  word can be a subcommand (x doctor is a
  prompt), flags after the subcommand word
  still parse (doctor --provider mock runs
  doctor), and after -- the word is literal
  prompt text. New subprocess test pins all
  three shapes through the real binary,
  verified manually first. Result: clean —
  pin agreed on first run. Kept as
  regression protection (cycles 600/604/605/
  610/611/623/626/627/633/634/636/638-761/
  762/765-768/770-772/775-912 precedent).
  Suites: 866 default / 909 http green
  (incl. 1 new cli_subcommands test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 913 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/914 projects.
- Env endpoint display and empty HOME
  gain process-level pin tests (test-only,
  no production change): endpoint
  display/redaction helpers are unit-
  pinned, but the env to config to doctor
  render chain was unpinned - a
  credentialed endpoint must never reach
  stdout verbatim. New subprocess test pins
  env endpoint shown on doctor, password
  redacted to user:***@host form (raw
  credential absent), and HOME empty
  treated as absent with doctor still
  exiting 0. Verified manually against
  the release binary first; the new test
  passes under both feature sets. Result:
  clean — pin agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-913
  precedent). Suites: 867 default / 910
  http green (incl. 1 new cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 914 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/915 projects.
- Flag endpoint redaction and empty env
  model gain process-level pin tests
  (test-only, no production change): a
  credentialed --endpoint flag is redacted
  on the doctor line exactly like the env
  form (cycle 914); empty/whitespace
  AUTOBUILD_MODEL is ignored with the
  default model standing; a whitespace
  --model flag is a parse error. New
  subprocess test pins all three shapes
  through the real binary under both
  feature sets, verified manually first.
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-914
  precedent). Suites: 868 default / 911
  http green (incl. 1 new cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 915 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/916 projects.
- Env verify/lessons empties gain
  process-level pin tests (test-only, no
  production change): blank env values
  trim to empty meaning off (an empty env
  value also overwrites any lower-layer
  command or path, so the presence-based
  trust promotion lands on a disabled
  empty value), while whitespace
  --verify/--lessons flags are parse
  errors. New subprocess test pins env
  verify/lessons empty and whitespace
  shapes, a valid lessons path, the
  shell_timeout 600s upper clamp, and both
  flag refusals through the real binary,
  verified manually first after reading
  the set() overwrite semantics. Result:
  clean — pin agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-915
  precedent). Suites: 869 default / 912
  http green (incl. 1 new cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 916 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/917 projects.
- Env identity empties gain process-level
  pin tests (test-only, no production
  change): blank AUTOBUILD_PROVIDER/
  AUTOBUILD_ENDPOINT values are ignored by
  set() with defaults standing (the
  identity-key branch, unlike the
  verify/lessons overwrite-to-off of cycle
  916), while whitespace --provider/
  --endpoint flags are parse errors. New
  subprocess test pins all shapes through
  the real binary under both feature sets,
  verified manually first. Result: clean
  — pin agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-916
  precedent). Suites: 870 default / 913
  http green (incl. 1 new cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 917 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/918 projects.
- Env API-key trimming gains process-level
  pin tests (test-only, no production
  change): clean_api_key trims incidental
  surrounding whitespace and treats
  whitespace-only as no key, and doctor
  reports presence only without echoing
  the value. New subprocess test pins
  padded/plain presence and whitespace/
  empty absence on the doctor line,
  asserting the probe value never appears
  in stdout. The probe uses an obviously
  fake non-credential string, consistent
  with the no-realistic-fake-keys rule.
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-917
  precedent). Suites: 871 default / 914
  http green (incl. 1 new cli_subcommands
  test in both feature sets), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 918
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/919 projects.
- Color gating wrapper gains direct pin
  tests (test-only, no production change):
  use_color had zero direct test references
  and paint (the gated colorizer behind
  splash/session rendering) only composed
  coverage. New test pins the
  deterministic branch: non-empty NO_COLOR
  forces color off regardless of tty/TERM,
  use_color reads false, and paint passes
  text through verbatim for valid and
  invalid hex alike. Env is saved/restored
  following the shell-env net precedent.
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-918
  precedent). Suites: 872 default / 915
  http green (incl. 1 new lib test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 919 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/920 projects.
- Piped-output color suppression gains a
  process-level pin test (test-only, no
  production change): the color matrix and
  NO_COLOR branch are unit-pinned, but the
  assembled binary emitting zero ESC bytes
  to a pipe (with and without NO_COLOR)
  was unpinned at process level - a
  regression would corrupt every captured
  log. New subprocess test runs an
  interactive mock turn piped, asserting
  the banner renders with no escape byte
  anywhere in stdout and empty stderr.
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-919
  precedent). Suites: 873 default / 916
  http green (incl. 1 new cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 920 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/921 projects.
- Painted tty output gains process-level
  pin tests (test-only, no production
  change): cycle 920 pinned pipes never
  painting; the positive branch - a real
  tty does paint truecolor SGR sequences
  unless NO_COLOR is set - was unpinned at
  process level. New subprocess test
  drives the binary under a pty via
  script(1): painted output contains the
  truecolor SGR prefix, NO_COLOR=1 output
  contains none, both exit 0. Verified
  manually against the release binary
  first (21 escape-bearing lines
  observed). Result: clean — pin agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-920 precedent). Suites: 874 default
  / 917 http green (incl. 1 new
  cli_subcommands test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 921
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/922 projects.
- TERM=dumb pty suppression gains
  process-level pin tests (test-only, no
  production change): the color matrix
  branch (dumb disables, missing TERM
  still colors on a tty) was unit-pinned,
  but through the assembled binary under
  a pty allocation it was unpinned. New
  subprocess test drives the binary under
  script(1) pty with TERM=dumb (no
  truecolor SGR emitted) and with TERM
  unset (truecolor emitted), verified
  manually first. Result: clean — pin
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-921 precedent).
  Suites: 875 default / 918 http green
  (incl. 1 new cli_subcommands test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 922 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/923 projects.
- NO_COLOR empty-vs-nonempty cells gain
  process-level pin tests (test-only, no
  production change): the no-color
  standard is present-and-non-empty
  disables, and cycles 921/922 pinned
  unset/1/dumb/unset-TERM through the
  binary, leaving empty-string (still
  paints) and 0 (suppresses) unpinned at
  process level. New subprocess test
  drives the binary under a pty with TERM
  set: NO_COLOR empty paints truecolor,
  NO_COLOR=0 suppresses it, verified
  manually first. Result: clean — pin
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-922 precedent).
  Suites: 876 default / 919 http green
  (incl. 1 new cli_subcommands test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 923 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/924 projects.
- TERM empty/uppercase pty cells gain
  process-level pin tests (test-only, no
  production change): the dumb check is an
  exact lowercase comparison, so TERM
  empty and TERM=DUMB both still paint on
  a tty while lowercase dumb suppresses
  (cycle 922). New subprocess test drives
  the binary under a pty with TERM empty
  and TERM=DUMB, asserting truecolor SGR
  is emitted in both cases, verified
  manually first. Result: clean — pin
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-923 precedent).
  Suites: 877 default / 920 http green
  (incl. 1 new cli_subcommands test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 924 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/925 projects.
- Sticky reasoning-drop suffix gains a
  process-level pin test (test-only, no
  production change; http feature only):
  provider-level stub pins and the /model
  renderer are unit-pinned, but the
  assembled chain - binary to http
  provider against a stub endpoint
  returning a silent-stop empty reply
  with reasoning tokens spent, to the
  sticky mark, to the /model suffix in
  the REPL - was unpinned. New subprocess
  test serves canned responses from a
  loopback stub in-process, drives one
  interactive turn plus /model, and
  asserts the sticky suffix renders.
  Behavior was verified manually against
  the release binary with an equivalent
  Python stub first (second request
  already omitted reasoning; suffix
  rendered). Result: clean — pin agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-924 precedent). Suites: 877 default
  / 921 http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 925 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/926 projects.
- /clear reasoning reset gains a process-
  level pin test (test-only, no production
  change; http feature only): cycle 925
  pinned the sticky suffix appearing after
  a silent-stop empty reply; the reset
  half - REPL /clear to agent.clear to
  provider reset to /model without the
  suffix - was unit-pinned only (cycle
  589). New subprocess test drives the
  binary against an in-process loopback
  stub: silent-stop turn, /clear, /model
  shows no sticky suffix. Behavior verified
  manually with an equivalent Python stub
  first (suffix absent after clear; second
  request already omitted reasoning).
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-925
  precedent). Suites: 877 default / 922
  http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 926 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/927 projects.
- Reasoning re-trap after /clear gains a
  process-level pin test (test-only, no
  production change; http feature only):
  cycles 925/926 pinned the sticky suffix
  appearing and clearing against a stub
  endpoint; a fresh silent-stop after the
  clear must re-request reasoning (proving
  the reset) and then drop it again
  (proving the re-trap), which was unit-
  pinned only. New subprocess test
  alternates silent-stop and recovered
  stub responses across two turns
  separated by /clear and asserts the
  suffix renders again. Behavior verified
  manually with a Python stub first
  (request pattern reasoning on/off/on/off).
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-926
  precedent). Suites: 877 default / 923
  http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 927 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/928 projects.
- Perf-line reasoning markers gain a
  process-level pin test (test-only, no
  production change; http feature only):
  cycles 925-927 pinned the /model sticky
  suffix and its reset/re-trap, but the
  perf line itself - the reasoning token
  count plus the dropped marker that bench
  PERF_RE parsing relies on - through a
  real stub-backed turn was unpinned. New
  subprocess test serves a silent-stop
  then recovered stub response to a
  one-shot turn and asserts both markers
  render. Behavior verified manually with
  a Python stub first (perf line carried
  reasoning 4990 and reasoning=dropped).
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-927
  precedent). Suites: 877 default / 924
  http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 928 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/929 projects.
- /usage reasoning aggregation gains a
  process-level pin test (test-only, no
  production change; http feature only):
  the usage line renders cumulative
  reasoning tokens summed across turns
  usage objects; cycles 925-928 pinned
  the sticky suffixes and perf markers
  against a stub endpoint, but the /usage
  aggregation through a real stub-backed
  turn was unpinned. New subprocess test
  serves a silent-stop then recovered
  stub response to one interactive turn
  and asserts the usage line carries the
  aggregated reasoning count. Behavior
  verified manually with a Python stub
  first (usage line carried reasoning
  4990). Result: clean — pin agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-928 precedent). Suites: 877 default
  / 925 http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 929 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/930 projects.
- Length-exhausted reasoning drop gains a
  process-level pin test (test-only, no
  production change; http feature only):
  cycles 925-929 pinned the silent-stop
  trigger, its reset/re-trap, perf
  markers, and usage aggregation against
  a stub endpoint; the other trigger - a
  reasoning-requested reply exhausted at
  finish_reason length with reasoning
  tokens spent, dropping reasoning for
  the in-call retry and staying sticky -
  was provider-unit-pinned only. New
  subprocess test serves length-empty,
  empty-stop, then recovered responses
  and asserts recovery plus both suffix
  renderings. Behavior verified manually
  with a Python stub first (request
  pattern reasoning on/off/off; perf
  carried reasoning 15900 and dropped).
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-929
  precedent). Suites: 877 default / 926
  http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 930 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/931 projects.
- Reasoning-drop non-triggers gain
  process-level pin tests (test-only, no
  production change; http feature only):
  cycles 925-930 pinned both triggers
  (silent-stop with reasoning spent,
  length-exhausted) through the binary
  against a stub endpoint; the negative
  cells - a non-muse model never
  requesting reasoning, and a silent
  empty reply with zero reasoning tokens
  spent under the default model - must
  leave the sticky mark unset. New
  subprocess test pins both shapes,
  verified manually first (request
  patterns reasoning off/off and on/on
  with no suffix rendered). Result: clean
  — pin agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-930
  precedent). Suites: 877 default / 927
  http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 931 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/932 projects.
- Non-empty-content silent reply gains a
  process-level pin test (test-only, no
  production change; http feature only):
  both drop triggers require an empty
  reply, so a silent-stop reply carrying
  visible content with reasoning tokens
  spent must deliver its content and
  leave the sticky mark unset. Cycles
  925-931 pinned both triggers and the
  two negative cells through the binary
  against a stub endpoint; the non-empty-
  content cell was a provider condition
  only. New subprocess test serves a
  content-bearing reasoning-spent
  response and asserts delivery with no
  suffix, verified manually first (single
  request, content delivered). Result:
  clean — pin agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-931
  precedent). Suites: 877 default / 928
  http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 932 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/933 projects.
- Tool-calls-present cell gains a process-
  level pin test (test-only, no production
  change; http feature only): both drop
  triggers also require no tool calls - an
  empty-content reply carrying a tool call
  made visible progress (the tool executes
  and its result feeds the next turn), so
  reasoning stays requested. Cycles
  925-932 pinned both triggers and the
  requested/spent/content negative cells
  through the binary against a stub
  endpoint; the tool-calls cell was a
  provider condition only. New subprocess
  test serves a tool-call response
  (read_file on a seeded file) with
  reasoning spent and asserts execution,
  delivery, and no suffix. Behavior
  verified manually with a Python stub
  first (tool executed, second request
  still asked reasoning). Result: clean —
  pin agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-932
  precedent). Suites: 877 default / 929
  http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 933 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/934 projects.
- HTTP 500 retry recovery gains a process-
  level pin test (test-only, no production
  change; http feature only): transient
  provider 500s retry with backoff inside
  http_chat and the turn completes once
  the endpoint recovers; unit retry pins
  exist (including billing fast-fail), but
  the assembled chain (transport to retry
  to agent loop to rendered answer)
  through the real binary was unpinned.
  New subprocess test serves two 500s then
  a 200 from an in-process loopback stub
  and asserts the one-shot turn recovers.
  Behavior verified manually first (three
  requests, recovered content, about five
  seconds of backoff). Result: clean —
  pin agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-933
  precedent). Suites: 877 default / 930
  http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 934 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/935 projects.
- HTTP 500 exhaustion gains a process-
  level pin test (test-only, no production
  change; http feature only): cycle 934
  pinned recovery after two 500s;
  persistent 500s must stop after the
  attempt budget and surface as a rendered
  Provider error turn result (exit still 0
  one-shot), never a hang or process
  failure. New subprocess test serves
  always-500 from an in-process loopback
  stub and asserts the rendered attempt-3
  status-500 error plus perf line.
  Behavior verified manually first (3
  requests, error rendered, about 5s).
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-934
  precedent). Suites: 877 default / 931
  http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 935 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/936 projects.
- Billing 429 fast-fail gains a process-
  level pin test (test-only, no production
  change; http feature only): a 429 whose
  error code names billing/quota
  exhaustion cannot be fixed by retrying,
  so http_chat fails after exactly one
  request with no backoff burn and the
  turn renders the provider error. Unit
  classifier pins exist (cycle 854); the
  assembled fast-fail through the binary
  was unpinned (and is the same test class
  that flakes transiently under load at
  unit level). New subprocess test serves
  always-429 billing bodies from an
  in-process loopback stub, asserts the
  rendered status-429 error, and counts
  exactly one request. Behavior verified
  manually first (1 request, instant
  failure). Result: clean — pin agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-935 precedent). Suites: 877 default
  / 932 http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 936 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/937 projects.
- Rate-limit 429 retry recovery gains a
  process-level pin test (test-only, no
  production change; http feature only):
  unlike billing 429s (cycle 936, fail fast
  after one request), a rate-limit 429
  honors backoff and retries - the turn
  completes once the endpoint accepts. The
  classifier truth table is unit-pinned
  (cycle 854); the assembled retry-then-
  recover chain through the binary was
  unpinned. New subprocess test serves two
  rate-limit 429s then a 200 from an in-
  process loopback stub and asserts the
  one-shot turn recovers. Behavior verified
  manually first (three requests,
  recovered content, about ten seconds of
  backoff). Result: clean — pin agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-936 precedent). Suites: 877 default
  / 933 http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 937 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/938 projects.
- Embedded billing error in a 200 gains a
  process-level pin test (test-only, no
  production change; http feature only):
  some gateways answer HTTP 200 carrying
  the billing error nested in
  choices[0].error; http_chat classifies
  it with the same billing fast-fail as a
  transport 429 - exactly one request, no
  retry burn, rendered Provider error.
  Unit classifier and embedded-status pins
  exist (cycles 829/854); the assembled
  fast-fail through the binary was
  unpinned. New subprocess test serves
  always-embedded-billing 200s from an in-
  process loopback stub, asserts the
  rendered error naming the code, and
  counts exactly one request. Behavior
  verified manually first (1 request,
  instant). Result: clean — pin agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-937 precedent). Suites: 877 default
  / 934 http green (incl. 1 new http-gated
  cli_subcommands test), zero warnings;
  release http build ok; mock oracles OK
  then 0/2. Dogfood cycle 938 recorded as
  FAIL on infrastructure again (expired
  key, 401 before any tool call): net
  lands on suite evidence; dogfood must
  be re-run once a valid key is restored
  to /tmp/opencode/or_key.
  Scorecard: 591/939 projects.
- Malformed JSON 200 exhaustion gains a
  process-level pin test (test-only, no
  production change; http feature only): a
  200 whose body is not JSON takes the
  parse-error retry path - embedded checks
  run on the raw text, the billing
  classifier declines, backoff retries to
  the attempt budget - then surfaces the
  named parse error. Embedded non-billing
  errors (probed manually the same day:
  three requests then rendered error)
  share the retry path. New subprocess
  test serves always-malformed 200 bodies
  from an in-process loopback stub,
  asserts the rendered not-JSON error,
  and counts exactly the attempt-budget
  requests. Behavior verified manually
  first for both variants (3 requests
  each, about 5s). Result: clean — pin
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-938 precedent).
  Suites: 877 default / 935 http green
  (incl. 1 new http-gated cli_subcommands
  test), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 939 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/940 projects.
- Embedded rate-limit 200 retry gains a
  process-level pin test (test-only, no
  production change; http feature only): a
  200 carrying a non-billing embedded
  error takes the generic retry path -
  billing classifier declines, backoff
  retries to the attempt budget - then
  surfaces the rendered provider error.
  This mirrors cycle 938 embedded billing
  fast-fail (one counted request) with the
  opposite outcome (three counted
  requests). New subprocess test serves
  always-embedded-rate-limited 200s from
  an in-process loopback stub and asserts
  the rendered error plus exactly three
  counted requests. Behavior verified
  manually first (3 requests, attempt-3
  error, about 5s). Result: clean — pin
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-939 precedent).
  Suites: 877 default / 936 http green
  (incl. 1 new http-gated cli_subcommands
  test), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 940 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/941 projects.
- Blocked traces export gains a process-
  level pin test (test-only, no production
  change): traces over a missing store is
  a silent empty success and a seeded
  store exports its lines (cycle 781), but
  a blocked store (symlinked or non-
  regular session path) must fail closed
  with exit 1, a named stderr refusal, and
  nothing exported - never a silent empty
  success over an unscanned transcript.
  New subprocess test pins both the
  directory-in-place and symlinked session
  path shapes through the real binary,
  verified manually first (both exit 1
  with the named refusal on stderr and
  empty stdout). Result: clean — pin agreed
  on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-940 precedent).
  Suites: 878 default / 937 http green
  (incl. 1 new cli_subcommands test in
  both), zero warnings; release http build
  ok; mock oracles OK then 0/2. Dogfood
  cycle 941 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/942 projects.
- FIFO session path gains process-level
  pin tests (test-only, no production
  change): a planted pipe at the session
  path must be refused by metadata before
  any open (opening a FIFO blocks until a
  writer appears and reads carry no
  timeout), so traces fails closed
  instantly and doctor reports
  sessions=blocked. Cycles 855/941 pinned
  blocked predicates and traces refusal
  for directory/symlink shapes; the FIFO
  shape - the one that hangs naive opens
  - was process-unpinned (the test harness
  kills after 10s, so a hang fails loudly).
  New subprocess test mkfifos the session
  path and pins both surfaces, verified
  manually first (both instant, no hang).
  Result: clean — pin agreed on first run.
  Kept as regression protection (cycles
  600/604/605/610/611/623/626/627/633/634/
  636/638-761/762/765-768/770-772/775-941
  precedent). Suites: 879 default / 938
  http green (incl. 1 new unix-gated
  cli_subcommands test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 942
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/943 projects.
- PRODUCTION FIX: a non-directory
  .autobuild/sessions component (FIFO or
  regular file parked where the directory
  belongs) now reads as blocked everywhere
  instead of a misleading empty store.
  session_component_non_regular() joins the
  blocked predicate in blocked(),
  count_inner, load_recent, and append
  (named non-regular refusal before
  create_dir_all); missing components stay
  unblocked so append still creates them.
  Pre-fix manual probe: doctor reported
  sessions=0 entries for a FIFO sessions
  component. Post-fix: traces exits 1 with
  the named blocked refusal and doctor
  reports sessions=blocked (resume
  disabled), both instant. A FIFO lessons
  file was also probed (probe read refuses
  non-regular, one-shot proceeds instantly
  - pinned as regression behavior, no code
  change needed there). New unit pins
  (session_component_non_regular_pins:
  missing/regular unblocked, sessions-file
  and .autobuild-file and sessions-FIFO
  blocked) plus a unix-gated process pin
  (fifo_component_and_lessons_process_surface).
  One test-authoring bug fixed during
  development (.autobuild dir removed
  before writing the file variant). Result:
  clean after the test fix. Kept as a
  production fix with regression pins
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-942 precedent). Suites: 881 default
  / 940 http green (incl. 1 new lib test
  in both and 1 new unix-gated
  cli_subcommands test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 943
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  fix lands on unit plus process evidence;
  dogfood must be re-run once a valid key
  is restored to /tmp/opencode/or_key.
  Scorecard: 591/944 projects.
- Component-file and /clear-under-FIFO
  shapes gain process-level pin tests
  (test-only, no production change): the
  .autobuild-as-regular-file component
  blocks traces and doctor exactly like
  the sessions FIFO (cycle 943), and
  /clear under a FIFO sessions component
  honestly reports the removal failure
  instead of claiming the transcript is
  gone. New subprocess test pins both
  shapes through the real binary,
  verified manually first (traces exit 1
  named refusal; doctor sessions=blocked;
  /clear prints the could-not-be-removed
  message). Result: clean — pin agreed on
  first run. Kept as regression protection
  (cycles 600/604/605/610/611/623/626/627/
  633/634/636/638-761/762/765-768/770-772/
  775-943 precedent). Suites: 882 default
  / 941 http green (incl. 1 new
  cli_subcommands test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 944
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/945 projects.
- FIFO base component and lessons-
  directory shapes gain process-level pin
  tests (test-only, no production change):
  a FIFO parked at .autobuild/ itself
  blocks traces and doctor through the
  same component predicate (cycle 943
  fix), and a lessons path naming a
  directory loads no excerpt but never
  hangs startup (probe read refuses non-
  regular files). New unix-gated
  subprocess test pins both shapes
  through the real binary, verified
  manually first (traces/doctor blocked
  instantly; one-shot proceeds instantly
  with the directory lessons path
  configured). Result: clean — pin agreed
  on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-944 precedent).
  Suites: 883 default / 942 http green
  (incl. 1 new unix-gated cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 945 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/946 projects.
- Symlinked sessions directory gains a
  process-level pin test (test-only, no
  production change): the symlink component
  check (unit matrix cycle 701) and the
  symlinked session file (cycle 941) are
  pinned; a symlinked sessions/ directory
  redirecting the store outside the
  workspace must block traces and doctor
  the same way. New unix-gated subprocess
  test pins traces exit 1 with the named
  refusal and doctor sessions=blocked for
  a symlinked sessions directory, verified
  manually first. Result: clean — pin
  agreed on first run. Kept as regression
  protection (cycles 600/604/605/610/611/
  623/626/627/633/634/636/638-761/762/
  765-768/770-772/775-945 precedent).
  Suites: 884 default / 943 http green
  (incl. 1 new unix-gated cli_subcommands
  test in both), zero warnings; release
  http build ok; mock oracles OK then 0/2.
  Dogfood cycle 946 recorded as FAIL on
  infrastructure again (expired key, 401
  before any tool call): net lands on
  suite evidence; dogfood must be re-run
  once a valid key is restored to
  /tmp/opencode/or_key.
  Scorecard: 591/947 projects.
- Symlinked .autobuild base gains a
  process-level pin test (test-only, no
  production change): completes the
  symlink-component process matrix -
  session file link (cycle 941),
  sessions/ link (cycle 946), and now the
  .autobuild/ base link redirecting the
  whole store outside the workspace blocks
  traces and doctor the same way. New
  unix-gated subprocess test pins traces
  exit 1 with the named refusal and doctor
  sessions=blocked for a symlinked base,
  verified manually first. Result: clean —
  pin agreed on first run. Kept as
  regression protection (cycles 600/604/
  605/610/611/623/626/627/633/634/636/
  638-761/762/765-768/770-772/775-946
  precedent). Suites: 885 default / 944
  http green (incl. 1 new unix-gated
  cli_subcommands test in both), zero
  warnings; release http build ok; mock
  oracles OK then 0/2. Dogfood cycle 947
  recorded as FAIL on infrastructure again
  (expired key, 401 before any tool call):
  net lands on suite evidence; dogfood
  must be re-run once a valid key is
  restored to /tmp/opencode/or_key.
  Scorecard: 591/948 projects.
- Bounded seeded history: `seed_history` now compacts each
  seeded user/assistant turn head+tail to 2,000 chars — turn
  count was capped at 6 but a single huge pasted prompt resumed
  verbatim and was re-sent every turn. Test
  `seed_history_bounds_each_turn` (tail markers preserved, both
  roles bounded); 93 tests green.
- Dogfood cycle 38 recorded honestly: schema validator build
  failed first external check on error ordering (required
  before bounds, violating spec); correction run fixed ordering
  but then burned all 50 turns without finishing (42 tools),
  final checker passes on corrected code. Totals summed across
  both runs (tools 49, tok 315079+123803). Scorecard: 39/39.
- Bounded diff previews: `line_diff` now trims common
  prefix/suffix before the LCS table and falls back to a
  coarse remove-all/add-all middle beyond 4M cells, so an
  8,000-line wholly-changed diff drops from 6.1s/~512MB to
  0.02s; `render_diff` elides context runs longer than 6 lines
  (3 shown + `… (N unchanged lines)` + 3) instead of printing
  whole files. Tests
  `large_diff_falls_back_without_quadratic_table` +
  `render_diff_elides_long_context_runs`; 91 tests green.
  Dogfood cycle 36 recorded: base64 encode/decode CLI from
  scratch (tools 4, tok 12131+3101, cached 9412), external
  checker passed. Scorecard: 37/37 projects.
- TTY-gated color: `theme::use_color` now also requires stdout
  to be a terminal (via a pure `color_enabled` predicate:
  non-empty `NO_COLOR` disables per no-color.org, empty
  `NO_COLOR=` does not, `TERM=dumb` disables), so piped/logged
  output stays plain text instead of carrying ANSI escapes
  downstream (benchmarks already set NO_COLOR; ad-hoc pipes
  and log files now stay clean too, while interactive TTYs
  keep full color). Test `color_enabled_matrix`; 87 tests
  green. Live proof: piped doctor has no escapes, pty doctor
  (script) is colored. Dogfood cycle 33 recorded: paragraph
  wrapper CLI from scratch (tools 5, tok 17728+5319, cached
  14392), external checker passed. Scorecard: 34/34 projects.
- Clamped numeric budgets: `max_turns` is capped at 200 and
  `shell_timeout` at 600s in `Config::set` (floors of 1 kept,
  unparseable values keep the current setting), so no config
  source — repo file, env typo, or CLI — can create a
  100,000-turn runaway loop or an effectively unbounded shell
  hang. Doctor shows effective values. Test
  `numeric_budgets_are_clamped`; 84 tests green. Dogfood
  cycle 31 recorded: bookmark manager CLI from scratch
  (tools 5, tok 18995+4160, cached 15288), external checker
  passed. Scorecard: 32/32 projects.
- Sandbox symlink hardening (CWE-22): `resolve_inside` now
  canonicalizes the existing ancestor of the target and requires
  it under the canonical workspace, so symlinks inside the jail
  cannot read/write outside it (lexical checks alone allowed
  symlink-file and symlink-dir escapes); `walk_files` never
  descends into symlinked dirs and `grep` never reads through
  symlinked files. Nonexistent paths keep the lexical result.
  Tests `rejects_symlink_escape` +
  `grep_does_not_follow_symlinks_outside_workspace`; 72 tests
  green. Live REPL proof: `read link.txt` refused, `grep
  TOPSECRET` found nothing through links, real files unaffected.
  Dogfood cycle 18 recorded: number-base converter CLI from
  scratch (tools 7, tok 29877+8628, cached 24096), external
  checker passed. Scorecard: 19/19 projects.
- Retryable provider body failures: response reading/parsing
  was extracted to `parse_chat_response` and integrated into
  the retry loop — invalid JSON, truncated reads, and
  provider-error payloads on HTTP 200 now consume the same
  bounded retry budget (1s/4s) instead of escaping via `?`
  and killing the turn on first transient damage. Deterministic
  status errors still fail fast (cycle 12 policy). Test
  `parse_chat_response_handles_valid_invalid_and_error_bodies`;
  72 tests green. Dogfood cycle 19 recorded: duplicate-file
  finder CLI from scratch (tools 4, tok 12410+3775, cached
  9540), external checker passed. Scorecard: 20/20 projects.
- Official SWE-bench Lite subset (no-Docker): Autobuild
  **58/177 resolved**; same-model frontier CLI **58/175 on
  the shared 160** (cohorts: 3/9 parity, 6/11 vs 4/11, 5/10 vs
  5/10, 3/10 vs 3/10, 2/12 vs 3/12 scored, 2/15 vs 3/15,
  4/15 vs 4/15, 4/15 vs 7/15, 5/15 vs 4/15, 6/15 vs 4/15,
  7/15 vs 5/15, cohort-11 5/15 vs 6/15, cohort-12 6/15 vs
  7/15; frontier CLI faster per instance where both resolved).
  Live-found loop fixes: keyword
  pre-retrieval, hard exploration budget incl. exploratory shell,
  verification reminders, paged reads, empty-reply retry, tool-output
  compaction, token/cost accounting. See docs/OFFICIAL.md.
- Variance repeats begun: sympy-24909 trial-2 confirms consistency
  (Autobuild 0/2, frontier CLI 2/2). Cohort-3 (10) drawn and completed
  (3/10 each). Repeat subset (5 instances × 2 trials): Autobuild
  stable across trials (subset 9/13), frontier CLI 6/13 with flips
  on 3/5 instances (7993 and 24213 still 1/3 after trial 3).
  Cohort-7 flip repeats: Autobuild 3/10 trials, frontier CLI 7/10;
  trial-3 flips dead-even the 10-instance subset at 13/26 trials each.
  Cohort-8 flip repeats: Autobuild 3/8 trials, frontier CLI 2/8;
  trial-3 dead-evens them at 4/12 trials each. Cohort-9 flip
  repeats: Autobuild 6/8 trials, frontier CLI 3/8; trial-3 makes
  them 10/12 vs 7/12. Cohort-10 flip repeats dead-even at 4/8 trials
  each; t3 makes cohort-10 flips 6/12 vs 7/12 trials (AB/CX).
  Cohort-10 flips dead-even 4/8 trials each (t3: AB 6/12, CX 7/12).
  Flipped-instance repeats recorded in OFFICIAL.md.
- Cohort-12 (15 pre-registered instances, relaxed django caps)
  merged append-only: Autobuild 6/15 resolved, frontier CLI 7/15;
  sphinx-7686's first Autobuild run hit the 600s agent timeout
  (0 tool calls) and was rerun alone with a 900s timeout (84.8s,
  still unresolved).
- Cohort-12 flip repeats (trial 2): django-11742/11630
  Autobuild 0/2, frontier CLI 2/2; django-11583 2/2 each;
  django-11283 dead even (0/2 each).
- Cohort-12 flip repeats trial 3: django-11742/11630 Autobuild
  0/3 (final 0/3), frontier CLI 3/3 (final 3/3); django-11583
  3/3 each (final 3/3); django-11283 Autobuild 0/3, frontier
  CLI 1/3; django-11179 Autobuild 3/3, frontier CLI 1/3.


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
