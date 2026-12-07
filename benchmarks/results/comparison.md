# Autobuild benchmark comparison

Original standardized-style tasks (SWE-bench/terminal-bench methodology:
isolated workspace → agent run → external checker). Frontier CLIs are
scored only where installs/accounts permit — see docs/OFFICIAL.md.

| Config | Pass | Mean s | Mean tools | Tool errors |
| --- | --- | --- | --- | --- |
| Autobuild full loop — suite v2 (4 tasks) | 4/4 (100%) | 9.5 | 7.8 | 0 |
| Autobuild full loop — full suite (9 tasks) | 9/9 (100%) | 7.4 | 6.1 | 0 |
| Ablation: max_turns=1, loop off — v2 (4) | 0/4 (0%) | 1.2 | 1.0 | 0 |
| Baseline: offline mock provider — v2 (4) | 0/4 (0%) | 0.0 | 0.0 | 0 |
| Baseline: offline mock provider — v1 subset (2) | 0/2 (0%) | 0.0 | 0.0 | 0 |

## Full suite detail (latest.json)

| Task | Result | Seconds | Tools | Errors |
| --- | --- | --- | --- | --- |
| add-slugify | PASS | 8.3 | 4 | 0 |
| csv-totals | PASS | 5.0 | 4 | 0 |
| duration-parser | PASS | 10.2 | 6 | 0 |
| fix-average | PASS | 5.2 | 4 | 0 |
| multifile-bugfix | PASS | 5.5 | 8 | 0 |
| project-scaffold | PASS | 4.2 | 7 | 0 |
| readme-from-code | PASS | 6.3 | 5 | 0 |
| rust-bugfix | PASS | 13.2 | 8 | 0 |
| terminal-fix-script | PASS | 8.7 | 9 | 0 |

## Official SWE-bench Lite subset (no-Docker protocol)

| Agent | Instance | Resolved | Agent s | Tools | Tokens | Cost $ | Patch B |
| --- | --- | --- | --- | --- | --- | --- | --- |
| autobuild | django__django-17087 | True | 40.0 | 23 | 145237 | 0.0 | 616 |
| autobuild | psf__requests-3362 | False | 80.9 | 20 | 108389 | 0.0 | 0 |
| autobuild | pylint-dev__pylint-7114 | False | 52.3 | 13 | 62375 | 0.0 | 0 |
| autobuild | pylint-dev__pylint-7228 | False | 33.6 | 24 | 104137 | 0.0 | 2371 |
| autobuild | pylint-dev__pylint-7993 | True | 104.6 | 18 | 108866 | 0.0 | 4630 |
| autobuild | pytest-dev__pytest-11143 | False | 50.8 | 20 | 137943 | 0.0 | 557 |
| autobuild | pytest-dev__pytest-11148 | False | 138.6 | 11 | 105961 | 0.0 | 0 |
| autobuild | sympy__sympy-24066 | False | 93.4 | 18 | 75323 | 0.0 | 0 |
| autobuild | sympy__sympy-24102 | False | 53.8 | 21 | 135837 | 0.0 | 468 |
| autobuild | sympy__sympy-24152 | True | 93.9 | 8 | 51669 | 0.0 | 932 |
| autobuild | sympy__sympy-24213 | True | 39.8 | 20 | 144931 | 0.0 | 691 |
| autobuild | sympy__sympy-24909 | False | 89.6 | 19 | 103060 | 0.0 | 1607 |
| codex | pylint-dev__pylint-7114 | False | 97.0 | 0 | 1021772 | 0 | 0 |
| codex | pylint-dev__pylint-7228 | True | 60.7 | 0 | 668072 | 0 | 1898 |
| codex | pylint-dev__pylint-7993 | True | 61.7 | 0 | 357138 | 0 | 584 |
| codex | pytest-dev__pytest-11143 | False | 49.7 | 0 | 248142 | 0 | 0 |
| codex | pytest-dev__pytest-11148 | False | 42.2 | 0 | 335863 | 0 | 0 |
| codex | sympy__sympy-24102 | False | 152.3 | 0 | 836647 | 0 | 0 |
| codex | sympy__sympy-24152 | False | 85.9 | 0 | 268294 | 0 | 0 |
| codex | sympy__sympy-24213 | False | 54.6 | 0 | 483103 | 0 | 0 |
| codex | sympy__sympy-24909 | True | 62.9 | 0 | 451311 | 0 | 1054 |

See docs/OFFICIAL.md for protocol, probe results and analysis.
