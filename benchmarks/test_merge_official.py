#!/usr/bin/env python3
"""Unit tests for merge_official candidate validation.

The merge validator mirrors compare.py's record field checks:
every typed field a downstream reader trusts (patch text,
patch_truncated, patch_bytes, eval_timeout_sec, per-test
verdicts, reasoning tokens, tool_calls) is refused by name when
mistyped, so a bad candidate cannot enter the append-only
official records through the merge path.
"""

import importlib.util
import json
import unittest
from pathlib import Path

_spec = importlib.util.spec_from_file_location(
    "merge_official", Path(__file__).with_name("merge_official.py")
)
merge_official = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(merge_official)


def base(**extra):
    r = {"agent": "autobuild", "instance_id": "x-1", "trial": 1, "resolved": True}
    r.update(extra)
    return r


class ValidateCandidateFieldTests(unittest.TestCase):
    def test_valid_record_with_new_fields(self):
        rec = base(
            patch="diff --git a/x b/x\n+hi\n",
            patch_truncated=True,
            patch_bytes=30,
            eval_timeout_sec=1800,
            f2p_all_passed=False,
            p2p_all_passed=None,
            reasoning_tokens=12,
            tool_calls=7,
        )
        self.assertIsNone(merge_official.validate_candidate(rec))

    def test_bad_new_fields_refused_by_name(self):
        for extra in [
            {"patch": 123},
            {"patch": ["x"]},
            {"patch_truncated": "yes"},
            {"patch_truncated": 0},
            {"patch_bytes": "123"},
            {"patch_bytes": -1},
            {"patch_bytes": True},
            {"eval_timeout_sec": 0},
            {"eval_timeout_sec": True},
            {"eval_timeout_sec": "900"},
            {"eval_timeout_sec": 86401},
            {"f2p_all_passed": "true"},
            {"p2p_all_passed": 0},
            {"reasoning_tokens": -1},
            {"reasoning_tokens": 2.5},
            {"tool_calls": "7"},
            {"tamper_files": "conftest.py"},
            {"tamper_files": [1]},
            {"p2p_total": "141"},
            {"p2p_total": -1},
            {"p2p_total": False},
        ]:
            reason = merge_official.validate_candidate(base(**extra))
            self.assertIsNotNone(reason, repr(extra))
            field = next(iter(extra))
            self.assertIn(field, reason, repr(extra))


class MergeMutationNetTests(unittest.TestCase):
    """Merge mutation net (cycle 632): candidate records
    mutated across typed and unknown fields must either
    refuse the merge unwritten (return 1 / SystemExit, dest
    byte-identical) or merge into a destination that stays
    strict-JSON-clean: every record re-validates, no
    non-finite numbers anywhere (known or unknown fields),
    summary matches recompute_summary. Legit merges
    (exact dupes skipped, new keys appended, superseding
    only with the flag) must keep working."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="merge-mut-"))
        self.dest = self.tmp / "official.json"
        self.base_records = [
            base(),
            base(instance_id="y-2", resolved=False,
                 prompt_tokens=10, completion_tokens=5,
                 cost_usd=0.25),
        ]
        self.dest.write_text(
            json.dumps({"records": self.base_records}), encoding="utf-8"
        )

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_mutated_candidates_refuse_unwritten_or_merge_clean(self):
        import copy
        import random

        rng = random.Random(632632)
        wrong_pool = [None, True, 1, 1.5, -1, "x", [], {},
                      float("nan"), float("inf"), float("-inf")]
        successes = 0
        refusals = 0

        def strict_loads(text):
            def _reject(x):
                raise ValueError(f"non-strict JSON constant {x}")
            return json.loads(text, parse_constant=_reject)

        for _ in range(600):
            before = self.dest.read_bytes()
            cand_records = []
            for _ in range(rng.randrange(1, 4)):
                kind = rng.random()
                if kind < 0.2:
                    cand_records.append(copy.deepcopy(rng.choice(self.base_records)))
                elif kind < 0.45:
                    r = base(instance_id=f"new-{rng.randrange(100000)}",
                             trial=rng.choice([1, 1, 2]),
                             prompt_tokens=rng.randrange(1000),
                             cost_usd=rng.random())
                    cand_records.append(r)
                elif kind < 0.6:
                    # Superseding same-key different content.
                    cand_records.append(base(resolved=False, trial=1))
                else:
                    r = base(instance_id=f"mut-{rng.randrange(100000)}")
                    for _ in range(rng.randrange(1, 3)):
                        field = rng.choice(
                            ["agent", "instance_id", "trial", "resolved",
                             "status", "prompt_tokens", "cost_usd",
                             "agent_seconds", "patch", "tamper_files",
                             "eval_timeout_sec", "mystery",
                             "nested", "reasoning_dropped"])
                        if rng.random() < 0.15 and field in r:
                            r.pop(field, None)
                        elif field == "mystery":
                            r[field] = rng.choice(wrong_pool)
                        elif field == "nested":
                            r[field] = {"deep": [rng.choice(wrong_pool)]}
                        else:
                            r[field] = rng.choice(wrong_pool)
                    cand_records.append(r)
            cand_path = self.tmp / "cand.json"
            payload = (cand_records if rng.random() < 0.3
                       else {"records": cand_records})
            cand_path.write_text(json.dumps(payload), encoding="utf-8")
            argv = [str(cand_path), "--out", str(self.dest)]
            if rng.random() < 0.3:
                argv.append("--allow-supersede")
            try:
                rc = merge_official.main(argv)
            except SystemExit:
                refusals += 1
                self.assertEqual(self.dest.read_bytes(), before,
                                 "refusal (SystemExit) wrote to dest")
                continue
            if rc != 0:
                refusals += 1
                self.assertEqual(self.dest.read_bytes(), before,
                                 "refusal (rc=1) wrote to dest")
                continue
            successes += 1
            doc = strict_loads(self.dest.read_text(encoding="utf-8"))
            for rec in doc["records"]:
                self.assertIsNone(merge_official.validate_candidate(rec),
                                  f"merged record invalid: {rec!r}")
            self.assertEqual(doc.get("summary_by_agent"),
                             merge_official.recompute_summary(doc["records"]))
            canon = [merge_official.canonical(r) for r in doc["records"]]
            self.assertEqual(len(canon), len(set(canon)),
                             "exact duplicates in merged records")
        self.assertTrue(successes > 50, f"barely merged: {successes}")
        self.assertTrue(refusals > 50, f"barely refused: {refusals}")


if __name__ == "__main__":
    unittest.main()
