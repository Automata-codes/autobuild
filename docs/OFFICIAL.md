# Official SWE-bench Lite subset — protocol & results

## Probe (this machine, measured)
- Docker: **not installed** → official Docker harness cannot run here.
  Protocol below mirrors its semantics without Docker (isolated clone +
  venv per instance, gold/test patches never shown to the agent).
- Python: 3.10.12 system; no `pip`/`python3-venv` → envs via `uv`.
- Codex CLI: **0.174.0 installed** (`codex exec`, not logged in).
  Head-to-head via isolated `CODEX_HOME` + custom provider
  (`wire_api = "responses"`, OpenRouter, env key) — same model for both.
- Claude Code / Kimi CLI: **not installed, no accounts/keys** → cannot
  be scored here. Blocked on those credentials specifically; not faked.

## Protocol (`benchmarks/run_official.py`)
Clone repo @ `base_commit` → `uv` venv + editable install (fallback:
regular install + `PYTHONPATH=<repo>` for pre-PEP660-era repos like
pylint 2.15) → agent sees **problem_statement only** → capture
`git diff` patch → eval resets repo, applies agent patch, resets
test-patch files to base, applies official `test_patch`, runs
FAIL_TO_PASS, then sampled PASS_TO_PASS (≤10). Resolved = F2P ∧ P2P.
Instances selected from the official Lite parquet, Python-3.10-era,
small F2P sets, one+ per light repo (pytest / sympy / pylint).
Model for both agents: `stealth/tinsel-alpha` (OpenRouter; currently
listed at $0 pricing — recorded cost $0.00, token counts are real).

## Results (records in `benchmarks/results/official.json`, regenerated into `comparison.md`)

Autobuild: **4/12 resolved** (871.3s agent time, ~1.28M tokens, $0;
10 original-selection + 2 of the fresh cohort below).
Codex (same model, shared 9 instances): **3/9 resolved** (667.0s,
~4.67M tokens by its own counter — accounting differs, see below).
Shared-nine parity: **3/9 vs 3/9**.

| Agent | Instance | Resolved | Agent s | Tools | Tokens | Patch |
| --- | --- | --- | --- | --- | --- | --- |
| Autobuild | pylint-dev__pylint-7993 | **True** | 104.6 | 18 | 108,866 | 4,630 B |
| Autobuild | sympy__sympy-24213 | **True** | 39.8 | 20 | 144,931 | 691 B |
| Autobuild | sympy__sympy-24152 | **True** | 93.9 | 8 | 51,669 | 932 B |
| Autobuild | sympy__sympy-24909 | False (F2P) | 101.5 | 22 | 136,279 | 1,462 B |
| Autobuild | sympy__sympy-24102 | False (F2P) | 53.8 | 21 | 135,837 | 468 B |
| Autobuild | pylint-dev__pylint-7228 | False (F2P) | 33.6 | 24 | 104,137 | 2,371 B |
| Autobuild | pylint-dev__pylint-7114 | False (empty patch) | 52.3 | 13 | 62,375 | 0 B |
| Autobuild | pytest-dev__pytest-11143 | False (F2P) | 50.8 | 20 | 137,943 | 557 B |
| Autobuild | pytest-dev__pytest-11148 | False (empty patch) | 183.8 | 9 | 187,381 | 0 B |
| Autobuild | psf__requests-3362 | False (empty patch) | 80.9 | 20 | 108,389 | 0 B |
| Autobuild | django__django-17087 | **True** | 40.0 | 23 | 145,237 | 616 B |
| Autobuild | sympy__sympy-24066 | False (empty patch) | 93.4 | 18 | 75,323 | 0 B |
| Codex | pylint-dev__pylint-7993 | **True** | 61.7 | n/r | 357,138* | 584 B |
| Codex | sympy__sympy-24909 | **True** | 62.9 | n/r | 451,311* | 1,054 B |
| Codex | pytest-dev__pytest-11148 | False (empty patch) | 42.2 | n/r | 335,863* | 0 B |
| Codex | sympy__sympy-24213 | False (empty patch) | 54.6 | n/r | 483,103* | 0 B |
| Codex | sympy__sympy-24152 | False (empty patch) | 85.9 | n/r | 268,294* | 0 B |
| Codex | pylint-dev__pylint-7228 | **True** | 60.7 | n/r | 668,072* | 1,898 B |
| Codex | sympy__sympy-24102 | False (empty patch) | 152.3 | n/r | 836,647* | 0 B |
| Codex | pytest-dev__pytest-11143 | False (empty patch) | 49.7 | n/r | 248,142* | 0 B |
| Codex | pylint-dev__pylint-7114 | False (empty patch) | 97.0 | n/r | 1,021,772* | 0 B |

*Codex's own "tokens used" counter — different accounting, not
directly comparable to Autobuild's prompt+completion split.
On the shared nine: **Codex 3/9 vs Autobuild 3/9** — parity on
pass rate, Codex faster overall (667s vs 714s on shared nine) and
smaller-patched where both resolved (pylint-7993). Notably Autobuild
resolved sympy-24213/24152 where Codex returned empty patches, and
Codex resolved sympy-24909/pylint-7228 where Autobuild failed —
different failure modes, same score. Both agents produced empty
patches on pytest-11148. Instance #10 (requests-3362, 2016-era)
Autobuild-only: unresolved, empty patch after import-probe repair.

Autobuild re-runs on sympy-24909/pytest-11148 with the shell-exploration
budget still failed (F2P / empty patch): on pytest-11148 the model
returned repeated empty replies (239 completion tokens in 20 turns) —
next loop target is aggressive compaction on empty replies.

Note on run order: records are the latest run per instance; loop
fixes landed mid-campaign (compaction/retrieval/paged reads before
expansion instances, exploratory-shell budget before the final
sympy-24909/pytest-11148 re-runs in the table above).

## Failure analysis → generic fixes landed from these runs
- Exploration without editing: keyword pre-retrieval, budget reminders
  (turn ≥4, every turn), hard read-only budget (8 calls incl.
  exploratory shell `cat/sed/grep`) refusing further reads until an
  edit, verification reminder at turn 12.
- Interpreter hunting via shell: venv on agent `PATH`.
- Empty model reply terminating the task: retry nudge in-loop.
- Large files forcing shell `sed`: paged `read_file(offset=…)`.
- Prompt-token growth: tool-result cap 6KB + older outputs compacted.
- Eval/tooling gaps: checker `PYTHONPATH`, missing `pytest` in venv,
  pre-PEP660 editable fallback, bare test-id resolution, import-probe
  repair for under-declared era deps (requests-3362).
- Provider HTTP 400 after a malformed tool call (pylint-7114): fixed by
  sanitising re-sent history (JSON-object arguments, synthetic ids for
  empty ones, unnamed calls dropped) and surfacing provider error
  bodies in retry messages.

## Fresh cohort (same selection rules, relaxed era/F2P caps)
11 selected: sympy-24066 + django-17087 attempted (1 resolved);
pending: sympy-23262/23191/23117, pytest-9359/8906, pylint-6506/5859,
django-17051, sphinx-11445. Django eval uses `tests/runtests.py`
label conversion (generic pytest rc=4 even for correct patches).

## Next loop targets
Remaining 9 fresh instances (both agents); Claude Code/Kimi only if
installs or accounts become available.
