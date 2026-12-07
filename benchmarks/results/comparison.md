# Autobuild benchmark comparison

Original standardized-style tasks (SWE-bench/terminal-bench methodology:
isolated workspace → agent run → external checker). Frontier agents are
not scored — see compare.py docstring for why, and the queued next step.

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
