#!/usr/bin/env python3
"""Offline validator/scorer for Autobuild swarm runs (S6).

A swarm run lives under .autobuild/swarm/<run>/ with one
artifact per worker plus manifest.jsonl. This script checks,
deterministically (no model judge):

  * every manifest worker's artifact exists and is non-empty
  * every path:line reference inside the artifacts resolves
    against the workspace (file exists, line within range)
  * worker statuses are sane (ok/incomplete/error/cancelled)

Usage:
  swarm_eval.py <run-dir> [--workspace DIR]
  swarm_eval.py --self-test

Exit codes: 0 = all checks pass, 1 = failures, 2 = usage/io.
Pair with a single-agent run of the same task to compare:
score = bad_refs + missing_artifacts; lower is better, and
compare against the token totals in the manifest/run output.
"""

import json
import re
import sys
import tempfile
from pathlib import Path

REF_RE = re.compile(r"([A-Za-z0-9_.\-]+(?:/[A-Za-z0-9_.\-]+)*):(\d+)")
STATUSES = {"ok", "incomplete", "cancelled", "error"}


def iter_refs(text):
    for m in REF_RE.finditer(text):
        path = m.group(1)
        # Path-like only (mirrors the Rust checker): a slash or
        # a dot must be present, so clock times don't count.
        if "/" not in path and "." not in path:
            continue
        yield path, int(m.group(2))


def line_count(path: Path) -> int:
    try:
        data = path.read_bytes()[: 1024 * 1024]
    except OSError:
        return 0
    return data.count(b"\n") + 1


def evaluate(run_dir: Path, workspace: Path):
    problems = []
    manifest = run_dir / "manifest.jsonl"
    if not manifest.is_file():
        return ["manifest.jsonl missing"], 0, 0
    workers = 0
    checked_refs = 0
    bad_refs = 0
    for ln, line in enumerate(manifest.read_text(encoding="utf-8").splitlines(), 1):
        line = line.strip()
        if not line:
            continue
        try:
            row = json.loads(line)
        except json.JSONDecodeError as exc:
            problems.append(f"manifest line {ln}: invalid JSON ({exc})")
            continue
        workers += 1
        if row.get("status") not in STATUSES:
            problems.append(f"worker {row.get('worker')}: bad status {row.get('status')!r}")
        art = run_dir / str(row.get("artifact", ""))
        if not art.is_file() or art.stat().st_size == 0:
            problems.append(f"worker {row.get('worker')}: artifact missing/empty: {row.get('artifact')}")
            continue
        text = art.read_text(encoding="utf-8", errors="replace")
        for path, lineno in iter_refs(text):
            if path.startswith("/") or ".." in Path(path).parts:
                continue
            checked_refs += 1
            target = workspace / path
            if not target.is_file() or line_count(target) < lineno:
                bad_refs += 1
                problems.append(f"worker {row.get('worker')}: bad ref {path}:{lineno}")
    return problems, workers, checked_refs


def self_test() -> int:
    with tempfile.TemporaryDirectory() as td:
        ws = Path(td)
        (ws / "a.rs").write_text("l1\nl2\nl3\n", encoding="utf-8")
        run = ws / ".autobuild" / "swarm" / "run-1"
        run.mkdir(parents=True)
        (run / "manifest.jsonl").write_text(
            json.dumps({"worker": 1, "role": "explore", "status": "ok",
                        "tool_calls": 2, "artifact": "w01-a.md",
                        "refs_checked": 1, "refs_bad": 0}) + "\n",
            encoding="utf-8")
        (run / "w01-a.md").write_text("see a.rs:2 for details\n", encoding="utf-8")
        problems, workers, refs = evaluate(run, ws)
        if problems or workers != 1 or refs != 1:
            print(f"self-test FAIL (clean case): {problems} workers={workers} refs={refs}")
            return 1
        (run / "w01-a.md").write_text("see a.rs:99 and gone.rs:1\n", encoding="utf-8")
        problems, _, refs = evaluate(run, ws)
        if len([p for p in problems if "bad ref" in p]) != 2:
            print(f"self-test FAIL (bad-ref case): {problems} refs={refs}")
            return 1
        print("swarm_eval self-test: PASS")
        return 0


def main(argv) -> int:
    if "--self-test" in argv:
        return self_test()
    args = []
    workspace = Path.cwd()
    i = 1
    while i < len(argv):
        a = argv[i]
        if a == "--workspace":
            if i + 1 >= len(argv):
                print("swarm_eval: --workspace needs a directory")
                return 2
            workspace = Path(argv[i + 1])
            i += 2
        elif a.startswith("--workspace="):
            workspace = Path(a.split("=", 1)[1])
            i += 1
        elif a.startswith("--"):
            print(f"swarm_eval: unknown flag {a}")
            return 2
        else:
            args.append(a)
            i += 1
    if len(args) != 1:
        print("usage: swarm_eval.py <run-dir> [--workspace DIR] | --self-test")
        return 2
    run_dir = Path(args[0])
    if not run_dir.is_dir():
        print(f"swarm_eval: run dir not found: {run_dir}")
        return 2
    problems, workers, refs = evaluate(run_dir, workspace)
    print(f"swarm run {run_dir}: workers={workers} refs_checked={refs} "
          f"problems={len(problems)}")
    for p in problems[:50]:
        print(f"  FAIL {p}")
    if problems:
        return 1
    print("PASS: artifacts present, all references resolve")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
