#!/usr/bin/env python3
"""Append-only dogfood scorecard for Autobuild's build-what-it-says-more loop.

Records: benchmarks/results/dogfood.json (source of truth).
Published view: docs/DOGFOOD.md (generated — do not edit by hand).

Usage:
  python3 benchmarks/record_dogfood.py                # regenerate docs/DOGFOOD.md
  python3 benchmarks/record_dogfood.py --add '<json>' # append one record, then regenerate

Required record keys: cycle (int), date, project, checker,
result ("pass"|"fail"), perf_ms (int, agent perf-line ms), tools (int),
prompt_tokens (int), completion_tokens (int), cost_usd (number),
commit (short hash), features. Optional: tool_errors (int >= 0,
ERROR: count on the outer agent run; absent on legacy records,
rendered "n/r"). Cycle numbers are unique ids and
metrics/dates are sanity-checked, so the record stays
append-only and honest.
"""
import json
import math
import os
import re
import sys
import unicodedata
from datetime import datetime
from pathlib import Path

# Locale-independent console IO (see run_bench.py).
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace")
    except (AttributeError, ValueError):
        pass

ROOT = Path(__file__).resolve().parent.parent
JSON_PATH = ROOT / "benchmarks" / "results" / "dogfood.json"
MD_PATH = ROOT / "docs" / "DOGFOOD.md"

REQUIRED = [
    "cycle", "date", "project", "checker", "result", "perf_ms",
    "tools", "prompt_tokens", "completion_tokens", "cost_usd",
    "commit", "features",
]
INT_KEYS = ["cycle", "perf_ms", "tools", "prompt_tokens", "completion_tokens"]
# Optional per-record metric (cycle 371): tool-call errors
# observed on the outer run (same ERROR: count run_bench
# records). Absent on legacy records - rendered "n/r", never
# backfilled with a fabricated zero.
OPTIONAL = {"tool_errors"}
# Bidi/format controls (category Cf): invisible direction
# overrides can visually reorder rendered markdown and
# printed records (terminal/PDF spoofing), and esc() does
# not neutralize them, so intake refuses them alongside
# the Cc check in validate() (cycle 631 mutation net).
BIDI_CONTROLS = frozenset(
    "\u061c\u200e\u200f\u202a\u202b\u202c\u202d\u202e\u2066\u2067\u2068\u2069"
)


def write_atomic(path: Path, text: str) -> None:
    """Temp+fsync+rename: an interrupted write never truncates
    the source-of-truth JSON (mirrors the agent's cycle-70
    atomic-write policy for product files)."""
    tmp = path.with_name(path.name + ".tmp")
    with tmp.open("w", encoding="utf-8") as f:
        f.write(text)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


# Bounded ingest (cycles 223-225 pattern): the scorecard
# is sub-MB today and grows by one record per cycle;
# 256MiB cap refuses a corrupt/hand-edited giant before
# memory is spent on the whole-file read.
MAX_RECORDS_BYTES = 256 * 1024 * 1024


def load() -> dict:
    if JSON_PATH.exists():
        try:
            with JSON_PATH.open("rb") as f:
                raw = f.read(MAX_RECORDS_BYTES + 1)
        except OSError as e:
            raise SystemExit(f"{JSON_PATH}: cannot read file: {e}")
        if len(raw) > MAX_RECORDS_BYTES:
            raise SystemExit(
                f"{JSON_PATH}: file exceeds {MAX_RECORDS_BYTES} bytes; refusing unbounded read"
            )
        try:
            text = raw.decode("utf-8")
        except UnicodeDecodeError as e:
            raise SystemExit(f"{JSON_PATH}: invalid UTF-8: {e}")
        try:
            doc = json.loads(text)
        except json.JSONDecodeError as e:
            raise SystemExit(f"{JSON_PATH}: invalid JSON: {e}")
    else:
        doc = {"records": []}
    # Integrity on every load (not only --add): a hand-edited or
    # corrupt scorecard must refuse cleanly here instead of
    # crashing render() with a KeyError or silently rendering
    # duplicate cycle ids (the docstring promises unique ids).
    if not isinstance(doc, dict) or not isinstance(doc.get("records"), list):
        raise SystemExit("dogfood records file must be an object with a records list")
    seen = set()
    for rec in doc["records"]:
        if not isinstance(rec, dict):
            raise SystemExit("dogfood record is not a JSON object")
        validate(rec)
        if rec["cycle"] in seen:
            raise SystemExit(f"duplicate cycle {rec['cycle']} in dogfood records")
        seen.add(rec["cycle"])
    return doc


def validate(rec: dict) -> None:
    missing = [k for k in REQUIRED if k not in rec]
    if missing:
        raise SystemExit(f"record missing keys: {missing}")
    unknown = sorted(set(rec) - set(REQUIRED) - OPTIONAL)
    if unknown:
        raise SystemExit(f"record has unknown keys: {unknown}")
    if "tool_errors" in rec:
        te = rec["tool_errors"]
        if not isinstance(te, int) or isinstance(te, bool) or te < 0:
            raise SystemExit(f"tool_errors must be a non-negative int, got {te!r}")
    if rec["result"] not in ("pass", "fail"):
        raise SystemExit(f"result must be pass|fail, got {rec['result']!r}")
    # Exact zero-padded YYYY-MM-DD (strptime alone accepts 2026-1-5).
    if not isinstance(rec["date"], str) or not re.fullmatch(r"\d{4}-\d{2}-\d{2}", rec["date"]):
        raise SystemExit(f"date must be YYYY-MM-DD, got {rec['date']!r}")
    try:
        datetime.strptime(rec["date"], "%Y-%m-%d")
    except ValueError:
        raise SystemExit(f"date must be YYYY-MM-DD, got {rec['date']!r}")
    for k in ("project", "checker", "commit", "features"):
        if not isinstance(rec[k], str) or not rec[k].strip():
            raise SystemExit(f"{k} must be a non-empty string, got {rec[k]!r}")
        # Control chars (ESC/BEL/CR...) in validated fields would
        # execute as terminal commands when records are printed
        # or rendered (CWE-150): refuse them at intake.
        if any(unicodedata.category(c) == "Cc" for c in rec[k]):
            raise SystemExit(f"{k} must not contain control characters")
        if any(c in BIDI_CONTROLS for c in rec[k]):
            raise SystemExit(f"{k} must not contain bidi control characters")
    for k in INT_KEYS:
        if not isinstance(rec[k], int) or isinstance(rec[k], bool):
            raise SystemExit(f"{k} must be int, got {rec[k]!r}")
        if rec[k] < 0:
            raise SystemExit(f"{k} must be >= 0, got {rec[k]!r}")
    cost = rec["cost_usd"]
    # isfinite: NaN comparisons are all False, so NaN/<0 checks
    # alone wave NaN (and Infinity) costs into the totals.
    if (
        not isinstance(cost, (int, float))
        or isinstance(cost, bool)
        or not math.isfinite(cost)
        or cost < 0
    ):
        raise SystemExit(f"cost_usd must be a non-negative number, got {cost!r}")


def esc(s) -> str:
    return str(s).replace("|", "\\|").replace("\n", " ")


def wilson(k: int, n: int, z: float = 1.96):
    """95% Wilson score interval for a binomial pass rate.
    Same formula as compare.py (official cohorts) so the
    dogfood headline carries the same uncertainty honesty:
    a bare percent at small n reads as more certain than it is."""
    if n == 0:
        return (0.0, 0.0)
    p = k / n
    den = 1 + z * z / n
    centre = (p + z * z / (2 * n)) / den
    half = z * ((p * (1 - p) / n + z * z / (4 * n * n)) ** 0.5) / den
    return (max(0.0, centre - half), min(1.0, centre + half))


def render(records: list) -> str:
    passes = sum(1 for r in records if r["result"] == "pass")
    total_tools = sum(r["tools"] for r in records)
    total_toks = sum(r["prompt_tokens"] + r["completion_tokens"] for r in records)
    total_cost = sum(float(r["cost_usd"]) for r in records)
    avg_tools = round(total_tools / len(records), 1) if records else 0
    lines = [
        "# Autobuild dogfood scorecard",
        "",
        "Fresh projects given to Autobuild itself to build, judged by external",
        "checkers the agent never sees. Generated from",
        "`benchmarks/results/dogfood.json` by `benchmarks/record_dogfood.py` —",
        "do not edit this file by hand; append records instead.",
        "",
        f"- Dogfood projects: **{len(records)}** · passed: **{passes}** "
        f"({(passes / len(records)):.0%}; 95% Wilson CI "
        f"{wilson(passes, len(records))[0]:.0%}-{wilson(passes, len(records))[1]:.0%})"
        if records else "- Dogfood projects: **0**",
        f"- Mean tool calls: {avg_tools} · total tokens: {total_toks:,} · total cost: ${total_cost:.2f}",
        "- perf_ms is the agent perf-line milliseconds reported for the run.",
        "",
        "| Cycle | Date | Project | External checker | Result | Perf ms | Tools | Errors | Tokens | $ | Code commit | Features exercised |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for r in records:
        toks = r["prompt_tokens"] + r["completion_tokens"]
        lines.append(
            f"| {r['cycle']} | {esc(r['date'])} | {esc(r['project'])} | {esc(r['checker'])} "
            f"| **{esc(r['result'])}** | {r['perf_ms']} | {r['tools']} | {r.get('tool_errors', 'n/r')} | {toks:,} | {float(r['cost_usd']):.2f} "
            f"| {esc(r['commit'])} | {esc(r['features'])} |"
        )
    lines += [
        "",
        "How to add a run: `python3 benchmarks/record_dogfood.py --add '<json record>'`",
        "(see the script docstring for required keys). Records are append-only;",
        "a failed dogfood run is recorded as `fail` with its checker evidence in",
        "the cycle report, exactly like the SWE-bench cohort records.",
        "",
    ]
    return "\n".join(lines)


def write_named(path: Path, text: str) -> None:
    try:
        write_atomic(path, text)
    except OSError as e:
        raise SystemExit(f"cannot write {path}: {e}")


def main() -> int:
    data = load()
    records = data.get("records", [])
    if "--add" in sys.argv:
        i = sys.argv.index("--add")
        if i + 1 >= len(sys.argv):
            raise SystemExit("--add needs a JSON object argument")
        try:
            rec = json.loads(sys.argv[i + 1])
        except json.JSONDecodeError as e:
            raise SystemExit(f"--add argument is not valid JSON: {e}")
        validate(rec)
        if any(r["cycle"] == rec["cycle"] for r in records):
            raise SystemExit(f"duplicate cycle {rec['cycle']} (cycles are unique ids)")
        records.append(rec)
        write_named(JSON_PATH, json.dumps({"records": records}, indent=2) + "\n")
        print(f"appended cycle {rec['cycle']}: {rec['project']}")
    write_named(MD_PATH, render(records))
    print(f"wrote {MD_PATH.relative_to(ROOT)} ({len(records)} records)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
