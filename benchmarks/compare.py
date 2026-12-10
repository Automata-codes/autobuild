#!/usr/bin/env python3
"""Publish comparative benchmark results from run_bench.py result files.

Reads results/*.json produced by separate harness runs (full loop,
ablations, mock baseline) and writes results/comparison.md + .json.
Frontier commercial agents are scored only where installs/accounts
permit (Codex CLI via an isolated OpenRouter provider config, same
model — see docs/OFFICIAL.md); Claude Code/Kimi have neither here.
The self-hosted comparison is full-loop vs loop-off ablation vs
no-model baseline on identical tasks, plus the official subset.
"""
import json
import math
import os
import sys
from pathlib import Path

# Locale-independent console IO (see run_bench.py).
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace")
    except (AttributeError, ValueError):
        pass

RESULTS = Path(__file__).resolve().parent / "results"
CONFIGS = [
    ("Autobuild full loop — suite v2 (4 tasks)", "v2-real.json"),
    ("Autobuild full loop — full suite (9 tasks)", "latest.json"),
    ("Ablation: max_turns=1, loop off — v2 (4)", "v2-max1.json"),
    ("Baseline: offline mock provider — v2 (4)", "v2-mock.json"),
    ("Baseline: offline mock provider — v1 subset (2)", "mock-baseline.json"),
]


def write_atomic(path: Path, text: str) -> None:
    """Temp+fsync+rename: an interrupted regeneration never
    leaves a truncated comparison.md/.json behind."""
    tmp = path.with_name(path.name + ".tmp")
    with tmp.open("w", encoding="utf-8") as f:
        f.write(text)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


def wilson(k, n, z=1.96):
    """95% Wilson score interval for a binomial pass rate."""
    if n == 0:
        return (0.0, 0.0)
    p = k / n
    den = 1 + z * z / n
    centre = (p + z * z / (2 * n)) / den
    half = z * ((p * (1 - p) / n + z * z / (4 * n * n)) ** 0.5) / den
    return (max(0.0, centre - half), min(1.0, centre + half))


# Bounded ingest (cycles 223-224 pattern): results files
# are MB-scale; cap the read so a corrupt/hand-edited
# giant cannot exhaust memory before shape validation.
MAX_RESULTS_BYTES = 256 * 1024 * 1024


def load(name):
    path = RESULTS / name
    if not path.exists():
        return None
    try:
        with path.open("rb") as f:
            raw = f.read(MAX_RESULTS_BYTES + 1)
    except OSError as e:
        raise SystemExit(f"{path}: cannot read file: {e}")
    if len(raw) > MAX_RESULTS_BYTES:
        raise SystemExit(
            f"{path}: file exceeds {MAX_RESULTS_BYTES} bytes; refusing unbounded read"
        )
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError as e:
        raise SystemExit(f"{path}: invalid UTF-8: {e}")
    try:
        data = json.loads(text)
    except json.JSONDecodeError as e:
        raise SystemExit(f"{path}: invalid JSON: {e}")
    # Shape-check what main() dereferences, with named refusals
    # instead of AttributeError/KeyError tracebacks on a corrupt
    # or hand-edited results file (writes happen only at the end,
    # so a refusal here leaves prior outputs untouched).
    if not isinstance(data, dict):
        raise SystemExit(f"{path}: expected a JSON object")
    results = data.get("results")
    if results is not None:
        if not isinstance(results, list) or any(not isinstance(r, dict) for r in results):
            raise SystemExit(f"{path}: results must be a list of objects")
        for r in results:
            for k in ("task", "pass", "seconds"):
                if k not in r:
                    raise SystemExit(f"{path}: result record missing {k!r}")
            # Types matter to the aggregates: a string "false"
            # pass would count as a pass (truthiness), and a
            # string seconds crashed sum() with a traceback.
            if not isinstance(r["task"], str):
                raise SystemExit(f"{path}: result task must be a string")
            if not isinstance(r["pass"], bool):
                raise SystemExit(f"{path}: result pass must be a bool, got {r['pass']!r}")
            secs = r["seconds"]
            if isinstance(secs, bool) or not isinstance(secs, (int, float)) or not math.isfinite(secs) or secs < 0:
                raise SystemExit(f"{path}: result seconds must be a finite number >= 0, got {secs!r}")
            for k in ("tool_calls", "tool_errors"):
                if k in r:
                    v = r[k]
                    if isinstance(v, bool) or not isinstance(v, int) or v < 0:
                        raise SystemExit(f"{path}: result {k} must be an int >= 0, got {v!r}")
            # Token/cost fields the detail table sums (a string
            # prompt_tokens crashes that sum with a traceback)
            # and the per-task limit fields recorded since cycle
            # 427 (positive ints; mirror of run_bench limits).
            for k in ("prompt_tokens", "completion_tokens", "reasoning_tokens"):
                if k in r:
                    v = r[k]
                    if isinstance(v, bool) or not isinstance(v, int) or v < 0:
                        raise SystemExit(f"{path}: result {k} must be an int >= 0, got {v!r}")
            if "cost_usd" in r:
                v = r["cost_usd"]
                if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v) or v < 0:
                    raise SystemExit(f"{path}: result cost_usd must be a finite number >= 0, got {v!r}")
            if "reasoning_dropped" in r and not isinstance(r["reasoning_dropped"], bool):
                raise SystemExit(f"{path}: result reasoning_dropped must be a bool, got {r['reasoning_dropped']!r}")
            for k in ("agent_timeout_sec", "max_turns", "checker_timeout_sec"):
                if k in r:
                    v = r[k]
                    if isinstance(v, bool) or not isinstance(v, int) or v < 1:
                        raise SystemExit(f"{path}: result {k} must be a positive int, got {v!r}")
    records = data.get("records")
    if records is not None:
        if not isinstance(records, list) or any(not isinstance(r, dict) for r in records):
            raise SystemExit(f"{path}: records must be a list of objects")
        for r in records:
            for k in ("agent", "instance_id"):
                if k not in r:
                    raise SystemExit(f"{path}: record missing {k!r}")
                if not isinstance(r[k], str):
                    raise SystemExit(f"{path}: record {k} must be a string")
            trial = r.get("trial", 1)
            if isinstance(trial, bool) or not isinstance(trial, int) or trial < 1:
                raise SystemExit(f"{path}: record trial must be an int >= 1, got {trial!r}")
            # resolved="false" (string) is truthy and would
            # silently count as resolved in headline rates.
            if "resolved" in r and not isinstance(r["resolved"], bool):
                raise SystemExit(f"{path}: record resolved must be a bool, got {r['resolved']!r}")
            for k in ("prompt_tokens", "completion_tokens", "total_tokens_reported", "tool_calls", "patch_bytes", "reasoning_tokens"):
                if k in r:
                    v = r[k]
                    if isinstance(v, bool) or not isinstance(v, int) or v < 0:
                        raise SystemExit(f"{path}: record {k} must be an int >= 0, got {v!r}")
            # Newer typed fields (cycles 402/428/431/440): patch
            # text, its truncation flag, per-test verdicts
            # (bool-or-None: None means no parseable statuses),
            # and the per-instance eval timeout (mirror of the
            # load_instances bound in run_official).
            if "patch" in r and not isinstance(r["patch"], str):
                raise SystemExit(f"{path}: record patch must be a string, got {r['patch']!r}")
            if "patch_truncated" in r and not isinstance(r["patch_truncated"], bool):
                raise SystemExit(f"{path}: record patch_truncated must be a bool, got {r['patch_truncated']!r}")
            if "reasoning_dropped" in r and not isinstance(r["reasoning_dropped"], bool):
                raise SystemExit(f"{path}: record reasoning_dropped must be a bool, got {r['reasoning_dropped']!r}")
            if "eval_timeout_sec" in r:
                v = r["eval_timeout_sec"]
                if isinstance(v, bool) or not isinstance(v, int) or not (1 <= v <= 86400):
                    raise SystemExit(f"{path}: record eval_timeout_sec must be an int in 1..86400, got {v!r}")
            for k in ("f2p_all_passed", "p2p_all_passed"):
                if k in r and r[k] is not None and not isinstance(r[k], bool):
                    raise SystemExit(f"{path}: record {k} must be a bool or null, got {r[k]!r}")
            if "tamper_files" in r:
                v = r["tamper_files"]
                if not isinstance(v, list) or any(not isinstance(x, str) for x in v):
                    raise SystemExit(f"{path}: record tamper_files must be a list of strings, got {v!r}")
            if "p2p_total" in r:
                v = r["p2p_total"]
                if isinstance(v, bool) or not isinstance(v, int) or v < 0:
                    raise SystemExit(f"{path}: record p2p_total must be an int >= 0, got {v!r}")
            for k in ("agent_seconds", "cost_usd"):
                if k in r:
                    v = r[k]
                    if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v) or v < 0:
                        raise SystemExit(f"{path}: record {k} must be a finite number >= 0, got {v!r}")
    # Fallback summary fields (used when results is absent):
    # main() formats pass_rate with :.0% and prints the rest;
    # wrong types crashed with ValueError or printed garbage.
    for k in ("passed", "total"):
        if k in data:
            v = data[k]
            if isinstance(v, bool) or not isinstance(v, int) or v < 0:
                raise SystemExit(f"{path}: summary {k} must be an int >= 0, got {v!r}")
    if "pass_rate" in data:
        v = data["pass_rate"]
        if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v) or not (0.0 <= v <= 1.0):
            raise SystemExit(f"{path}: summary pass_rate must be a number in [0, 1], got {v!r}")
    for k in ("mean_seconds", "mean_tool_calls", "total_tool_errors"):
        if k in data and data[k] is not None:
            v = data[k]
            if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v) or v < 0:
                raise SystemExit(f"{path}: summary {k} must be a finite number >= 0, got {v!r}")
    return data


def trial1_by_agent(records):
    """Headline trial-1 aggregation: one record per (agent,
    instance, trial) with the LAST record winning (a superseding
    retry can leave an earlier record with the same key in the
    append-only file; counting both would double-count one
    instance in the denominator). Repeat trials (trial > 1) are
    excluded. Returns ({agent: [resolved, total, infra, dropped]},
    dupes) where infra counts deduped trial-1 records whose
    status is infra_fail (setup failures that were never
    graded) so the headline can disclose them instead of
    silently folding them into the denominator, and dropped
    counts deduped trial-1 records with reasoning_dropped
    set (cycle 595; field recorded since cycle 594)."""
    by_key = {}
    trial1_total = 0
    for r in records:
        if r.get("trial", 1) > 1:
            continue
        trial1_total += 1
        by_key[(r["agent"], r["instance_id"], r.get("trial", 1))] = r
    by_agent = {}
    for (agent, _inst, _trial), r in by_key.items():
        a = by_agent.setdefault(agent, [0, 0, 0, 0])
        a[1] += 1
        a[0] += 1 if r.get("resolved") else 0
        a[2] += 1 if r.get("status") == "infra_fail" else 0
        a[3] += 1 if r.get("reasoning_dropped") else 0
    return by_agent, trial1_total - len(by_key)


def repeat_consistency_by_agent(records):
    """Run-to-run consistency over repeat trials, disclosed
    alongside the trial-1 headline (pass@k/pass^k framing):
    per agent, [instances with >1 deduped trial, all-pass,
    any-pass]. Trials per instance vary (mixed k), so counts
    are reported raw, never as a fixed-k rate. Dedupe is the
    same last-record-wins per (agent, instance, trial) as the
    headline."""
    by_key = {}
    for r in records:
        by_key[(r["agent"], r["instance_id"], r.get("trial", 1))] = r
    groups = {}
    for (agent, inst, _trial), r in by_key.items():
        groups.setdefault((agent, inst), []).append(bool(r.get("resolved")))
    stats = {}
    for (agent, _inst), outcomes in groups.items():
        if len(outcomes) < 2:
            continue
        s = stats.setdefault(agent, [0, 0, 0])
        s[0] += 1
        s[1] += 1 if all(outcomes) else 0
        s[2] += 1 if any(outcomes) else 0
    return stats


def aggregate_results(data):
    """Recompute summary aggregates from per-task results (the
    source of truth) instead of trusting stored summary fields:
    a stale/hand-edited summary must not outvote the records.
    Rounding mirrors run_bench.py (pass_rate 3dp, means 1dp),
    so honest files reproduce their stored values exactly.
    The summary fallback applies only when results is absent
    (legacy files); an explicitly empty results list means
    zero tasks ran and aggregates to zero, never the summary."""
    results = data.get("results")
    if results is not None:
        passed = sum(1 for r in results if r.get("pass"))
        total = len(results)
        return {
            "passed": passed,
            "total": total,
            "pass_rate": round(passed / total, 3) if total else 0,
            "mean_seconds": round(sum(r.get("seconds", 0) for r in results) / total, 1) if total else 0.0,
            "mean_tool_calls": round(sum(r.get("tool_calls", 0) for r in results) / total, 1) if total else 0.0,
            "total_tool_errors": sum(r.get("tool_errors", 0) for r in results),
        }
    return {
        "passed": data.get("passed", 0),
        "total": data.get("total", 0),
        "pass_rate": data.get("pass_rate", 0),
        "mean_seconds": data.get("mean_seconds", 0),
        "mean_tool_calls": data.get("mean_tool_calls", 0),
        "total_tool_errors": data.get("total_tool_errors", 0),
    }


def main():
    rows, detail = [], {}
    for label, fname in CONFIGS:
        data = load(fname)
        if not data:
            continue
        # Recompute aggregates from the per-task results (the source
        # of truth) instead of trusting stored summary fields: a
        # stale/hand-edited summary must not outvote the records.
        # Rounding mirrors run_bench.py (pass_rate 3dp, means 1dp),
        # so honest files reproduce their stored values exactly.
        results = data.get("results") or []
        agg = aggregate_results(data)
        rows.append({
            "config": label,
            "provider": data.get("provider"),
            "model": data.get("model"),
            **agg,
            "max_turns": data.get("max_turns"),
        })
        detail[label] = [
            {"task": r["task"], "pass": r["pass"], "seconds": r["seconds"],
             "tool_calls": r.get("tool_calls", 0), "tool_errors": r.get("tool_errors", 0)}
            for r in results
        ]

    full = load("latest.json")
    lines = [
        "# Autobuild benchmark comparison",
        "",
        "Original standardized-style tasks (SWE-bench/terminal-bench methodology:",
        "isolated workspace → agent run → external checker). Frontier CLIs are",
        "scored only where installs/accounts permit — see docs/OFFICIAL.md.",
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
    official = load("official.json")
    if official:
        lines += ["", "## Official SWE-bench Lite subset (no-Docker protocol)", "",
                  "| Agent | Instance | Resolved | Agent s | Tools | Tokens | Cost $ | Patch B |",
                  "| --- | --- | --- | --- | --- | --- | --- | --- |"]
        for r in official["records"]:
            toks = (r.get("prompt_tokens") or 0) + (r.get("completion_tokens") or 0) + (r.get("total_tokens_reported") or 0)
            agent_label = r["agent"] + (f" t{r['trial']}" if r.get("trial", 1) > 1 else "")
            lines.append(
                f"| {agent_label} | {r['instance_id']} | {r.get('resolved')} | {r.get('agent_seconds')} "
                f"| {r.get('tool_calls')} | {toks} | {r.get('cost_usd')} | {r.get('patch_bytes')} |"
            )
        lines += ["", "See docs/OFFICIAL.md for protocol, probe results and analysis.", "",
                  "## Official pass-rate uncertainty (95% Wilson intervals)", ""]
        # Headline rates: trial-1 per (agent, instance), deduplicated
        # with last record winning (see trial1_by_agent); the full
        # table above still lists every record for provenance.
        by_agent, dupes = trial1_by_agent(official["records"])
        consistency = repeat_consistency_by_agent(official["records"])
        # Every agent present in the records gets a headline line:
        # an agent with records but no trial-1 records (e.g. only
        # repeat trials merged so far) must be disclosed as such,
        # never silently dropped from the comparison.
        for agent in sorted({r["agent"] for r in official["records"]}):
            k, n, infra, dropped = by_agent.get(agent, [0, 0, 0, 0])
            rep, all_pass, any_pass = consistency.get(agent, [0, 0, 0])
            if n == 0:
                line = (f"- {agent}: no trial-1 records (excluded from the "
                        "headline rate; repeat-trial records only - see the full table above)")
            else:
                lo, hi = wilson(k, n)
                line = f"- {agent}: {k}/{n} = {k/n:.0%} (95% CI {lo:.0%}–{hi:.0%})"
                if infra:
                    line += (f" [{infra} setup infra-fail(s) included in the "
                             "denominator; never graded]")
                if dropped:
                    line += (f" [reasoning dropped in {dropped}/{n} trial-1 run(s); "
                             "field recorded since cycle 594]")
            if rep:
                line += (f" [repeat-trial consistency, mixed trials/instance: "
                         f"all-pass {all_pass}/{rep}, any-pass {any_pass}/{rep}]")
            lines.append(line)
        lines.append("- Trial-1 records only (model temperature 0.2), deduplicated "
                       f"by (agent, instance) with last record winning "
                       f"({dupes} superseded duplicate(s) excluded from rates). Repeat "
                       "trials (t2+) are listed in the table; see OFFICIAL.md variance notes.")
    text = "\n".join(lines) + "\n"
    try:
        write_atomic(RESULTS / "comparison.md", text)
        write_atomic(
            RESULTS / "comparison.json",
            json.dumps({"rows": rows, "detail": detail}, indent=2),
        )
    except OSError as e:
        raise SystemExit(f"cannot write comparison outputs in {RESULTS}: {e}")
    # Confirmation only: dumping the whole comparison (500+ record
    # rows) to stdout floods automation logs; files are the output.
    print(f"wrote {RESULTS / 'comparison.md'} ({len(lines)} lines) and comparison.json")


if __name__ == "__main__":
    main()
