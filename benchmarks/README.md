# Autobuild benchmarks

Original, SWE-bench-*style* tasks (isolated workspace → agent run →
external checker → pass/time). The agent never sees the checkers, and
nothing in `src/` is tuned to specific tasks — improvements land in the
generic loop, tools (ACI), prompts, or budgets only, then the whole
suite re-runs. That outer eval loop is the point: Anthropic's agent
research and the SWE-bench family both converge on *measure, fix the
interface, re-measure*.

## Tasks

| ID | Class | Skill exercised |
| --- | --- | --- |
| `fix-average` | bugfix | read → minimal edit → verify |
| `add-slugify` | feature | implement from spec + examples |
| `csv-totals` | data/scripting | create program + run it |
| `readme-from-code` | docs | code reading → complete docs |
| `project-scaffold` | scaffold | multi-file creation (hidden dir) |

## Run

```bash
cargo build --release --features http
AUTOBUILD_API_KEY=... python3 benchmarks/run_bench.py --strict
# offline sanity (mock provider cannot do general tasks; expect fails):
python3 benchmarks/run_bench.py --provider mock --model autobuild-auto --tasks fix-average
```

Results land in `benchmarks/results/latest.json` (key redacted).
Limitations: tasks are small/local by design for a fast inner loop;
SWE-bench-style real-issue suites are the outer validation when a
task set + Docker environment is-provisioned.
