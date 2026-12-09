#!/usr/bin/env python3
"""Merge official benchmark candidate records into official.json.

Append-only merge with integrity guards (the ad-hoc merge this
replaces let one superseded duplicate slip into the headline
denominator; compare.py now dedupes at read time, cycle 67):

- Exact-duplicate records are skipped.
- A record whose (agent, instance_id, trial) key already exists
  with different content is a superseding record: refused
  (nothing written) unless --allow-supersede is passed, in
  which case it is appended with a stderr warning. The full
  history stays in records[]; headline rates dedupe last-wins.
- Records missing agent/instance_id abort the merge unwritten.
- summary_by_agent is recomputed from deduplicated trial-1
  records (last record per key wins), matching compare.py.

Usage:
  python3 benchmarks/merge_official.py CANDIDATE.json [... ]
      [--out benchmarks/results/official.json] [--allow-supersede]
With no candidates it only recomputes the summary of --out.
Candidate files are run_official.py outputs ({"records": [...]})
or a bare JSON list of records.
"""
import argparse
import json
import sys
from pathlib import Path

DEFAULT_OUT = Path(__file__).resolve().parent / "results" / "official.json"


def load_doc(path: Path) -> dict:
    if not path.exists():
        return {"records": []}
    data = json.loads(path.read_text())
    if isinstance(data, list):
        return {"records": data}
    if not isinstance(data, dict) or not isinstance(data.get("records"), list):
        raise SystemExit(f"{path}: expected an object with a records list")
    return data


def canonical(rec: dict) -> str:
    return json.dumps(rec, sort_keys=True)


def key_of(rec: dict):
    return (rec.get("agent"), rec.get("instance_id"), rec.get("trial", 1))


def recompute_summary(records: list) -> dict:
    """summary_by_agent over deduplicated trial-1 records (last wins)."""
    by_key = {}
    for r in records:
        if r.get("trial", 1) > 1:
            continue
        by_key[key_of(r)] = r
    summary = {}
    for (agent, _inst, _trial), r in by_key.items():
        s = summary.setdefault(agent, {
            "instances": 0, "resolved": 0, "infra_fail": 0,
            "agent_seconds": 0.0, "tokens": 0, "cost_usd": 0.0,
            "note": "trial-1 records only; repeat trials stored separately in records[]",
        })
        s["instances"] += 1
        s["resolved"] += 1 if r.get("resolved") else 0
        s["infra_fail"] += 1 if r.get("status") == "infra_fail" else 0
        s["agent_seconds"] += r.get("agent_seconds", 0) or 0
        s["tokens"] += ((r.get("prompt_tokens") or 0)
                        + (r.get("completion_tokens") or 0)
                        + (r.get("total_tokens_reported") or 0))
        s["cost_usd"] += r.get("cost_usd", 0) or 0
    for s in summary.values():
        s["agent_seconds"] = round(s["agent_seconds"], 1)
        s["cost_usd"] = round(s["cost_usd"], 6)
    return summary


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("candidates", nargs="*", help="candidate JSON files ({records:[...]} or bare list)")
    ap.add_argument("--out", default=str(DEFAULT_OUT))
    ap.add_argument("--allow-supersede", action="store_true",
                    help="append records whose (agent, instance, trial) key supersedes an existing different record")
    args = ap.parse_args(argv)
    out_path = Path(args.out)

    doc = load_doc(out_path)
    records = list(doc.get("records", []))
    seen_exact = {canonical(r) for r in records}
    seen_keys = {key_of(r) for r in records}

    appended = skipped = 0
    superseding = []
    for cand_path in args.candidates:
        cand = load_doc(Path(cand_path))
        for rec in cand["records"]:
            if not isinstance(rec, dict) or not rec.get("agent") or not rec.get("instance_id"):
                print(f"refusing to merge: record missing agent/instance_id: "
                      f"{canonical(rec)[:200]}", file=sys.stderr)
                return 1
            c = canonical(rec)
            if c in seen_exact:
                skipped += 1
                continue
            k = key_of(rec)
            if k in seen_keys:
                superseding.append(k)
            seen_exact.add(c)
            seen_keys.add(k)
            records.append(rec)
            appended += 1

    if superseding and not args.allow_supersede:
        for k in superseding:
            print(f"refusing to merge: {k} already exists with different content; "
                  f"retry with --allow-supersede to append it as superseding",
                  file=sys.stderr)
        return 1
    for k in superseding:
        print(f"warning: appending superseding record for {k}", file=sys.stderr)

    doc["records"] = records
    doc["summary_by_agent"] = recompute_summary(records)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(doc, indent=2))
    print(f"merged {appended} record(s), skipped {skipped} exact duplicate(s); "
          f"{len(records)} total in {out_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
