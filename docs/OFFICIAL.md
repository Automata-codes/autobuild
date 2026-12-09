# Official SWE-bench Lite subset — protocol & results

## Probe (this machine, measured)
- Docker: **not installed** (re-probed: no docker/podman/nerdctl/dockerd
  binaries, no socket, `sudo` requires a password) → official Docker
  harness cannot run here; installing it is blocked on sudo access.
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
`--strict` exits 1 unless every selected instance resolved
(default: exit 0); records are persisted incrementally either way,
so an interrupted strict run keeps completed instances.
Instances selected from the official Lite parquet, Python-3.10-era,
small F2P sets, one+ per light repo (pytest / sympy / pylint).
Model for both agents: `stealth/tinsel-alpha` (OpenRouter; currently
listed at $0 pricing — recorded cost $0.00, token counts are real).

## Results (records in `benchmarks/results/official.json`, regenerated into `comparison.md`)

Autobuild: **58/176 resolved** (95% Wilson CI 26%-40%; 15,334.5s, ~20.33M tokens, $0;
177 trial-1 records, sphinx-7686's superseded 600s timeout excluded
from the rate by compare.py's (agent, instance) dedupe, last record
winning; 3 setup infra-fails on C-extension repos needing Python.h).
Codex (same model): **58/175 resolved** (95% Wilson CI 27%-40%) on shared instances (10,244.6s,
~78.84M tokens by its own counter — accounting differs, see below).
Shared 160: **Autobuild 52/160 vs Codex 51/160** (95% Wilson CIs 26%-40% vs 25%-39%). By cohort:
original nine parity 3/9 each; fresh-eleven Autobuild 6/11 vs
Codex 4/11; cohort-2 parity 5/10 each; cohort-3 parity 3/10 each;
cohort-4 Autobuild 2/12 vs Codex 3/12 scored (3 shared infra-fails);
cohort-5 Autobuild 2/15 vs Codex 3/15; cohort-6 parity 4/15 each;
cohort-7 Autobuild 4/15 vs Codex 7/15; cohort-8 Autobuild 5/15 vs
Codex 4/15; cohort-9 Autobuild 6/15 vs Codex 4/15; cohort-10
Autobuild 7/15 vs Codex 5/15; cohort-11 Autobuild 5/15 vs
Codex 6/15; cohort-12 Autobuild 6/15 vs Codex 7/15
(sphinx-7686's 600s timeout record superseded by a 84.8s
retry). 95% Wilson intervals are published in comparison.md —
they overlap substantially, so parity at this n is the honest
headline, not superiority (for either agent).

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
| Autobuild | sympy__sympy-23262 | **True** | 67.2 | 22 | 141,391 | 627 B |
| Autobuild | sympy__sympy-23191 | False (empty patch) | 61.5 | 22 | 128,117 | 0 B |
| Autobuild | sympy__sympy-23117 | **True** | 44.5 | 21 | 147,536 | 1,510 B |
| Autobuild | pytest-dev__pytest-9359 | False (F2P) | 50.2 | 16 | 121,509 | 1,582 B |
| Autobuild | pytest-dev__pytest-8906 | False (F2P) | 70.4 | 21 | 108,999 | 1,767 B |
| Autobuild | pylint-dev__pylint-6506 | False (F2P) | 71.5 | 25 | 134,361 | 1,409 B |
| Autobuild | pylint-dev__pylint-5859 | **True** | 94.5 | 26 | 84,242 | 652 B |
| Autobuild | django__django-17051 | **True** | 29.1 | 20 | 143,705 | 1,496 B |
| Autobuild | sphinx-doc__sphinx-11445 | **True** | 80.1 | 22 | 107,417 | 451 B |
| Codex | sympy__sympy-24066 | **True** | 53.0 | n/r | 280,773* | 919 B |
| Codex | sympy__sympy-23262 | **True** | 103.7 | n/r | 1,215,810* | 936 B |
| Codex | sympy__sympy-23191 | False (empty patch) | 75.0 | n/r | 403,918* | 0 B |
| Codex | sympy__sympy-23117 | False (empty patch) | 100.7 | n/r | 524,647* | 0 B |
| Codex | pytest-dev__pytest-9359 | False (F2P) | 65.0 | n/r | 422,201* | 941 B |
| Codex | pytest-dev__pytest-8906 | False (F2P) | 35.8 | n/r | 297,616* | 1,791 B |
| Codex | pylint-dev__pylint-6506 | **True** | 70.3 | n/r | 443,524* | 717 B |
| Codex | pylint-dev__pylint-5859 | **True** | 41.3 | n/r | 210,548* | 666 B |
| Codex | django__django-17087 | False (empty patch) | 46.9 | n/r | 315,406* | 0 B |
| Codex | django__django-17051 | False (empty patch) | 5.2 | n/r | 27,908* | 0 B |
| Codex | sphinx-doc__sphinx-11445 | False (empty patch) | 26.9 | n/r | 141,962* | 0 B |

*Codex's own "tokens used" counter — different accounting, not
directly comparable to Autobuild's prompt+completion split.
On the shared 160: **Autobuild 52/160 vs Codex 51/160**.
Original nine were parity (3/9 each, Codex faster there); fresh
eleven went Autobuild 6/11 vs Codex 4/11; cohort-2/3 were parity
(5/10, 3/10 each); cohort-4 went Autobuild 2/12 vs Codex 3/12
scored (3 shared setup infra-fails); cohort-5 went 2/15 vs 3/15;
cohort-6 parity 4/15 each; cohort-7 went Autobuild 4/15 vs
Codex 7/15; cohort-8 went Autobuild 5/15 vs Codex 4/15; cohort-9
went Autobuild 6/15 vs Codex 4/15; cohort-10 went Autobuild
7/15 vs Codex 5/15; cohort-11 went Autobuild 5/15 vs Codex 6/15.
Codex remains faster per instance and smaller-patched where both
resolved (pylint-7993). Wilson 95% intervals (comparison.md) overlap
substantially — suggestive, not proof of superiority. Both
agents produced empty patches on pytest-11148. Instance #31
(requests-3362, 2016-era) Autobuild-only: unresolved, empty patch.

Autobuild re-runs on sympy-24909/pytest-11148 with the shell-exploration
budget (and later empty-reply compaction) still failed (F2P / empty
patch): on pytest-11148 the model returned repeated empty replies
(227 completion tokens in 20 turns) despite compaction nudges.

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

## Fresh cohorts (same selection rules, relaxed era/F2P caps)
Cohort 1 (11): Autobuild 6/11, Codex 4/11.
Cohort 2 (10: sympy-22840/22714/22005/21847, django-16910/16873,
sphinx-10451, pytest-8365/7432, pylint-7080): **5/10 each** —
Autobuild unique: sympy-21847; Codex unique: sympy-22840; both
resolved sympy-22714/22005, django-16873, sphinx-10451.
Per-instance rows for both cohorts are in comparison.md (generated
from official.json). Django eval uses `tests/runtests.py` label
conversion (generic pytest rc=4 even for correct patches).

## Variance repeats (5-instance subset × both agents, up to trial 3)
| Instance | Autobuild trials | Codex trials |
| --- | --- | --- |
| sympy__sympy-24909 | ✗/✗ | ✓/✓ |
| pytest-dev__pytest-11148 | ✗/✗ | ✗/✗ |
| pylint-dev__pylint-7993 | ✓/✓/✓ | ✓/✗/✗ |
| sympy__sympy-24213 | ✓/✓/✓ | ✗/✓/✗ |
| django__django-17087 | ✓/✓/✓ | ✗/✓/✓ |

Subset trial totals: **Autobuild 9/13, Codex 6/13**. Autobuild was
stable on every subset instance across all trials run; Codex flipped
on 3 of 5 instances (7993: 1/3, 24213: 1/3, 17087: 2/3). Records
carry `trial: N`; headline rates above remain trial-1 per instance.
(Merge note: append-only — a rebuild-from-sources merge once dropped
the 24909 t2 records; repaired.)

Flipped-instance repeats from cohorts 4/5 (trial 2): django-16046
Autobuild ✗→✓ (1/2), Codex ✓/✓ (2/2); django-15400 Autobuild ✗/✗
(0/2), Codex ✓/✓ (2/2). Cohort-6 flips (trial 2): sympy-21171
Autobuild ✗/✗ (0/2), Codex ✓→✗ (1/2); django-14580 Autobuild ✓/✓
(2/2), Codex ✗/✗ (0/2). Cohort-7 flips (trial 2): django-13925
Autobuild ✓→✗ (1/2), Codex ✗/✗ (0/2); django-14017 Autobuild
✗→✓ (1/2), Codex ✓/✓ (2/2); django-13768 Autobuild ✗→✓ (1/2),
Codex ✓/✓ (2/2); django-13757 Autobuild ✗/✗ (0/2), Codex ✓/✓
(2/2); sympy-20639 Autobuild ✗/✗ (0/2), Codex ✓→✗ (1/2).
Cohort-7 flip trials: Autobuild 3/10, Codex 7/10. Cohort-8 flips
(trial 2): django-13658 Autobuild ✓/✓ (2/2), Codex ✗/✗ (0/2);
sphinx-8713 Autobuild ✓→✗ (1/2), Codex ✗/✗ (0/2); django-13448
Autobuild ✗/✗ (0/2), Codex ✓→✗ (1/2); sympy-20322 Autobuild ✗/✗
(0/2), Codex ✓→✗ (1/2). Cohort-8 flip trials after t2: Autobuild
3/8, Codex 2/8. Trial 3: Autobuild resolves only django-13658
(→3/3; 8713→1/3, 13448/20322 stay 0/3 — final 4/12); Codex resolves
django-13658 + django-13448 (→1/3 and 2/3; 8713 stays 0/3,
20322→1/3 — final 4/12). Dead even again.
Trial 3 on cohort-7 flips: Autobuild resolved only django-13768
(→2/3; 13925/14017 stay 1/3, 13757/20639 stay 0/3 — final 4/15);
Codex resolved none (14017/13768/13757 →2/3 each, 20639 →1/3,
13925 stays 0/3 — final 7/15). Combined 10-instance repeat subset
(26 trials each): **dead even 13/26 vs 13/26**. One Autobuild
trial hit upstream HTTP 429 (free shared pool) and was retried
successfully into a real run.

Cohort-9 flips (trial 2): django-12983 Autobuild ✓/✓ (2/2), Codex
✗/✗ (0/2); django-12908 Autobuild ✓/✓ (2/2), Codex ✗→✓ (1/2);
sympy-19487 Autobuild ✓/✓ (2/2), Codex ✗→✓ (1/2); django-12856
Autobuild ✗/✗ (0/2), Codex ✓→✗ (1/2). Cohort-9 flip trials after
t2: Autobuild 6/8, Codex 3/8. Cohort-11 sole flip django-11848 trial-2:
Autobuild ✗ (0/2), Codex ✓ (2/2). Trial 3: Autobuild resolves
django-12983 (→3/3, patch landed before a 600s agent timeout),
django-12908 (→3/3), sympy-19487 (→3/3), django-12856 (→1/3) —
final Autobuild 10/12; Codex resolves django-12908/19487/12856
(→2/3 each) and django-12983 (→1/3) — final Codex 7/12.
Cohort-10 flips (trial 2): django-12708 Autobuild ✓→✗ (1/2),
Codex ✗/✗ (0/2); django-12700 Autobuild ✓→✗ (1/2), Codex ✗→✓
(1/2); django-12453 Autobuild ✓/✓ (2/2), Codex ✗→✓ (1/2);
django-12308 Autobuild ✗/✗ (0/2), Codex ✓/✓ (2/2). Cohort-10
flip trials after t2: dead even 4/8 each. Trial 3 completes the
flips: Autobuild resolves django-12700/12453 (finals: 12708 1/3,
12700 2/3, 12453 3/3, 12308 0/3 — 6/12); Codex resolves
django-12708/12700/12308 (finals: 1/3, 2/3, 1/3, 3/3 — 7/12).
Cohort-12 flips (trial 2): django-11742 Autobuild 0/2,
frontier CLI 2/2; django-11630 Autobuild 0/2,
frontier CLI 2/2; django-11583 Autobuild 2/2, frontier CLI
2/2; django-11283 dead even (0/2 each); django-11179 Autobuild
2/2, frontier CLI 2/2.
Trial 3 finals: django-11742/11630 Autobuild 0/3,
frontier CLI 3/3; django-11583 3/3 each;
django-11283 Autobuild 0/3, frontier CLI 1/3;
django-11179 Autobuild 3/3, frontier CLI 1/3.


## Cohort 3 (complete, both agents)
10 instances (pytest/pylint pools exhausted, so sympy/django/sphinx
fill): **3/10 each**. Autobuild unique: sympy-21627; Codex unique:
django-16408; both resolved sympy-21614, sphinx-10325. Per-instance
rows are in comparison.md (generated from official.json).

## Cohort 4 (complete, both agents)
Pre-registered 15 (django×11, matplotlib×2, sklearn×1, seaborn×1;
sympy/sphinx pools exhausted under caps). Autobuild 2/12 scored,
Codex 3/12 scored; matplotlib×2 + sklearn infra-failed setup for
both (C++ build needs Python.h; sudo unavailable). Autobuild
resolved django-16139 + django-15851; Codex resolved those two
plus django-16046. Per-instance rows are
in comparison.md (generated from official.json).

## Cohort 5 (complete, both agents)
Pre-registered 15 (django×14 + flask×1; other pools exhausted):
Autobuild 2/15 (django-15388, django-15320), Codex 3/15
(django-15400, django-15388, django-15320). Per-instance rows are
in comparison.md (generated from official.json).

## Cohort 6 (complete, both agents)
Pre-registered 15 (rules fixed before runs): **4/15 each**.
Autobuild resolved django-14915/14580, sympy-21379/21055; Codex
resolved django-14915, sympy-21379/21171/21055. Per-instance rows
are in comparison.md (generated from official.json).

## Cohort 7 (complete, both agents)
Pre-registered 15 (django×12, sympy×3; rules fixed before runs):
Autobuild 4/15 (django-13933/13925, sympy-20590/20442), Codex
7/15 (django-14017/13933/13768/13757, sympy-20639/20590/20442).
Per-instance rows are in comparison.md (generated from official.json).

## Cohort 8 (complete, both agents)
Pre-registered 15 (django×9, sympy×3, sphinx×3; rules fixed before
runs): Autobuild 5/15 (django-13658/13590, sympy-20212/20154,
sphinx-8713), Codex 4/15 (django-13590/13448, sympy-20322/20154).
Note: Codex django-13448 first attempt infra-failed at test-patch
apply (empty __init__ files have no +++ line) — runner fixed to
parse diff headers and the rerun resolved. Per-instance rows are
in comparison.md (generated from official.json).

## Cohort 9 (complete, both agents)
Pre-registered 15 (rules fixed before runs): Autobuild 6/15
(django-13230/13158/12983/12908/12747, sympy-19487), Codex 4/15
(django-13230/13158/12856/12747). Autobuild-only: django-12983/
12908, sympy-19487. Codex-only: django-12856. Per-instance rows
are in comparison.md (generated from official.json).

## Cohort 10 (complete, both agents)
Pre-registered 15 (rules fixed before runs): Autobuild 7/15
(django-12708/12700/12497/12453/12286, sympy-19254/18835),
Codex 5/15 (django-12497/12308/12286, sympy-19254/18835).
Autobuild-only: django-12708/12700/12453. Codex-only: django-12308.
Per-instance rows are in comparison.md (generated from official.json).

## Cohort 11 (complete, both agents)
Pre-registered 15 (django×10 relaxed-fill, sympy×3, sphinx×2):
Autobuild 5/15 (django-12184/11964/11815, sympy-18621/18532),
Codex 6/15 (django-12184/11964/11848/11815, sympy-18621/18532).
Codex-only flip: django-11848. Per-instance rows are in
comparison.md (generated from official.json).

## Cohort 12 (pre-registered, runs queued)
Rules fixed before runs: django×12, sympy×1, sphinx×1 + django
fill×1 = 15; F2P 1..25, statement <30000 chars, created
≥2019-01-01, newest first per repo, excluding every previously
attempted instance. Drawn: django-11742/11630/11620/11583/11564/
11422/11283/11179/11133/11099/11049/11039/11019, sympy-18199,
sphinx-7686.

## Next loop targets
Trial-2 repeat on the cohort-11 flip (django-11848, both agents);
cohort-12 drawn by the same pre-registered rules; Claude Code/Kimi
only if installs/accounts appear; paid-model cost run when pricing
is non-zero.
