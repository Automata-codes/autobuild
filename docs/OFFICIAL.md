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

Autobuild: **3/10 resolved** (740.5s agent time, ~1.15M tokens, $0).
Codex (same model, shared 3 instances): **2/3 resolved** (166.8s).

| Agent | Instance | Resolved | Agent s | Tools | Tokens | Patch |
| --- | --- | --- | --- | --- | --- | --- |
| Autobuild | pylint-dev__pylint-7993 | **True** | 104.6 | 18 | 108,866 | 4,630 B |
| Autobuild | sympy__sympy-24213 | **True** | 39.8 | 20 | 144,931 | 691 B |
| Autobuild | sympy__sympy-24152 | **True** | 93.9 | 8 | 51,669 | 932 B |
| Autobuild | sympy__sympy-24909 | False (F2P) | 86.5 | 21 | 123,854 | 1,602 B |
| Autobuild | sympy__sympy-24102 | False (F2P) | 53.8 | 21 | 135,837 | 468 B |
| Autobuild | pylint-dev__pylint-7228 | False (F2P) | 33.6 | 24 | 104,137 | 2,371 B |
| Autobuild | pylint-dev__pylint-7114 | False (empty patch) | 52.3 | 13 | 62,375 | 0 B |
| Autobuild | pytest-dev__pytest-11143 | False (F2P) | 50.8 | 20 | 137,943 | 557 B |
| Autobuild | pytest-dev__pytest-11148 | False (empty patch) | 144.3 | 15 | 170,383 | 0 B |
| Autobuild | psf__requests-3362 | False (empty patch) | 80.9 | 20 | 108,389 | 0 B |
| Codex | pylint-dev__pylint-7993 | **True** | 61.7 | n/r | 357,138* | 584 B |
| Codex | sympy__sympy-24909 | **True** | 62.9 | n/r | 451,311* | 1,054 B |
| Codex | pytest-dev__pytest-11148 | False (empty patch) | 42.2 | n/r | 335,863* | 0 B |

*Codex's own "tokens used" counter — different accounting, not
directly comparable to Autobuild's prompt+completion split.
On the shared three: Codex 2/3 vs Autobuild 1/3; Codex was faster and
smaller-patched on pylint. Both agents produced empty patches on
pytest-11148 (hard import-machinery issue). Instance #10
(requests-3362, 2016-era) attempted after an import-probe env repair
(urllib3/chardet): still unresolved with an empty patch at capture.

Note on run order: sympy-24909/pytest-11148 Autobuild records predate
the exploratory-shell budget; the six expansion instances ran with
all budget/compaction/retrieval fixes in place (3 of those 6 resolved
sympy/pylint, plus pylint-7993 earlier = 3/9 overall).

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

## Next loop targets
Codex on the six expansion instances (shared-subset completion);
Autobuild re-runs on sympy-24909/pytest-11148 with the shell-exploration
budget; Claude Code/Kimi only if installs or accounts become available.
