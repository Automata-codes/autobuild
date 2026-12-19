#!/usr/bin/env python3
"""Offline viewer for the Autobuild learned-orchestration ledger (O1).

Reads .autobuild/swarm/outcomes.jsonl (rows auto-ingested by the
host from run manifests, plus any swarm_eval.py --record rows),
groups them by task profile, and prints each profile's arm table
(pulls, mean quality-per-1k-tokens, normalized reward, UCB score)
plus the next deterministic UCB1 suggestion - the same policy
src/bandit.rs consults when /swarm runs without flags.

Deliberately deterministic and judge-free, like everything in
benchmarks/: fixed arm order, last-row-wins dedup by run id,
rewards normalized by the profile's observed max quality.

Usage:
  swarm_policy.py <workspace> [--task "fix the parser"]
  swarm_policy.py --self-test

Exit codes: 0 ok, 2 usage/io.
"""

import json
import sys
import tempfile
from pathlib import Path

WORKER_ARMS = [2, 3, 4, 6, 8]
UCB_EXPLORATION = 0.6
MAX_ROWS = 2000

CODE_STARTS = ("fix", "implement", "refactor", "patch", "optimiz", "optimis",
               "migrat", "upgrad", "updat", "renam", "debug", "bug")
CODE_EXACT = {"add", "write", "create", "generate", "remove", "delete", "support",
              "handle", "change", "make", "move", "build"}
RESEARCH_STARTS = ("audit", "analyz", "analys", "investigat", "research", "explor",
                   "survey", "diagnos", "summariz", "summaris", "review")
RESEARCH_EXACT = {"compare", "understand", "explain", "map", "find", "plan", "design",
                  "report", "list", "check", "describe", "outline", "evaluate",
                  "assess", "locate", "identify"}


def profile_of(task: str) -> str:
    words = [w for w in
             ("".join(c if c.isalnum() else " " for c in task.lower()).split())
             if w]
    if any(w.startswith(CODE_STARTS) or w in CODE_EXACT for w in words):
        return "code-change"
    if any(w.startswith(RESEARCH_STARTS) or w in RESEARCH_EXACT for w in words):
        return "research"
    return "general"


def bucket_workers(w: int) -> int:
    best, best_d = WORKER_ARMS[0], abs(w - WORKER_ARMS[0])
    for a in WORKER_ARMS[1:]:
        d = abs(w - a)
        if d < best_d:
            best, best_d = a, d
    return best


def arms_for(profile: str, git: bool):
    arms = [(w, "report") for w in WORKER_ARMS]
    if profile == "code-change" and git:
        arms += [(w, "trial") for w in WORKER_ARMS]
    return arms


def load_rows(ws: Path):
    f = ws / ".autobuild" / "swarm" / "outcomes.jsonl"
    if not f.is_file():
        return []
    rows = []
    for line in f.read_text(encoding="utf-8").splitlines():
        try:
            r = json.loads(line)
        except json.JSONDecodeError:
            continue
        q = r.get("quality_per_1k_tokens")
        if not isinstance(q, (int, float)) or q < 0 or "run" not in r:
            continue
        rows.append(r)
    return rows[-MAX_ROWS:]


def suggest(ws: Path, task: str):
    """Mirror of src/bandit.rs::suggest (viewer parity)."""
    profile = profile_of(task)
    git = (ws / ".git").exists()
    arms = arms_for(profile, git)
    by_run = {}
    for r in load_rows(ws):
        by_run[r["run"]] = r  # last row per run wins
    pulls = [0] * len(arms)
    sums = [0.0] * len(arms)
    mapped = []
    for r in by_run.values():
        if (r.get("profile") or profile_of(str(r.get("run", "")))) != profile:
            continue
        mode = r.get("mode", "")
        if mode not in ("report", "trial"):
            continue
        if mode == "trial" and not (profile == "code-change" and git):
            continue
        try:
            arm = (bucket_workers(int(r.get("workers", 0)) or 1), mode)
        except (TypeError, ValueError):
            continue
        if arm not in arms:
            continue
        mapped.append((arms.index(arm), float(r["quality_per_1k_tokens"])))
    if not mapped:
        return None, profile, arms, pulls, sums
    denom = max(q for _, q in mapped) + 1e-9
    for i, q in mapped:
        pulls[i] += 1
        sums[i] += q / denom
    total = sum(pulls)
    if total < len(arms):
        return None, profile, arms, pulls, sums
    try:
        idx = pulls.index(0)  # explore untried arms first, fixed order
    except ValueError:
        import math
        ln_total = math.log(total)
        best, best_score = 0, float("-inf")
        for i in range(len(arms)):
            score = sums[i] / pulls[i] + UCB_EXPLORATION * math.sqrt(ln_total / pulls[i])
            if score > best_score:
                best, best_score = i, score
        idx = best
    return arms[idx], profile, arms, pulls, sums


def render(ws: Path, task: str) -> str:
    out = [f"learned orchestration ledger: {ws / '.autobuild' / 'swarm' / 'outcomes.jsonl'}"]
    rows = load_rows(ws)
    out.append(f"rows: {len(rows)} (plus uningested run manifests are picked up by /swarm itself)")
    profiles = sorted({(r.get("profile") or "unknown") for r in rows}) or ["general"]
    for p in profiles:
        sample_task = task if profile_of(task) == p else ("fix x" if p == "code-change" else
                                                          "audit x" if p == "research" else "x")
        arm, _p, arms, pulls, sums = suggest(ws, sample_task)
        out.append(f"\nprofile '{p}': arms={len(arms)} (report always, trial only for code-change in git)")
        for i, (w, m) in enumerate(arms):
            if pulls[i] == 0:
                out.append(f"  ({w} workers, {m}): no pulls")
            else:
                out.append(f"  ({w} workers, {m}): pulls={pulls[i]} mean_norm={sums[i] / pulls[i]:.3f}")
        if arm is None:
            out.append("  next suggestion: none (cold start - every arm explored once first)")
        else:
            out.append(f"  next suggestion: {arm[0]} workers, mode={arm[1]}")
    return "\n".join(out)


def self_test() -> int:
    with tempfile.TemporaryDirectory() as td:
        ws = Path(td)
        d = ws / ".autobuild" / "swarm"
        d.mkdir(parents=True)
        plan = [(2, "report", 0.2), (3, "report", 0.3), (4, "report", 0.4),
                (6, "report", 2.0), (8, "report", 0.5),
                (2, "report", 0.1), (3, "report", 0.2), (4, "report", 0.3),
                (6, "report", 1.8), (8, "report", 0.4)]
        with open(d / "outcomes.jsonl", "w", encoding="utf-8") as fh:
            for i, (w, m, q) in enumerate(plan):
                fh.write(json.dumps({"run": f".autobuild/swarm/r{i}", "workers": w,
                                     "mode": m, "quality_per_1k_tokens": q,
                                     "profile": "code-change"}) + "\n")
        arm, profile, _arms, pulls, _sums = suggest(ws, "fix the parser bug")
        assert profile == "code-change", profile
        assert arm == (6, "report"), arm
        assert all(p == 2 for p in pulls), pulls
        # Determinism: same ledger, same suggestion.
        arm2, _, _, _, _ = suggest(ws, "fix the parser bug")
        assert arm == arm2
        print("swarm_policy self-test: PASS")
        return 0


def main(argv) -> int:
    if "--self-test" in argv:
        return self_test()
    args = []
    task = "fix x"
    i = 1
    while i < len(argv):
        a = argv[i]
        if a == "--task":
            if i + 1 >= len(argv):
                print("swarm_policy: --task needs a string")
                return 2
            task = argv[i + 1]
            i += 2
        else:
            args.append(a)
            i += 1
    if len(args) != 1:
        print("usage: swarm_policy.py <workspace> [--task 'fix the parser'] | --self-test")
        return 2
    ws = Path(args[0])
    if not ws.is_dir():
        print(f"swarm_policy: workspace not found: {ws}")
        return 2
    print(render(ws, task))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
