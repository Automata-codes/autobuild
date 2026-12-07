#!/usr/bin/env python3
"""Publish comparative benchmark results from run_bench.py result files.

Reads results/*.json produced by separate harness runs (full loop,
ablations, mock baseline) and writes results/comparison.md + .json.
Frontier commercial coding agents are NOT scored here:
no installs/accounts for them exist in this environment, and inventing
their numbers would be fabrication. The honest comparison available
today is full-loop vs loop-off ablation vs no-model baseline on the
same standardized-style tasks; official SWE-bench instances are the
queued outer validation.
"""
import json
from pathlib import Path

RESULTS = Path(__file__).resolve().parent / "results"
CONFIGS = [
    ("Autobuild full loop — suite v2 (4 tasks)", "v2-real.json"),
    ("Autobuild full loop — full suite (9 tasks)", "latest.json"),
    ("Ablation: max_turns=1, loop off — v2 (4)", "v2-max1.json"),
    ("Baseline: offline mock provider — v2 (4)", "v2-mock.json"),
    ("Baseline: offline mock provider — v1 subset (2)", "mock-baseline.json"),
]


def load(name):
    path = RESULTS / name
    return json.loads(path.read_text()) if path.exists() else None


def main():
    rows, detail = [], {}
    for label, fname in CONFIGS:
        data = load(fname)
        if not data:
            continue
        rows.append({
            "config": label,
            "provider": data.get("provider"),
            "model": data.get("model"),
            "passed": data["passed"],
            "total": data["total"],
            "pass_rate": data["pass_rate"],
            "mean_seconds": data["mean_seconds"],
            "mean_tool_calls": data.get("mean_tool_calls", 0),
            "total_tool_errors": data.get("total_tool_errors", 0),
            "max_turns": data.get("max_turns"),
        })
        detail[label] = [
            {"task": r["task"], "pass": r["pass"], "seconds": r["seconds"],
             "tool_calls": r.get("tool_calls", 0), "tool_errors": r.get("tool_errors", 0)}
            for r in data["results"]
        ]

    full = load("latest.json")
    lines = [
        "# Autobuild benchmark comparison",
        "",
        "Original standardized-style tasks (SWE-bench/terminal-bench methodology:",
        "isolated workspace → agent run → external checker). Frontier agents are",
        "not scored — see compare.py docstring for why, and the queued next step.",
        "",
        "| Config | Pass | Mean s | Mean tools | Tool errors |",
        "| --- | --- | --- | --- | --- |",
    ]
    for r in rows:
        lines.append(
            f"| {r['config']} | {r['passed']}/{r['total']} ({r['pass_rate']:.0%}) "
            f"| {r['mean_seconds']} | {r['mean_tool_calls']} | {r['total_tool_errors']} |"
        )
    if full:
        lines += ["", "## Full suite detail (latest.json)", "",
                  "| Task | Result | Seconds | Tools | Errors |", "| --- | --- | --- | --- | --- |"]
        for r in detail.get("Autobuild full loop — full suite (9 tasks)", []):
            lines.append(f"| {r['task']} | {'PASS' if r['pass'] else 'FAIL'} | {r['seconds']} | {r['tool_calls']} | {r['tool_errors']} |")
    text = "\n".join(lines) + "\n"
    (RESULTS / "comparison.md").write_text(text)
    (RESULTS / "comparison.json").write_text(json.dumps({"rows": rows, "detail": detail}, indent=2))
    print(text)


if __name__ == "__main__":
    main()
