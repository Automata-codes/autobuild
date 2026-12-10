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


if __name__ == "__main__":
    unittest.main()
