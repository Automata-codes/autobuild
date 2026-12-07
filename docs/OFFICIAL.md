# Official SWE-bench Lite subset — protocol & results

## Probe (this machine, measured)
- Docker: **not installed** → official Docker harness cannot run here.
  Protocol below mirrors its semantics without Docker (isolated clone +
  venv per instance, gold/test patches never shown to the agent).
- Python: 3.10.12 system; no `pip`/`python3-venv` → envs via `uv`.
- Codex CLI: **0.174.0 installed** (`~/.local/bin/codex`, not logged in).
  Head-to-head possible via isolated `CODEX_HOME` + custom provider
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
Instances selected from the official Lite parquet (Python-3.10-era,
small F2P sets): pytest-11148, sympy-24909, pylint-7993.
Model for both agents: `stealth/tinsel-alpha` (OpenRouter; current
listed pricing $0 — recorded cost is therefore $0.00, tokens are real).

## Results (also in `benchmarks/results/official.json` / `comparison.md`)

| Agent | Instance | Resolved | Agent s | Tools | Tokens | Patch |
| --- | --- | --- | --- | --- | --- | --- |
| Autobuild | sympy__sympy-24909 | False (F2P fail, P2P pass) | 49.4 | 21 | 124,131 | 1,317 B |
| Autobuild | pytest-dev__pytest-11148 | False (empty patch) | 104.0 | 15 | 160,316 | 0 B |
| Autobuild | pylint-dev__pylint-7993 | **True** | 104.6 | 18 | 108,866 | 4,630 B |
| Codex (same model) | pylint-dev__pylint-7993 | **True** | 61.7 | n/r | 357,138 (its counter) | 584 B |

Autobuild official subset: **1/3 resolved**. On the shared instance
both resolved; Codex was faster (61.7s vs 104.6s) with a far smaller
patch (one-line regex fix vs Autobuild's Formatter rewrite) — Codex
won that head-to-head on time/patch-size. Its token counter (357k,
different accounting) is not directly comparable to Autobuild's
prompt+completion split.

## Failure analysis → generic fixes already landed from these runs
- Exploration without editing (sympy/pytest): keyword pre-retrieval,
  mechanical budget reminders at turns 4/9, verification reminder at 12.
- Interpreter hunting via shell: venv on agent `PATH`.
- Empty model reply terminating the task: retry nudge in-loop.
- Large files forcing shell `sed`: paged `read_file(offset=…)`.
- Prompt-token growth (179k→124k on sympy after compaction):
  tool-result cap 6KB + older tool outputs compacted to 240 chars.
- Eval tooling gaps found & fixed: checker `PYTHONPATH`, missing
  `pytest` in venv, pre-PEP660 editable fallback.

## Next loop targets
Codex head-to-head on sympy-24909 + pytest-11148 (same protocol);
larger Lite subset (10+) once env-setup success is routine; Claude
Code/Kimi only if installs/accounts become available.
