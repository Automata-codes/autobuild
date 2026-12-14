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
- Candidate records are validated before merge (agent/instance
  are non-empty strings, trial is an int >= 1, token counts are
  ints >= 0, seconds/cost are finite numbers >= 0, resolved is
  bool): invalid candidates abort the merge unwritten instead
  of crashing in key/summary arithmetic or writing NaN/Inf
  tokens into official.json.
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

DEFAULT_OUT = Path(__file__).resolve().parent / "results" / "official.json"


def write_atomic(path: Path, text: str) -> None:
    """Temp+fsync+rename: an interrupted merge never truncates
    official.json (the append-only source of truth)."""
    tmp = path.with_name(path.name + ".tmp")
    with tmp.open("w", encoding="utf-8") as f:
        f.write(text)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


# Bounded ingest (cycle 223 pattern): official.json-scale
# files are a few MB; 256MiB read cap refuses junk before
# memory is spent, bytes-actually-read so the cap holds
# under a growing file.
MAX_DOC_BYTES = 256 * 1024 * 1024


def load_doc(path: Path) -> dict:
    if not path.exists():
        return {"records": []}
    try:
        with path.open("rb") as f:
            raw = f.read(MAX_DOC_BYTES + 1)
    except OSError as e:
        raise SystemExit(f"{path}: cannot read file: {e}")
    if len(raw) > MAX_DOC_BYTES:
        raise SystemExit(
            f"{path}: file exceeds {MAX_DOC_BYTES} bytes; refusing unbounded read"
        )
    try:
        text = raw.decode("utf-8-sig")
    except UnicodeDecodeError as e:
        raise SystemExit(f"{path}: invalid UTF-8: {e}")
    try:
        data = json.loads(text)
    except json.JSONDecodeError as e:
        raise SystemExit(f"{path}: invalid JSON: {e}")
    if isinstance(data, list):
        return {"records": data}
    if not isinstance(data, dict) or not isinstance(data.get("records"), list):
        raise SystemExit(f"{path}: expected an object with a records list")
    # Existing destination records were trusted blindly:
    # recompute_summary arithmetic crashed with a raw
    # TypeError on a corrupt/hand-edited destination file.
    # Validate every record at load (all legacy records in
    # the real official.json pass candidate validation).
    for rec in data["records"]:
        reason = validate_candidate(rec)
        if reason is not None:
            raise SystemExit(f"{path}: invalid existing record: {reason}")
    return data


def validate_candidate(rec) -> str | None:
    """None if the record is mergeable, else a refusal reason.

    The merge trusts candidate fields in key_of (hashing) and
    recompute_summary (arithmetic/comparison): unhashable or
    mistyped agent/trial crashed with a traceback, NaN/Infinity
    numerics were written back as invalid JSON tokens, and
    trial<=0 double-counted instances in the trial-1 summary.
    """
    if not isinstance(rec, dict):
        return "record is not a JSON object"

    def _nonfinite(v) -> bool:
        if isinstance(v, float):
            return not math.isfinite(v)
        if isinstance(v, list):
            return any(_nonfinite(x) for x in v)
        if isinstance(v, dict):
            return any(_nonfinite(x) for x in v.values())
        return False

    # Unknown/nested fields are trusted by nothing downstream
    # except the write itself: a NaN/Infinity token there
    # would land in official.json as invalid strict JSON.
    if any(_nonfinite(v) for v in rec.values()):
        return "record contains non-finite numbers"
    for k in ("agent", "instance_id"):
        if not isinstance(rec.get(k), str) or not rec[k].strip():
            return f"record missing/invalid {k}"
    trial = rec.get("trial", 1)
    if isinstance(trial, bool) or not isinstance(trial, int) or trial < 1:
        return f"trial must be an int >= 1, got {trial!r}"
    if "resolved" in rec and not isinstance(rec["resolved"], bool):
        return f"resolved must be bool, got {rec['resolved']!r}"
    if "status" in rec and not isinstance(rec["status"], str):
        return f"status must be str, got {rec['status']!r}"
    for k in ("prompt_tokens", "completion_tokens", "total_tokens_reported",
              "tool_calls", "patch_bytes", "reasoning_tokens"):
        if k in rec:
            v = rec[k]
            if isinstance(v, bool) or not isinstance(v, int) or v < 0:
                return f"{k} must be an int >= 0, got {v!r}"
    # Newer typed fields, mirrored with compare.py's loader
    # (cycles 402/428/431/440): patch text, truncation flag,
    # per-test verdicts (bool-or-None), per-instance timeout.
    if "patch" in rec and not isinstance(rec["patch"], str):
        return f"patch must be a string, got {rec['patch']!r}"
    if "patch_truncated" in rec and not isinstance(rec["patch_truncated"], bool):
        return f"patch_truncated must be a bool, got {rec['patch_truncated']!r}"
    if "reasoning_dropped" in rec and not isinstance(rec["reasoning_dropped"], bool):
        return f"reasoning_dropped must be a bool, got {rec['reasoning_dropped']!r}"
    if "eval_timeout_sec" in rec:
        v = rec["eval_timeout_sec"]
        if isinstance(v, bool) or not isinstance(v, int) or not (1 <= v <= 86400):
            return f"eval_timeout_sec must be an int in 1..86400, got {v!r}"
    for k in ("f2p_all_passed", "p2p_all_passed"):
        if k in rec and rec[k] is not None and not isinstance(rec[k], bool):
            return f"{k} must be a bool or null, got {rec[k]!r}"
    if "tamper_files" in rec:
        v = rec["tamper_files"]
        if not isinstance(v, list) or any(not isinstance(x, str) for x in v):
            return f"tamper_files must be a list of strings, got {v!r}"
    if "p2p_total" in rec:
        v = rec["p2p_total"]
        if isinstance(v, bool) or not isinstance(v, int) or v < 0:
            return f"p2p_total must be an int >= 0, got {v!r}"
    for k in ("agent_seconds", "cost_usd"):
        if k in rec:
            v = rec[k]
            if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v) or v < 0:
                return f"{k} must be a finite number >= 0, got {v!r}"
    return None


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
        # A missing candidate must refuse by name: load_doc's
        # missing-file [] default is for first-time destinations,
        # and reusing it here made typo'd paths silently merge 0.
        if not Path(cand_path).is_file():
            print(f"refusing to merge: candidate not found: {cand_path}", file=sys.stderr)
            return 1
        cand = load_doc(Path(cand_path))
        for rec in cand["records"]:
            reason = validate_candidate(rec)
            if reason is not None:
                print(f"refusing to merge: {reason}: "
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
    try:
        out_path.parent.mkdir(parents=True, exist_ok=True)
    except OSError as e:
        print(f"refusing to merge: cannot create output directory {out_path.parent}: {e}",
              file=sys.stderr)
        return 1
    write_atomic(out_path, json.dumps(doc, indent=2))
    print(f"merged {appended} record(s), skipped {skipped} exact duplicate(s); "
          f"{len(records)} total in {out_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
