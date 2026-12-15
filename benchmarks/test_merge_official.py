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
import sys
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

    def test_nonfinite_nested_gate(self):
        # Direct pins (cycle 898): the nested _nonfinite scan
        # inside validate_candidate had mutation-net coverage
        # only. It runs before any field checks, walks lists
        # and dict values at any depth, and ignores bools,
        # ints, and numeric-looking strings.
        want = "record contains non-finite numbers"
        for extra in [
            {"cost_usd": float("nan")},
            {"mystery": float("inf")},
            {"mystery": {"a": [{"b": float("-inf")}]}},
            {"mystery": [1, [2, float("nan")]]},
            {"mystery": {"deep": {"deeper": [0.0, float("inf")]}}},
        ]:
            self.assertEqual(
                merge_official.validate_candidate(base(**extra)), want, extra
            )
        # Finite nested values (incl. bools and "inf" strings)
        # pass the gate; the gate also precedes field checks.
        for extra in [
            {"mystery": {"a": [1, 2.5, {"b": True}], "c": "inf"}},
            {"mystery": [1e308, -0.0, 3]},
            {"mystery": [True, False, None]},
        ]:
            self.assertIsNone(
                merge_official.validate_candidate(base(**extra)), extra
            )
        rec = base(mystery=float("nan"))
        del rec["agent"]
        self.assertEqual(merge_official.validate_candidate(rec), want)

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


class MergeMainFlowTests(unittest.TestCase):
    """merge_official.main() flow pins (cycle 720): valid
    appends land with a recomputed summary; exact duplicates
    skip (canonical key-order-insensitive); superseding
    records refuse unwritten without --allow-supersede and
    append with a warning with it (summary last-wins);
    missing/invalid candidates refuse with the destination
    byte-identical; bare-list candidates accepted; a bare
    run recomputes a stale summary; corrupt existing
    destination records refuse at load."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="merge-main-"))
        self.out = self.tmp / "official.json"
        self.cand = self.tmp / "cand.json"

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def write_out(self, records, summary=None):
        doc = {"records": records}
        if summary is not None:
            doc["summary_by_agent"] = summary
        self.out.write_text(json.dumps(doc, indent=2), encoding="utf-8")

    def write_cand(self, obj):
        self.cand.write_text(json.dumps(obj), encoding="utf-8")

    def run_main(self, *extra):
        import contextlib
        import io

        out_buf, err_buf = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out_buf), \
             contextlib.redirect_stderr(err_buf):
            rc = merge_official.main(
                [str(self.cand), "--out", str(self.out), *extra])
        return rc, out_buf.getvalue(), err_buf.getvalue()

    def test_uncreatable_output_dir_refused_by_name(self):
        # Output-dir creation failure pin (cycle 813): the
        # mkdir is wrapped - rc 1 with the named refusal on
        # stderr, nothing merged, no traceback.
        import contextlib
        import io
        import os

        blocker = self.tmp / "blocker"
        blocker.write_text("file not dir\n", encoding="utf-8")
        out_path = blocker / "sub" / "official.json"
        self.write_cand({"records": [base()]})
        out_buf, err_buf = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out_buf), \
             contextlib.redirect_stderr(err_buf):
            rc = merge_official.main(
                [str(self.cand), "--out", str(out_path)])
        self.assertEqual(rc, 1)
        self.assertIn("cannot create output directory", err_buf.getvalue())
        self.assertNotIn("merged", out_buf.getvalue())
        self.assertTrue(os.path.isfile(blocker))

    def test_readonly_output_write_propagates_oserror(self):
        # Unwrapped write_atomic pin (cycle 813): unlike
        # the mkdir probe, the write itself is not wrapped
        # - a read-only output directory surfaces a raw
        # PermissionError and the prior destination bytes
        # survive untouched (temp+rename never landed).
        import os

        self.write_out([base()])
        before = self.out.read_bytes()
        self.write_cand({"records": [base(instance_id="x-2")]})
        os.chmod(self.tmp, 0o555)
        try:
            with self.assertRaises(PermissionError):
                self.run_main()
        finally:
            os.chmod(self.tmp, 0o755)
        self.assertEqual(self.out.read_bytes(), before)

    def test_valid_append_and_summary_recompute(self):
        self.write_out([])
        self.write_cand({"records": [
            base(prompt_tokens=100, completion_tokens=23,
                 total_tokens_reported=7, agent_seconds=12.55,
                 cost_usd=0.1234567),
            base(instance_id="x-2", resolved=False, trial=2,
                 prompt_tokens=999),
        ]})
        rc, out, _err = self.run_main()
        self.assertEqual(rc, 0)
        self.assertIn("merged 2 record(s), skipped 0 exact duplicate(s); "
                      "2 total", out)
        doc = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(len(doc["records"]), 2)
        s = doc["summary_by_agent"]["autobuild"]
        # Trial-1 only: trial-2 record excluded from summary.
        self.assertEqual(s["instances"], 1)
        self.assertEqual(s["resolved"], 1)
        self.assertEqual(s["tokens"], 130)
        self.assertEqual(s["agent_seconds"], 12.6)  # round 1dp
        self.assertEqual(s["cost_usd"], 0.123457)  # round 6dp
        self.assertEqual(
            s["note"],
            "trial-1 records only; repeat trials stored separately in records[]")
        # merge writes indent=2 JSON without trailing newline.
        self.assertFalse(self.out.read_text(encoding="utf-8").endswith("\n"))

    def test_exact_duplicate_skipped_key_order_insensitive(self):
        rec = base()
        self.write_out([rec])
        # Same record, keys in a different file order.
        shuffled = {k: rec[k] for k in reversed(list(rec))}
        self.write_cand({"records": [shuffled, base(instance_id="x-2")]})
        rc, out, _err = self.run_main()
        self.assertEqual(rc, 0)
        self.assertIn("merged 1 record(s), skipped 1 exact duplicate(s); "
                      "2 total", out)
        self.assertEqual(len(json.loads(self.out.read_text(encoding="utf-8"))["records"]), 2)

    def test_supersede_refused_then_allowed_last_wins(self):
        self.write_out([base(resolved=True)])
        before = self.out.read_bytes()
        self.write_cand({"records": [base(resolved=False)]})
        rc, _out, err = self.run_main()
        self.assertEqual(rc, 1)
        self.assertIn("already exists with different content", err)
        self.assertIn("--allow-supersede", err)
        self.assertEqual(self.out.read_bytes(), before)
        rc, _out, err = self.run_main("--allow-supersede")
        self.assertEqual(rc, 0)
        self.assertIn("warning: appending superseding record", err)
        doc = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(len(doc["records"]), 2)
        s = doc["summary_by_agent"]["autobuild"]
        self.assertEqual((s["instances"], s["resolved"]), (1, 0))

    def test_missing_and_invalid_candidates_refuse_unwritten(self):
        import contextlib
        import io

        self.write_out([base()])
        before = self.out.read_bytes()
        err_buf = io.StringIO()
        with contextlib.redirect_stderr(err_buf):
            rc = merge_official.main(
                [str(self.tmp / "nope.json"), "--out", str(self.out)])
        self.assertEqual(rc, 1)
        self.assertIn("candidate not found", err_buf.getvalue())
        self.assertEqual(self.out.read_bytes(), before)
        # Invalid record in dict-form candidate: load_doc
        # validates at load and refuses via SystemExit.
        self.write_cand({"records": [base(trial=0)]})
        with self.assertRaises(SystemExit) as cm:
            self.run_main()
        self.assertIn("invalid existing record", str(cm.exception))
        self.assertEqual(self.out.read_bytes(), before)
        # Invalid record in bare-list candidate: load_doc wraps
        # without validating; main()'s candidate check refuses
        # with rc=1 and the reason printed.
        self.write_cand([base(trial=0)])
        rc2, _o, err2 = self.run_main()
        self.assertEqual(rc2, 1)
        self.assertIn("refusing to merge", err2)
        self.assertIn("trial must be an int >= 1", err2)
        self.assertEqual(self.out.read_bytes(), before)

    def test_bare_list_candidate_and_bare_run_recompute(self):
        self.write_out([base(resolved=True)],
                       summary={"autobuild": {"instances": 99}})
        self.write_cand([base(instance_id="x-2", resolved=False)])
        rc, _out, _err = self.run_main()
        self.assertEqual(rc, 0)
        doc = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(len(doc["records"]), 2)
        self.assertEqual(
            doc["summary_by_agent"]["autobuild"]["instances"], 2)
        # Bare run (no candidates) recomputes a stale summary.
        doc["summary_by_agent"]["autobuild"]["instances"] = 99
        self.out.write_text(json.dumps(doc), encoding="utf-8")
        import contextlib
        import io

        with contextlib.redirect_stdout(io.StringIO()):
            rc = merge_official.main(["--out", str(self.out)])
        self.assertEqual(rc, 0)
        fixed = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(
            fixed["summary_by_agent"]["autobuild"]["instances"], 2)

    def test_corrupt_existing_destination_refused_at_load(self):
        self.out.write_text(
            json.dumps({"records": [base(trial=0)]}), encoding="utf-8")
        self.write_cand({"records": [base(instance_id="x-2")]})
        with self.assertRaises(SystemExit) as cm:
            merge_official.main([str(self.cand), "--out", str(self.out)])
        self.assertIn("invalid existing record", str(cm.exception))

    def test_recompute_summary_direct_pins(self):
        records = [
            base(instance_id="a", agent_seconds=None, cost_usd=None,
                 prompt_tokens=None),
            base(instance_id="b", status="infra_fail", resolved=False,
                 agent_seconds=2.25, cost_usd=0.0000004),
            base(instance_id="a", resolved=False),  # supersedes first
            base(instance_id="c", trial=3, resolved=True),
        ]
        s = merge_official.recompute_summary(records)["autobuild"]
        self.assertEqual(s["instances"], 2)
        self.assertEqual(s["resolved"], 0)
        self.assertEqual(s["infra_fail"], 1)
        self.assertEqual(s["tokens"], 0)  # None tokens count as 0
        self.assertEqual(s["agent_seconds"], 2.2)  # round-half-even 1dp
        self.assertEqual(s["cost_usd"], 0.0)  # 4e-7 rounds to 0.0 at 6dp


class RecomputeSummaryEdgePinTests(unittest.TestCase):
    """recompute_summary/key_of/canonical edge pins (cycle
    755 supplement): test_recompute_summary_direct_pins
    covers None coercion, last-wins, trial>1 exclusion and
    round-half-even. Edges pinned here: the three-field
    token sum with real values, trial=0 inclusion (only
    trial>1 is excluded), default-trial dedupe interplay,
    missing-field records, multi-agent separation, the
    exact note string, nonzero 6dp cost rounding, and
    key_of/canonical direct semantics."""

    def test_tokens_three_field_sum(self):
        records = [
            {"agent": "a", "instance_id": "i1", "prompt_tokens": 10,
             "completion_tokens": 5, "total_tokens_reported": 3},
            {"agent": "a", "instance_id": "i2", "prompt_tokens": 7},
            {"agent": "a", "instance_id": "i3", "completion_tokens": None,
             "total_tokens_reported": None},
        ]
        s = merge_official.recompute_summary(records)["a"]
        self.assertEqual(s["tokens"], 18 + 7)

    def test_trial_zero_included_and_default_dedupes(self):
        records = [
            {"agent": "a", "instance_id": "i", "trial": 0, "resolved": True},
            {"agent": "a", "instance_id": "j", "trial": 2, "resolved": True},
            {"agent": "a", "instance_id": "k"},  # trial defaults to 1
            {"agent": "a", "instance_id": "k", "trial": 1, "resolved": True},
        ]
        s = merge_official.recompute_summary(records)["a"]
        # i (trial 0) and k (default then explicit trial 1,
        # last wins) counted; j (trial 2) excluded entirely.
        self.assertEqual(s["instances"], 2)
        self.assertEqual(s["resolved"], 2)

    def test_missing_fields_and_empty(self):
        self.assertEqual(merge_official.recompute_summary([]), {})
        s = merge_official.recompute_summary(
            [{"agent": "a", "instance_id": "i"}])["a"]
        self.assertEqual(s["instances"], 1)
        self.assertEqual(s["resolved"], 0)
        self.assertEqual(s["infra_fail"], 0)
        self.assertEqual(s["agent_seconds"], 0.0)
        self.assertEqual(s["tokens"], 0)
        self.assertEqual(s["cost_usd"], 0.0)

    def test_multi_agent_and_note_and_rounding(self):
        records = [
            {"agent": "a", "instance_id": "i", "agent_seconds": 2.26,
             "cost_usd": 1.23456789, "status": "error"},
            {"agent": "b", "instance_id": "i", "resolved": True},
        ]
        summary = merge_official.recompute_summary(records)
        self.assertEqual(summary["a"]["instances"], 1)
        self.assertEqual(summary["b"]["instances"], 1)
        self.assertEqual(summary["b"]["resolved"], 1)
        # status "error" is not an infra failure.
        self.assertEqual(summary["a"]["infra_fail"], 0)
        self.assertEqual(summary["a"]["agent_seconds"], 2.3)
        self.assertEqual(summary["a"]["cost_usd"], 1.234568)
        self.assertEqual(
            summary["a"]["note"],
            "trial-1 records only; repeat trials stored separately in records[]",
        )

    def test_key_of_and_canonical_direct(self):
        self.assertEqual(
            merge_official.key_of({"agent": "a", "instance_id": "i"}),
            ("a", "i", 1),
        )
        self.assertEqual(merge_official.key_of({}), (None, None, 1))
        self.assertEqual(
            merge_official.key_of(
                {"agent": "a", "instance_id": "i", "trial": 3}),
            ("a", "i", 3),
        )
        # canonical is key-order insensitive, recursively.
        self.assertEqual(
            merge_official.canonical({"b": 1, "a": {"y": 2, "x": 3}}),
            merge_official.canonical({"a": {"x": 3, "y": 2}, "b": 1}),
        )


class LoadDocPinTests(unittest.TestCase):
    """merge_official.load_doc pins (cycle 738): missing
    file loads empty; bare-list documents wrap unvalidated
    (candidate validation happens in main), dict documents
    validate every existing record at load; BOM accepted;
    invalid UTF-8/JSON and wrong shapes refused by name."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="merge-loaddoc-"))
        self.path = self.tmp / "doc.json"

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def load_raw(self, raw: bytes):
        self.path.write_bytes(raw)
        return merge_official.load_doc(self.path)

    def load_obj(self, obj):
        return self.load_raw(json.dumps(obj).encode("utf-8"))

    def assertRefused(self, needle, fn):
        with self.assertRaises(SystemExit) as cm:
            fn()
        self.assertIn(needle, str(cm.exception))

    def test_missing_file_loads_empty(self):
        self.assertEqual(merge_official.load_doc(self.path),
                         {"records": []})

    def test_bare_list_wraps_unvalidated(self):
        # Even a record main() would refuse loads fine here:
        # bare lists are candidate-shaped (validated later).
        doc = self.load_obj([{"trial": 0}])
        self.assertEqual(doc, {"records": [{"trial": 0}]})
        doc = self.load_obj([])
        self.assertEqual(doc, {"records": []})

    def test_dict_form_validates_existing_records(self):
        doc = self.load_obj({"records": [base()]})
        self.assertEqual(len(doc["records"]), 1)
        self.assertRefused(
            "invalid existing record",
            lambda: self.load_obj({"records": [base(trial=0)]}))
        self.assertRefused(
            "invalid existing record",
            lambda: self.load_obj({"records": [base(resolved="yes")]}))
        self.assertRefused(
            "invalid existing record",
            lambda: self.load_obj({"records": [7]}))

    def test_shape_and_encoding_refusals(self):
        self.assertRefused("invalid UTF-8",
                           lambda: self.load_raw(b"\xff\xfe{}"))
        self.assertRefused("invalid JSON",
                           lambda: self.load_raw(b"{no"))
        for payload in ('"x"', '7', '{}', '{"records": {}}',
                        '{"records": null}', '{"other": []}'):
            self.assertRefused(
                "records list",
                lambda p=payload: self.load_raw(p.encode("utf-8")))
        # BOM-prefixed dict documents load (utf-8-sig).
        raw = b"\xef\xbb\xbf" + json.dumps(
            {"records": [base()]}).encode("utf-8")
        self.assertEqual(len(self.load_raw(raw)["records"]), 1)


class MergeSubprocessPinTests(unittest.TestCase):
    """Subprocess pins (cycle 953): main() flow is exercised
    in-process with patched paths elsewhere; the real
    interpreter invocation - argparse surfaces (--help exit
    0, unknown-flag exit 2), missing-candidate refusal at
    exit 1 before any output is written, and a valid merge
    writing the destination - was unpinned.
    """

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="merge-sub-"))
        self.script = Path(__file__).resolve().with_name("merge_official.py")
        self.out = self.tmp / "official.json"

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_script(self, *args):
        import subprocess

        return subprocess.run(
            [sys.executable, str(self.script), *args],
            capture_output=True, text=True, timeout=60,
        )

    def test_help_unknown_and_missing_candidate(self):
        proc = self.run_script("--help")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("usage:", proc.stdout)

        proc = self.run_script("--bogus-flag")
        self.assertEqual(proc.returncode, 2, (proc.stdout, proc.stderr))
        self.assertIn("usage:", proc.stderr)

        proc = self.run_script(
            str(self.tmp / "missing-candidate.json"), "--out", str(self.out))
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("candidate not found", proc.stderr)
        self.assertFalse(self.out.exists())

    def test_empty_candidate_and_nested_out_subprocess(self):
        # Empty candidate + nested out (cycle 974): an
        # empty records candidate merges at exit 0 writing
        # a well-formed empty store, and --out parents are
        # created on demand (mkdir parents) instead of
        # failing the merge after the counts print.
        # Verified manually first in a temp dir.
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            empty = root / "empty.json"
            empty.write_text('{"records": []}', encoding="utf-8")
            proc = self.run_script(str(empty), "--out", str(self.out))
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertIn("merged 0 record(s), skipped 0", proc.stdout)
            self.assertIn("0 total", proc.stdout)
            stored = json.loads(self.out.read_text(encoding="utf-8"))
            self.assertEqual(stored, {"records": [], "summary_by_agent": {}})

            cand = root / "cand.json"
            cand.write_text(json.dumps({"records": [base()]}),
                            encoding="utf-8")
            nested = root / "deep" / "deeper" / "official.json"
            proc = self.run_script(str(cand), "--out", str(nested))
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertIn("merged 1 record(s)", proc.stdout)
            stored = json.loads(nested.read_text(encoding="utf-8"))
            self.assertEqual(stored["records"], [base()])

    def test_bare_list_and_duplicate_skip_subprocess(self):
        # Bare-list wrap + exact-duplicate skip (cycle
        # 973): a bare JSON list candidate wraps into the
        # records form and merges; an exact duplicate record
        # within one candidate merges once and reports the
        # skip count, never double-counting the record.
        # Verified manually first in a temp dir.
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            bare = Path(tmp) / "bare.json"
            bare.write_text(json.dumps([base()]), encoding="utf-8")
            proc = self.run_script(str(bare), "--out", str(self.out))
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertIn("merged 1 record(s), skipped 0", proc.stdout)
            stored = json.loads(self.out.read_text(encoding="utf-8"))
            self.assertEqual(stored["records"], [base()])

            dup = Path(tmp) / "dup.json"
            dup.write_text(
                json.dumps({"records": [base(), base()]}),
                encoding="utf-8")
            out2 = Path(tmp) / "second.json"
            proc = self.run_script(str(dup), "--out", str(out2))
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertIn("merged 1 record(s), skipped 1 exact duplicate(s)",
                          proc.stdout)
            stored = json.loads(out2.read_text(encoding="utf-8"))
            self.assertEqual(stored["records"], [base()])

    def test_bom_candidate_merges_subprocess(self):
        # BOM candidate (cycle 970): merge load_doc decodes
        # utf-8-sig, so a BOM-prefixed candidate merges
        # cleanly (contrast compare.py strict utf-8 refusal,
        # pinned in test_compare). Verified manually first.
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            cand = Path(tmp) / "cand-bom.json"
            cand.write_bytes(
                b"\xef\xbb\xbf"
                + json.dumps({"records": [base()]}).encode())
            out = Path(tmp) / "official.json"
            proc = self.run_script(str(cand), "--out", str(out))
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertIn("merged 1 record(s)", proc.stdout)
            stored = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(stored["records"], [base()])

    def test_valid_merge_subprocess(self):
        cand = self.tmp / "cand.json"
        cand.write_text(json.dumps({"records": [base()]}), encoding="utf-8")
        proc = self.run_script(str(cand), "--out", str(self.out))
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("merged 1 record(s)", proc.stdout)
        stored = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(stored["records"], [base()])


if __name__ == "__main__":
    unittest.main()
