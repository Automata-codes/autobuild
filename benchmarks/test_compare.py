#!/usr/bin/env python3
"""Unit tests for compare.py's trial-1 headline aggregation.

Headline rates are trial-1 per (agent, instance), deduplicated
with the last record winning. Infra failures (setup failures
that were never graded) are counted separately so the generated
headline can disclose them instead of silently folding them
into the denominator.
"""

import importlib.util
import json
import sys
import unittest
from pathlib import Path

_spec = importlib.util.spec_from_file_location(
    "compare", Path(__file__).with_name("compare.py")
)
compare = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(compare)

_spec_merge = importlib.util.spec_from_file_location(
    "merge_official", Path(__file__).with_name("merge_official.py")
)
merge_official = importlib.util.module_from_spec(_spec_merge)
_spec_merge.loader.exec_module(merge_official)


def rec(agent, inst, resolved=False, status=None, trial=1):
    r = {"agent": agent, "instance_id": inst, "resolved": resolved, "trial": trial}
    if status:
        r["status"] = status
    return r


class Trial1ByAgentTests(unittest.TestCase):
    def test_counts_resolved_total_and_infra(self):
        records = [
            rec("autobuild", "a", resolved=True),
            rec("autobuild", "b"),
            rec("autobuild", "c", status="infra_fail"),
            rec("codex", "a", resolved=True),
            rec("codex", "b", resolved=True),
        ]
        by_agent, dupes = compare.trial1_by_agent(records)
        self.assertEqual(by_agent["autobuild"], [1, 3, 1, 0])
        self.assertEqual(by_agent["codex"], [2, 2, 0, 0])
        self.assertEqual(dupes, 0)

    def test_repeat_trials_excluded_from_headline(self):
        records = [
            rec("autobuild", "a", resolved=True),
            rec("autobuild", "a", resolved=False, trial=2),
            rec("autobuild", "b", trial=3),
        ]
        by_agent, dupes = compare.trial1_by_agent(records)
        self.assertEqual(by_agent["autobuild"], [1, 1, 0, 0])
        self.assertEqual(dupes, 0)

    def test_superseding_record_wins_and_counts_as_dupe(self):
        # Same (agent, instance, trial) key twice: last wins, so
        # an infra-fail superseded by a resolved retry leaves no
        # infra in the headline counts.
        records = [
            rec("autobuild", "a", status="infra_fail"),
            rec("autobuild", "a", resolved=True),
        ]
        by_agent, dupes = compare.trial1_by_agent(records)
        self.assertEqual(by_agent["autobuild"], [1, 1, 0, 0])
        self.assertEqual(dupes, 1)

    def test_missing_trial_defaults_to_one(self):
        records = [{"agent": "autobuild", "instance_id": "a", "resolved": True}]
        by_agent, _dupes = compare.trial1_by_agent(records)
        self.assertEqual(by_agent["autobuild"], [1, 1, 0, 0])

    def test_repeat_consistency_all_and_any(self):
        # Trial-1 headline hides run-to-run consistency: over
        # instances with >1 deduped trial, report all-pass
        # (pass^k-style) and any-pass (pass@k-style) counts.
        records = [
            rec("autobuild", "a", resolved=True),
            rec("autobuild", "a", resolved=True, trial=2),
            rec("autobuild", "b", resolved=True),
            rec("autobuild", "b", resolved=False, trial=2),
            rec("autobuild", "b", resolved=True, trial=3),
            rec("autobuild", "c", resolved=True),
            rec("codex", "x", resolved=False),
            rec("codex", "x", resolved=False, trial=2),
        ]
        stats = compare.repeat_consistency_by_agent(records)
        self.assertEqual(stats["autobuild"], [2, 1, 2])
        self.assertEqual(stats["codex"], [1, 0, 0])

    def test_repeat_consistency_superseding_record_wins_per_trial(self):
        records = [
            rec("autobuild", "a", resolved=True),
            rec("autobuild", "a", resolved=False),
            rec("autobuild", "a", resolved=True, trial=2),
        ]
        stats = compare.repeat_consistency_by_agent(records)
        self.assertEqual(stats["autobuild"], [1, 0, 1])


class AggregateResultsTests(unittest.TestCase):
    def test_empty_results_do_not_fall_back_to_summary(self):
        # Recompute-from-records policy: an explicitly empty
        # results list is the source of truth (zero tasks ran),
        # not a license to trust stored summary fields.
        agg = compare.aggregate_results(
            {"results": [], "passed": 9, "total": 9, "pass_rate": 1.0}
        )
        self.assertEqual(agg["passed"], 0)
        self.assertEqual(agg["total"], 0)
        self.assertEqual(agg["pass_rate"], 0)

    def test_absent_results_fall_back_to_summary(self):
        agg = compare.aggregate_results(
            {"passed": 3, "total": 4, "pass_rate": 0.75,
             "mean_seconds": 1.5, "mean_tool_calls": 2.5, "total_tool_errors": 7}
        )
        self.assertEqual(agg["passed"], 3)
        self.assertEqual(agg["total"], 4)
        self.assertEqual(agg["total_tool_errors"], 7)

    def test_nonempty_results_recompute_ignoring_summary(self):
        agg = compare.aggregate_results(
            {"results": [{"pass": True, "seconds": 2.0, "tool_calls": 3, "tool_errors": 1},
                         {"pass": False, "seconds": 4.0, "tool_calls": 5, "tool_errors": 2}],
             "passed": 99, "total": 99}
        )
        self.assertEqual(agg["passed"], 1)
        self.assertEqual(agg["total"], 2)
        self.assertEqual(agg["pass_rate"], 0.5)
        self.assertEqual(agg["mean_seconds"], 3.0)


class RecordFieldValidationTests(unittest.TestCase):
    """Newer record fields (patch text cycle 431, reasoning
    tokens 428, per-test verdicts 402, eval timeout 440) must be
    type-checked at load in every reader, mirrored with the
    merge validator — a mistyped patch/truncated/timeout field
    otherwise sails into published results."""

    def setUp(self):
        import tempfile

        self._old = compare.RESULTS
        self.tmp = Path(tempfile.mkdtemp(prefix="compare-load-"))
        compare.RESULTS = self.tmp

    def tearDown(self):
        import shutil

        compare.RESULTS = self._old
        shutil.rmtree(self.tmp, ignore_errors=True)

    def load_records(self, records):
        path = self.tmp / "official.json"
        path.write_text(json.dumps({"records": records}), encoding="utf-8")
        return compare.load("official.json")

    def base(self, **extra):
        r = {"agent": "autobuild", "instance_id": "x-1", "resolved": True}
        r.update(extra)
        return r

    def test_valid_new_fields_load(self):
        data = self.load_records([
            self.base(
                patch="diff --git a/x b/x\n+hi\n",
                patch_truncated=False,
                patch_bytes=30,
                eval_timeout_sec=1800,
                f2p_all_passed=True,
                p2p_all_passed=None,
                reasoning_tokens=12,
            )
        ])
        self.assertEqual(len(data["records"]), 1)

    def test_bad_new_fields_refused_by_name(self):
        for extra in [
            {"patch": 123},
            {"patch": []},
            {"patch_truncated": "yes"},
            {"patch_truncated": 1},
            {"reasoning_dropped": "yes"},
            {"reasoning_dropped": 1},
            {"patch_bytes": "123"},
            {"patch_bytes": -1},
            {"eval_timeout_sec": 0},
            {"eval_timeout_sec": True},
            {"eval_timeout_sec": "900"},
            {"eval_timeout_sec": 86401},
            {"f2p_all_passed": "true"},
            {"p2p_all_passed": 1},
            {"reasoning_tokens": -1},
            {"reasoning_tokens": 1.5},
            {"tamper_files": "conftest.py"},
            {"tamper_files": [1]},
            {"tamper_files": [None]},
            {"p2p_total": "141"},
            {"p2p_total": -1},
            {"p2p_total": True},
        ]:
            with self.assertRaises(SystemExit) as cm:
                self.load_records([self.base(**extra)])
            field = next(iter(extra))
            self.assertIn(field, str(cm.exception), repr(extra))


class HeadlineDisclosureTests(unittest.TestCase):
    """An agent present in official records but with no trial-1
    records must still appear in the published headline - as an
    explicit no-trial-1 disclosure - instead of vanishing from
    the comparison silently (silent omissions corrupt the
    denominator story exactly like silent caps do)."""

    def setUp(self):
        import tempfile

        self._old = compare.RESULTS
        self.tmp = Path(tempfile.mkdtemp(prefix="compare-headline-"))
        compare.RESULTS = self.tmp

    def tearDown(self):
        import shutil

        compare.RESULTS = self._old
        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_main(self, records):
        (self.tmp / "official.json").write_text(
            json.dumps({"records": records}), encoding="utf-8")
        compare.main()
        return (self.tmp / "comparison.md").read_text(encoding="utf-8")

    def test_agent_without_trial1_disclosed_in_headline(self):
        md = self.run_main([
            {"agent": "alpha", "instance_id": "x-1", "resolved": True, "trial": 1},
            {"agent": "beta", "instance_id": "x-1", "resolved": True, "trial": 2},
            {"agent": "beta", "instance_id": "x-1", "resolved": False, "trial": 3},
            {"agent": "beta", "instance_id": "x-2", "resolved": True, "trial": 2},
        ])
        self.assertIn("alpha: 1/1 = 100%", md)
        beta_lines = [ln for ln in md.splitlines() if ln.startswith("- beta:")]
        self.assertEqual(len(beta_lines), 1, md)
        self.assertIn("no trial-1 records", beta_lines[0])
        self.assertIn("all-pass 0/1", beta_lines[0])

    def test_reasoning_dropped_disclosed_in_headline(self):
        # Degraded-run visibility (cycle 595): a trial-1
        # record with reasoning_dropped=true is disclosed
        # in that agent's headline line; absent/false
        # fields (all historical records) stay silent.
        md = self.run_main([
            {"agent": "alpha", "instance_id": "x-1", "resolved": True,
             "trial": 1, "reasoning_dropped": True},
            {"agent": "alpha", "instance_id": "x-2", "resolved": False,
             "trial": 1},
            {"agent": "beta", "instance_id": "x-1", "resolved": True,
             "trial": 1, "reasoning_dropped": False},
        ])
        alpha_lines = [ln for ln in md.splitlines() if ln.startswith("- alpha:")]
        self.assertEqual(len(alpha_lines), 1, md)
        self.assertIn("reasoning dropped in 1/2", alpha_lines[0])
        beta_lines = [ln for ln in md.splitlines() if ln.startswith("- beta:")]
        self.assertEqual(len(beta_lines), 1, md)
        self.assertNotIn("reasoning dropped", beta_lines[0])


class ResultsFieldValidationTests(unittest.TestCase):
    """run_bench result rows gained reasoning_tokens (cycle 428)
    and per-task limit fields (cycle 427); the results-array
    loader must type-check them (and the token/cost fields the
    detail table sums) like every other trusted field."""

    def setUp(self):
        import tempfile

        self._old = compare.RESULTS
        self.tmp = Path(tempfile.mkdtemp(prefix="compare-results-"))
        compare.RESULTS = self.tmp

    def tearDown(self):
        import shutil

        compare.RESULTS = self._old
        shutil.rmtree(self.tmp, ignore_errors=True)

    def load_results(self, results):
        path = self.tmp / "latest.json"
        path.write_text(json.dumps({"results": results}), encoding="utf-8")
        return compare.load("latest.json")

    def base(self, **extra):
        r = {"task": "t1", "pass": True, "seconds": 1.5}
        r.update(extra)
        return r

    def test_valid_result_with_new_fields_loads(self):
        data = self.load_results([
            self.base(
                reasoning_tokens=12,
                prompt_tokens=100,
                completion_tokens=10,
                cost_usd=0.0,
                agent_timeout_sec=900,
                max_turns=20,
                checker_timeout_sec=660,
            )
        ])
        self.assertEqual(len(data["results"]), 1)

    def test_bad_result_fields_refused_by_name(self):
        for extra in [
            {"reasoning_tokens": -1},
            {"reasoning_tokens": "12"},
            {"reasoning_dropped": "yes"},
            {"reasoning_dropped": 1},
            {"prompt_tokens": "x"},
            {"completion_tokens": 1.5},
            {"cost_usd": "free"},
            {"cost_usd": -1},
            {"agent_timeout_sec": 0},
            {"agent_timeout_sec": "900"},
            {"max_turns": 0},
            {"max_turns": True},
            {"checker_timeout_sec": 0},
            {"checker_timeout_sec": "660"},
        ]:
            with self.assertRaises(SystemExit) as cm:
                self.load_results([self.base(**extra)])
            field = next(iter(extra))
            self.assertIn(field, str(cm.exception), repr(extra))


class CompareMutationNetTests(unittest.TestCase):
    """Mutation net (cycle 627): mutated results files must
    either load cleanly (and then aggregate without crashing
    or violating headline invariants) or refuse by name with
    SystemExit from load() — never an unhandled exception.
    Mutations flip types/values/deletions across records,
    results and summary fields; load-success cases are also
    checked against an independent reference aggregation."""

    def setUp(self):
        import tempfile

        self._old = compare.RESULTS
        self.tmp = Path(tempfile.mkdtemp(prefix="compare-mut-"))
        compare.RESULTS = self.tmp

    def tearDown(self):
        import shutil

        compare.RESULTS = self._old
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_mutated_files_load_or_refuse_cleanly(self):
        import copy
        import random

        rng = random.Random(627627)
        base_data = {
            "records": [
                {"agent": "autobuild", "instance_id": "x-1",
                 "resolved": True, "trial": 1},
                {"agent": "autobuild", "instance_id": "x-1",
                 "resolved": False, "trial": 2,
                 "reasoning_dropped": True},
                {"agent": "codex", "instance_id": "x-1",
                 "resolved": True, "status": "infra_fail"},
                {"agent": "autobuild", "instance_id": "y-2",
                 "trial": 1},
            ],
            "results": [
                {"task": "t1", "pass": True, "seconds": 1.5,
                 "tool_calls": 3, "tool_errors": 0},
                {"task": "t2", "pass": False, "seconds": 2},
            ],
            "passed": 1, "total": 2, "pass_rate": 0.5,
        }
        wrong_pool = [None, True, False, 1, 1.5, "x", [], {}, -1,
                      10 ** 30, float("inf")]
        successes = 0
        refusals = 0
        path = self.tmp / "official.json"
        for _ in range(1500):
            data = copy.deepcopy(base_data)
            for _ in range(rng.randrange(1, 4)):
                where = rng.randrange(6)
                wrong = rng.choice(wrong_pool)
                recs = data.get("records")
                dict_recs = ([r for r in recs if isinstance(r, dict)]
                             if isinstance(recs, list) else [])
                res = data.get("results")
                dict_res = ([r for r in res if isinstance(r, dict)]
                            if isinstance(res, list) else [])
                if where == 0 and dict_recs:
                    r = rng.choice(dict_recs)
                    if rng.random() < 0.2 and r:
                        r.pop(rng.choice(list(r)), None)
                    elif r:
                        r[rng.choice(list(r))] = wrong
                elif where == 1 and dict_res:
                    r = rng.choice(dict_res)
                    if rng.random() < 0.2 and r:
                        r.pop(rng.choice(list(r)), None)
                    elif r:
                        r[rng.choice(list(r))] = wrong
                elif where == 2:
                    data["records"] = wrong
                elif where == 3:
                    data["results"] = wrong
                elif where == 4:
                    data[rng.choice(["passed", "total", "pass_rate",
                                      "mean_seconds"])] = wrong
                elif isinstance(recs, list) and recs:
                    recs.pop(rng.randrange(len(recs)))
            path.write_text(json.dumps(data), encoding="utf-8")
            try:
                loaded = compare.load("official.json")
            except SystemExit:
                refusals += 1
                continue
            successes += 1
            records = loaded.get("records") or []
            by_agent, dupes = compare.trial1_by_agent(records)
            # Independent reference aggregation from the
            # documented rules (last record wins, trial>1 out).
            by_key = {}
            total1 = 0
            for r in records:
                if r.get("trial", 1) > 1:
                    continue
                total1 += 1
                by_key[(r["agent"], r["instance_id"],
                        r.get("trial", 1))] = r
            expect = {}
            for (agent, _i, _t), r in by_key.items():
                a = expect.setdefault(agent, [0, 0, 0, 0])
                a[1] += 1
                a[0] += 1 if r.get("resolved") else 0
                a[2] += 1 if r.get("status") == "infra_fail" else 0
                a[3] += 1 if r.get("reasoning_dropped") else 0
            self.assertEqual(by_agent, expect)
            self.assertEqual(dupes, total1 - len(by_key))
            for resolved, total, infra, dropped in by_agent.values():
                self.assertTrue(0 <= resolved <= total)
                self.assertTrue(0 <= infra <= total)
                self.assertTrue(0 <= dropped <= total)
            for multi, all_pass, any_pass in (
                compare.repeat_consistency_by_agent(records).values()
            ):
                self.assertTrue(0 <= all_pass <= multi)
                self.assertTrue(0 <= any_pass <= multi)
                self.assertTrue(all_pass <= any_pass)
            agg = compare.aggregate_results(loaded)
            self.assertTrue(0 <= agg["passed"] <= agg["total"])
            self.assertTrue(0.0 <= agg["pass_rate"] <= 1.0)
        self.assertTrue(successes > 200, f"barely loaded: {successes}")
        self.assertTrue(refusals > 200, f"barely refused: {refusals}")


class CrossValidatorAgreementTests(unittest.TestCase):
    """Cross-validator agreement net (cycle 633): compare.py's
    load() and merge_official.validate_candidate claim to
    mirror each other's record field checks (both docstrings
    say so), but they are separate implementations that can
    drift. Mutated records on the shared typed fields must
    be accepted by both or refused by both; the two known
    intentional asymmetries (merge refuses empty agent /
    instance names and non-string status, compare accepts)
    are asserted separately."""

    SHARED_FIELDS = [
        "trial", "resolved", "prompt_tokens", "completion_tokens",
        "total_tokens_reported", "tool_calls", "patch_bytes",
        "reasoning_tokens", "patch", "patch_truncated",
        "reasoning_dropped", "eval_timeout_sec", "f2p_all_passed",
        "p2p_all_passed", "tamper_files", "p2p_total",
        "agent_seconds", "cost_usd",
    ]

    def setUp(self):
        import tempfile

        self._old = compare.RESULTS
        self.tmp = Path(tempfile.mkdtemp(prefix="compare-xval-"))
        compare.RESULTS = self.tmp

    def tearDown(self):
        import shutil

        compare.RESULTS = self._old
        shutil.rmtree(self.tmp, ignore_errors=True)

    def _compare_accepts(self, records):
        path = self.tmp / "official.json"
        path.write_text(json.dumps({"records": records}), encoding="utf-8")
        try:
            compare.load("official.json")
            return True
        except SystemExit:
            return False

    def test_shared_field_mutations_agree(self):
        import random

        rng = random.Random(633633)
        wrong_pool = [None, True, False, 1, 1.5, -1, "x", [], {},
                      float("nan"), float("inf"), 0, 86401]
        base_rec = {
            "agent": "autobuild", "instance_id": "x-1", "trial": 1,
            "resolved": True, "status": "ok",
            "prompt_tokens": 10, "completion_tokens": 5,
            "total_tokens_reported": 15, "tool_calls": 2,
            "patch_bytes": 30, "reasoning_tokens": 0,
            "patch": "diff", "patch_truncated": False,
            "reasoning_dropped": False, "eval_timeout_sec": 900,
            "f2p_all_passed": True, "p2p_all_passed": None,
            "tamper_files": [], "p2p_total": 50,
            "agent_seconds": 1.5, "cost_usd": 0.25,
        }
        both_accept = both_refuse = 0
        for _ in range(1200):
            rec = dict(base_rec)
            field = rng.choice(self.SHARED_FIELDS)
            if rng.random() < 0.15:
                rec.pop(field, None)
            else:
                rec[field] = rng.choice(wrong_pool)
            merge_ok = merge_official.validate_candidate(rec) is None
            compare_ok = self._compare_accepts([rec])
            self.assertEqual(
                merge_ok, compare_ok,
                f"validators disagree on {field}={rec.get(field)!r}: "
                f"merge_accepts={merge_ok} compare_accepts={compare_ok}",
            )
            if merge_ok:
                both_accept += 1
            else:
                both_refuse += 1
        self.assertTrue(both_accept > 50, f"barely accepted: {both_accept}")
        self.assertTrue(both_refuse > 50, f"barely refused: {both_refuse}")

    def test_merge_stricter_asymmetries_are_intentional(self):
        # Documented asymmetries: merge refuses empty/blank
        # agent or instance_id and non-string status;
        # compare.load accepts both (its aggregations are
        # type-safe on those fields).
        for extra in [
            {"agent": ""}, {"agent": "  "}, {"instance_id": ""},
            {"status": 123}, {"status": None},
        ]:
            rec = {"agent": "autobuild", "instance_id": "x-1",
                   "trial": 1, "resolved": True}
            rec.update(extra)
            self.assertIsNotNone(
                merge_official.validate_candidate(rec), repr(extra))
            self.assertTrue(self._compare_accepts([rec]), repr(extra))


class CompareLoadShapePinTests(unittest.TestCase):
    """compare.load() shape pins (cycle 718 supplement):
    file-level refusals (missing -> None, invalid UTF-8/JSON,
    non-object top level), results/records container and
    required-key shape, trap types (string "false" pass /
    resolved truthiness, bool-as-number, NaN/inf seconds and
    costs, trial bounds), and summary-field rules including
    null mean_* acceptance. Newer optional fields are pinned
    by the cycle-402+ suites; the 627 mutation net proves
    load-or-refuse-cleanly but does not pin each rule by name."""

    def setUp(self):
        import tempfile

        self._old = compare.RESULTS
        self.tmp = Path(tempfile.mkdtemp(prefix="compare-shape-"))
        compare.RESULTS = self.tmp
        self.path = self.tmp / "f.json"

    def tearDown(self):
        import shutil

        compare.RESULTS = self._old
        shutil.rmtree(self.tmp, ignore_errors=True)

    def load_raw(self, raw: bytes):
        self.path.write_bytes(raw)
        return compare.load("f.json")

    def load_obj(self, obj):
        return self.load_raw(json.dumps(obj).encode("utf-8"))

    def assertRefused(self, needle, fn):
        with self.assertRaises(SystemExit) as cm:
            fn()
        self.assertIn(needle, str(cm.exception))

    def test_file_level(self):
        self.assertIsNone(compare.load("missing.json"))
        self.assertRefused("invalid UTF-8", lambda: self.load_raw(b"\xff\xfe{}"))
        self.assertRefused("invalid JSON", lambda: self.load_raw(b"{no"))
        self.assertRefused("expected a JSON object", lambda: self.load_obj([1]))
        self.assertRefused("expected a JSON object", lambda: self.load_obj("x"))
        self.assertRefused("expected a JSON object", lambda: self.load_obj(7))
        # Empty object loads (all sections absent).
        self.assertEqual(self.load_obj({}), {})

    def test_results_container_and_required_keys(self):
        self.assertRefused("results must be a list of objects",
                           lambda: self.load_obj({"results": {}}))
        self.assertRefused("results must be a list of objects",
                           lambda: self.load_obj({"results": [7]}))
        base = {"task": "t1", "pass": True, "seconds": 1.0}
        for key in ("task", "pass", "seconds"):
            entry = dict(base)
            entry.pop(key)
            self.assertRefused(f"missing '{key}'",
                               lambda e=entry: self.load_obj({"results": [e]}))
        # Empty results list loads.
        self.assertEqual(self.load_obj({"results": []}), {"results": []})

    def test_result_trap_types(self):
        base = {"task": "t1", "pass": True, "seconds": 1.0}

        def variant(**kw):
            r = dict(base)
            r.update(kw)
            return lambda: self.load_obj({"results": [r]})

        self.assertRefused("task must be a string", variant(task=7))
        # "false" string is truthy: must refuse, not count pass.
        self.assertRefused("pass must be a bool", variant(**{"pass": "false"}))
        self.assertRefused("pass must be a bool", variant(**{"pass": 1}))
        self.assertRefused("pass must be a bool", variant(**{"pass": None}))
        for bad_secs in (True, "1.5", -0.5, float("nan"), float("inf")):
            self.assertRefused("seconds must be a finite number", variant(seconds=bad_secs))
        for good_secs in (0, 0.0, 3, 1e308):
            self.assertEqual(len(self.load_obj({"results": [dict(base, seconds=good_secs)]})["results"]), 1)
        # Optional int fields: bool/float/negative refused.
        for key in ("tool_calls", "tool_errors", "prompt_tokens",
                    "completion_tokens", "reasoning_tokens"):
            for bad in (True, 1.5, -1, "3"):
                self.assertRefused(key, variant(**{key: bad}))
        for bad in (True, float("nan"), float("inf"), -1, "0"):
            self.assertRefused("cost_usd", variant(cost_usd=bad))

    def test_records_container_keys_and_traps(self):
        self.assertRefused("records must be a list of objects",
                           lambda: self.load_obj({"records": {}}))
        self.assertRefused("records must be a list of objects",
                           lambda: self.load_obj({"records": ["x"]}))
        base = {"agent": "a", "instance_id": "i-1"}
        for key in ("agent", "instance_id"):
            entry = dict(base)
            entry.pop(key)
            self.assertRefused(f"missing '{key}'",
                               lambda e=entry: self.load_obj({"records": [e]}))
            self.assertRefused(f"{key} must be a string",
                               lambda k=key: self.load_obj(
                                   {"records": [dict(base, **{k: 7})]}))

        def variant(**kw):
            r = dict(base)
            r.update(kw)
            return lambda: self.load_obj({"records": [r]})

        for bad_trial in (True, 0, -1, 1.5, "1", None):
            self.assertRefused("trial must be an int >= 1", variant(trial=bad_trial))
        # Absent trial defaults to 1 downstream (pinned in the
        # trial-1 suite); explicit valid trials load.
        for good_trial in (1, 2, 99):
            self.assertEqual(len(self.load_obj({"records": [dict(base, trial=good_trial)]})["records"]), 1)
        # resolved="false" string trap.
        self.assertRefused("resolved must be a bool", variant(resolved="false"))
        self.assertRefused("resolved must be a bool", variant(resolved=1))
        for key in ("prompt_tokens", "completion_tokens",
                    "total_tokens_reported", "tool_calls",
                    "patch_bytes", "reasoning_tokens"):
            for bad in (True, 1.5, -1):
                self.assertRefused(key, variant(**{key: bad}))
        for key in ("agent_seconds", "cost_usd"):
            for bad in (True, float("nan"), float("-inf"), -1):
                self.assertRefused(key, variant(**{key: bad}))

    def test_summary_field_rules(self):
        for key in ("passed", "total"):
            for bad in (True, 1.5, -1, "3"):
                self.assertRefused(f"summary {key}",
                                   lambda k=key, b=bad: self.load_obj({k: b}))
            self.assertEqual(self.load_obj({key: 0}), {key: 0})
        for bad in (-0.1, 1.1, True, float("nan"), float("inf"), "0.5"):
            self.assertRefused("pass_rate",
                               lambda b=bad: self.load_obj({"pass_rate": b}))
        for good in (0, 0.0, 0.5, 1, 1.0):
            self.assertEqual(self.load_obj({"pass_rate": good}),
                             {"pass_rate": good})
        # mean_* may be null (absent history); negatives/bools refuse.
        for key in ("mean_seconds", "mean_tool_calls", "total_tool_errors"):
            self.assertEqual(self.load_obj({key: None}), {key: None})
            self.assertEqual(self.load_obj({key: 0}), {key: 0})
            for bad in (True, -1, float("nan"), "1"):
                self.assertRefused(f"summary {key}",
                                   lambda k=key, b=bad: self.load_obj({k: b}))


class MainRenderPinTests(unittest.TestCase):
    """compare.main() rendering pins (cycle 719): exact
    official detail rows (trial suffix labels, None cells,
    token-sum fallbacks), headline lines (Wilson CI strings,
    last-record-wins dedupe, infra_fail and reasoning-
    dropped suffixes, repeat-consistency suffix, dedupe
    footnote), config-table recomputation ignoring stored
    summaries, full-suite detail rows, section absence when
    files are missing, and the comparison.json sidecar."""

    def setUp(self):
        import tempfile

        self._old = compare.RESULTS
        self.tmp = Path(tempfile.mkdtemp(prefix="compare-main-"))
        compare.RESULTS = self.tmp

    def tearDown(self):
        import shutil

        compare.RESULTS = self._old
        shutil.rmtree(self.tmp, ignore_errors=True)

    def write_json(self, name, obj):
        (self.tmp / name).write_text(json.dumps(obj), encoding="utf-8")

    def run_main(self):
        compare.main()
        return (self.tmp / "comparison.md").read_text(encoding="utf-8")

    def test_official_detail_rows_and_headline_exact(self):
        self.write_json("official.json", {"records": [
            {"agent": "alpha", "instance_id": "x-1", "resolved": True,
             "trial": 1, "prompt_tokens": 100, "completion_tokens": 23,
             "agent_seconds": 12.5, "tool_calls": 4, "cost_usd": 0.5,
             "patch_bytes": 99},
            {"agent": "alpha", "instance_id": "x-1", "resolved": False,
             "trial": 1},
            {"agent": "alpha", "instance_id": "x-2", "resolved": True,
             "trial": 2},
            {"agent": "beta", "instance_id": "x-1", "resolved": False,
             "trial": 1, "status": "setup_failed"},
        ]})
        md = self.run_main()
        # Detail rows: trial-2 label suffix, absent fields
        # render None, tokens sum prompt+completion+reported.
        self.assertIn(
            "| alpha | x-1 | True | 12.5 | 4 | 123 | 0.5 | 99 |", md)
        self.assertIn(
            "| alpha | x-1 | False | None | None | 0 | None | None |", md)
        self.assertIn(
            "| alpha t2 | x-2 | True | None | None | 0 | None | None |", md)
        # Headline: last trial-1 record wins (alpha 0/1, the
        # superseding False), Wilson 0/1 renders 0%–79%, and
        # the dedupe footnote counts the superseded record.
        self.assertIn("- alpha: 0/1 = 0% (95% CI 0%–79%)", md)
        self.assertIn("- beta: 0/1 = 0% (95% CI 0%–79%)", md)
        self.assertIn(
            "(1 superseded duplicate(s) excluded from rates)", md)
        # status=setup_failed is NOT infra_fail: no suffix.
        beta_line = [ln for ln in md.splitlines()
                     if ln.startswith("- beta:")][0]
        self.assertNotIn("infra-fail", beta_line)

    def test_headline_suffixes_exact(self):
        self.write_json("official.json", {"records": [
            {"agent": "alpha", "instance_id": "x-1", "resolved": True,
             "trial": 1},
            {"agent": "beta", "instance_id": "x-1", "resolved": False,
             "trial": 1, "status": "infra_fail"},
            {"agent": "beta", "instance_id": "x-2", "resolved": True,
             "trial": 1, "status": "infra_fail",
             "reasoning_dropped": True},
            {"agent": "alpha", "instance_id": "x-1", "resolved": True,
             "trial": 2},
            {"agent": "alpha", "instance_id": "x-1", "resolved": False,
             "trial": 2},
        ]})
        md = self.run_main()
        self.assertIn(
            "- alpha: 1/1 = 100% (95% CI 21%–100%) "
            "[repeat-trial consistency, mixed trials/instance: "
            "all-pass 0/1, any-pass 1/1]", md)
        self.assertIn(
            "- beta: 1/2 = 50% (95% CI 9%–91%) "
            "[2 setup infra-fail(s) included in the denominator; "
            "never graded] "
            "[reasoning dropped in 1/2 trial-1 run(s); "
            "field recorded since cycle 594]", md)
        self.assertIn(
            "(0 superseded duplicate(s) excluded from rates)", md)

    def test_config_row_recomputed_ignoring_summary(self):
        self.write_json("v2-real.json", {
            "provider": "mock", "model": "m",
            "results": [
                {"task": "t1", "pass": True, "seconds": 2.0,
                 "tool_calls": 3, "tool_errors": 1},
                {"task": "t2", "pass": False, "seconds": 4.0},
            ],
            "passed": 99, "total": 99, "pass_rate": 0.99,
        })
        md = self.run_main()
        self.assertIn(
            "| Autobuild full loop — suite v2 (4 tasks) | 1/2 (50%) "
            "| 3.0 | 1.5 | 1 |", md)

    def test_full_suite_detail_rows(self):
        self.write_json("latest.json", {"results": [
            {"task": "add-slugify", "pass": True, "seconds": 2,
             "tool_calls": 5, "tool_errors": 1},
            {"task": "fix-average", "pass": False, "seconds": 1.5},
        ]})
        md = self.run_main()
        self.assertIn("## Full suite detail (latest.json)", md)
        self.assertIn("| add-slugify | PASS | 2 | 5 | 1 |", md)
        # Absent tool fields default to 0 in detail rows.
        self.assertIn("| fix-average | FAIL | 1.5 | 0 | 0 |", md)

    def test_empty_results_dir_and_json_sidecar(self):
        md = self.run_main()
        self.assertTrue(md.startswith("# Autobuild benchmark comparison"))
        self.assertIn("| Config | Pass | Mean s | Mean tools | Tool errors |", md)
        self.assertNotIn("## Official", md)
        self.assertNotIn("## Full suite detail", md)
        sidecar = json.loads(
            (self.tmp / "comparison.json").read_text(encoding="utf-8"))
        self.assertEqual(sidecar, {"rows": [], "detail": {}})


class CompareAggregatorEdgePinTests(unittest.TestCase):
    """compare aggregator edge pins (cycle 757 supplement):
    basics exist (counts/infra, repeat exclusion, supersede
    dupes, missing-trial default, consistency all/any,
    aggregate empty/absent/nonempty). Edges pinned here:
    trial=0 as a distinct dedupe key (double-counts one
    instance against trial=1), KeyError on missing
    agent/instance (but trial>1 records skip before
    indexing), reasoning_dropped truthiness, single-trial
    agents absent from consistency stats, aggregate
    rounding/truthiness/missing-number defaults, and
    explicit results=None taking the summary fallback."""

    def test_trial_zero_is_distinct_key(self):
        by_agent, dupes = compare.trial1_by_agent([
            {"agent": "a", "instance_id": "i", "trial": 0, "resolved": True},
            {"agent": "a", "instance_id": "i", "trial": 1, "resolved": False},
        ])
        self.assertEqual(by_agent["a"], [1, 2, 0, 0])
        self.assertEqual(dupes, 0)

    def test_missing_key_fields_raise(self):
        with self.assertRaises(KeyError):
            compare.trial1_by_agent([{"instance_id": "i"}])
        with self.assertRaises(KeyError):
            compare.trial1_by_agent([{"agent": "a"}])
        with self.assertRaises(KeyError):
            compare.repeat_consistency_by_agent([{"instance_id": "i"}])
        # trial>1 records are skipped before key indexing.
        by_agent, dupes = compare.trial1_by_agent([{"trial": 2}])
        self.assertEqual(by_agent, {})
        self.assertEqual(dupes, 0)

    def test_reasoning_dropped_truthiness(self):
        by_agent, _dupes = compare.trial1_by_agent([
            {"agent": "a", "instance_id": "i1", "reasoning_dropped": True},
            {"agent": "a", "instance_id": "i2", "reasoning_dropped": 1},
            {"agent": "a", "instance_id": "i3", "reasoning_dropped": ""},
            {"agent": "a", "instance_id": "i4"},
        ])
        self.assertEqual(by_agent["a"], [0, 4, 0, 2])

    def test_repeat_consistency_absence_and_trial_zero(self):
        stats = compare.repeat_consistency_by_agent([
            {"agent": "solo", "instance_id": "i", "resolved": True},
            {"agent": "zero", "instance_id": "j", "trial": 0,
             "resolved": True},
            {"agent": "zero", "instance_id": "j", "trial": 1,
             "resolved": False},
        ])
        # Single-trial agents get no stats entry at all.
        self.assertNotIn("solo", stats)
        # trial 0 + trial 1 are two distinct trials: mixed.
        self.assertEqual(stats["zero"], [1, 0, 1])

    def test_aggregate_none_results_falls_back(self):
        agg = compare.aggregate_results(
            {"results": None, "passed": 3, "total": 4, "pass_rate": 0.75})
        self.assertEqual(agg["passed"], 3)
        self.assertEqual(agg["total"], 4)
        self.assertEqual(agg["pass_rate"], 0.75)

    def test_aggregate_rounding_truthiness_missing(self):
        agg = compare.aggregate_results({"results": [
            {"pass": 1, "seconds": 2.25, "tool_calls": 1, "tool_errors": 2},
            {"pass": 0, "seconds": 0.0, "tool_calls": 2},
            {"pass": "", "seconds": 0.0, "tool_calls": 2},
        ]})
        # Only truthy pass values count (1 yes; 0 and "" no).
        self.assertEqual(agg["passed"], 1)
        self.assertEqual(agg["total"], 3)
        self.assertEqual(agg["pass_rate"], 0.333)
        self.assertEqual(agg["mean_seconds"], 0.8)  # round(0.75, 1)
        self.assertEqual(agg["mean_tool_calls"], round(5 / 3, 1))
        self.assertEqual(agg["total_tool_errors"], 2)
        agg = compare.aggregate_results({"results": [
            {"pass": True}, {"pass": True}, {"pass": False}]})
        self.assertEqual(agg["pass_rate"], 0.667)
        self.assertEqual(agg["mean_seconds"], 0.0)
        self.assertEqual(agg["mean_tool_calls"], 0.0)
        self.assertEqual(agg["total_tool_errors"], 0)


class CompareWriteFailurePinTests(unittest.TestCase):
    """compare.main write-failure pins (cycle 810): both
    output writes share one named SystemExit refusal
    ('cannot write comparison outputs in {RESULTS}: ...'),
    and the markdown is written BEFORE the JSON sidecar -
    so a second-write failure leaves a fresh markdown
    beside a stale/absent sidecar (partial publish). The
    success rendering is pinned byte-exact at cycle 719;
    the failure arms were unpinned. Pinned: read-only
    RESULTS dir refuses by name creating nothing; a
    first-write failure creates nothing; a second-write
    failure leaves the new markdown in place with no
    sidecar."""

    def setUp(self):
        import tempfile

        self._old = compare.RESULTS
        self.tmp = Path(tempfile.mkdtemp(prefix="compare-writefail-"))
        compare.RESULTS = self.tmp

    def tearDown(self):
        import shutil

        compare.RESULTS = self._old
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_readonly_results_dir_refused_by_name(self):
        import os

        ro = self.tmp / "ro"
        ro.mkdir()
        compare.RESULTS = ro
        os.chmod(ro, 0o555)
        try:
            with self.assertRaises(SystemExit) as cm:
                compare.main()
            self.assertIn(
                f"cannot write comparison outputs in {ro}:",
                str(cm.exception))
            self.assertFalse((ro / "comparison.md").exists())
        finally:
            os.chmod(ro, 0o755)

    def test_first_write_failure_writes_nothing(self):
        from unittest import mock

        def always_fail(path, text):
            raise OSError("no space")

        with mock.patch.object(compare, "write_atomic", always_fail):
            with self.assertRaises(SystemExit) as cm:
                compare.main()
        self.assertIn("cannot write comparison outputs", str(cm.exception))
        self.assertFalse((self.tmp / "comparison.md").exists())
        self.assertFalse((self.tmp / "comparison.json").exists())

    def test_second_write_failure_partial_publish(self):
        from unittest import mock

        real = compare.write_atomic
        calls = []

        def fail_second(path, text):
            calls.append(path.name)
            if len(calls) == 2:
                raise OSError("disk full")
            return real(path, text)

        with mock.patch.object(compare, "write_atomic", fail_second):
            with self.assertRaises(SystemExit) as cm:
                compare.main()
        self.assertIn("cannot write comparison outputs", str(cm.exception))
        self.assertEqual(calls, ["comparison.md", "comparison.json"])
        self.assertTrue((self.tmp / "comparison.md").exists())
        self.assertFalse((self.tmp / "comparison.json").exists())


class WilsonPinTests(unittest.TestCase):
    """wilson() pins (cycle 756): the interval behind every
    published headline had no direct test reference. Pinned
    differentially against an independently written Wilson
    formula over a k/n/z grid, against literal published
    anchors, endpoint and degenerate semantics (n==0,
    z==0), symmetry/monotonicity invariants, and out-of-
    range inputs raising TypeError."""

    def ref(self, k, n, z):
        if n == 0:
            return (0.0, 0.0)
        p = k / n
        den = 1 + z * z / n
        centre = (p + z * z / (2 * n)) / den
        half = z * ((p * (1 - p) / n + z * z / (4 * n * n)) ** 0.5) / den
        return (max(0.0, centre - half), min(1.0, centre + half))

    def test_differential_grid(self):
        for z in (1.96, 1.0, 2.576):
            for n in (1, 2, 3, 5, 10, 100, 176, 1000):
                for k in range(n + 1):
                    lo, hi = compare.wilson(k, n, z)
                    elo, ehi = self.ref(k, n, z)
                    self.assertAlmostEqual(lo, elo, places=12, msg=f"{k}/{n} z={z}")
                    self.assertAlmostEqual(hi, ehi, places=12, msg=f"{k}/{n} z={z}")

    def test_published_anchors(self):
        lo, hi = compare.wilson(58, 176)
        self.assertEqual((round(lo, 4), round(hi, 4)), (0.2644, 0.4020))
        lo, hi = compare.wilson(58, 175)
        self.assertEqual((round(lo, 4), round(hi, 4)), (0.2660, 0.4041))

    def test_endpoints(self):
        for n in (1, 10, 100, 1000):
            lo, _hi = compare.wilson(0, n)
            self.assertLess(abs(lo), 1e-12, f"wilson(0,{n}) lo={lo}")
            _lo, hi = compare.wilson(n, n)
            self.assertLess(abs(hi - 1.0), 1e-12, f"wilson({n},{n}) hi={hi}")
        self.assertEqual(round(compare.wilson(0, 10)[1], 4), 0.2775)
        lo, hi = compare.wilson(1, 1)
        self.assertEqual(round(lo, 4), 0.2065)
        self.assertLess(abs(hi - 1.0), 1e-12)

    def test_degenerate_cases(self):
        self.assertEqual(compare.wilson(0, 0), (0.0, 0.0))
        self.assertEqual(compare.wilson(5, 0), (0.0, 0.0))
        self.assertEqual(compare.wilson(3, 10, 0.0), (0.3, 0.3))
        self.assertEqual(compare.wilson(0, 10, 0.0), (0.0, 0.0))
        self.assertEqual(compare.wilson(10, 10, 0.0), (1.0, 1.0))

    def test_invariants_symmetry_monotonicity(self):
        for n in (10, 100):
            prev_lo = -1.0
            for k in range(n + 1):
                lo, hi = compare.wilson(k, n)
                p = k / n
                self.assertGreaterEqual(lo, 0.0)
                self.assertLessEqual(hi, 1.0)
                self.assertLessEqual(lo, p + 1e-12)
                self.assertGreaterEqual(hi, p - 1e-12)
                self.assertGreaterEqual(lo, prev_lo)
                prev_lo = lo
                slo, shi = compare.wilson(n - k, n)
                self.assertAlmostEqual(lo, 1.0 - shi, places=12)
                self.assertAlmostEqual(hi, 1.0 - slo, places=12)

    def test_wider_z_wider_interval(self):
        lo_n, hi_n = compare.wilson(50, 100, 1.0)
        lo_w, hi_w = compare.wilson(50, 100, 2.576)
        self.assertLess(lo_w, lo_n)
        self.assertGreater(hi_w, hi_n)

    def test_out_of_range_raises(self):
        for k, n in [(10, 5), (11, 10), (-1, 10)]:
            with self.assertRaises(TypeError, msg=f"{k}/{n}"):
                compare.wilson(k, n)


class CompareSubprocessPinTests(unittest.TestCase):
    """Subprocess pins (cycle 952): compare.py main() is
    exercised in-process elsewhere; the real interpreter
    invocation under a copied layout (RESULTS derives from
    __file__) - empty-store generation, malformed-results
    refusal at exit 1, and a seeded latest.json rendering
    its recomputed aggregate row - was unpinned.
    """

    def setUp(self):
        import shutil
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="compare-sub-"))
        bench = self.tmp / "benchmarks"
        (bench / "results").mkdir(parents=True)
        src = Path(__file__).resolve().with_name("compare.py")
        shutil.copyfile(src, bench / "compare.py")
        self.script = bench / "compare.py"
        self.results = bench / "results"

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_script(self, *args):
        import subprocess

        return subprocess.run(
            [sys.executable, str(self.script), *args],
            capture_output=True, text=True, timeout=60,
        )

    def test_empty_results_generates_skeleton(self):
        proc = self.run_script()
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("(8 lines)", proc.stdout)
        md = (self.results / "comparison.md").read_text(encoding="utf-8")
        self.assertIn("# Autobuild benchmark comparison", md)
        data = json.loads(
            (self.results / "comparison.json").read_text(encoding="utf-8"))
        self.assertEqual(data["rows"], [])

    def test_malformed_latest_refuses_exit1(self):
        (self.results / "latest.json").write_text("{bad", encoding="utf-8")
        proc = self.run_script()
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("invalid JSON", proc.stderr)
        self.assertEqual(proc.stdout, "")
        self.assertFalse((self.results / "comparison.md").exists())

    def test_unknown_argv_ignored_subprocess(self):
        # argv ignored (cycle 978): compare.py has no
        # argparse surface at all - --help, unknown flags,
        # and positionals are ignored and the comparison
        # runs normally at exit 0. Verified manually first
        # in a temp layout.
        for argv in [("--bogus",), ("--help",), ("positional",)]:
            proc = self.run_script(*argv)
            self.assertEqual(proc.returncode, 0, (argv, proc.stdout, proc.stderr))
            self.assertIn("(8 lines)", proc.stdout)
            self.assertTrue((self.results / "comparison.md").exists())

    def test_record_shape_refusals_subprocess(self):
        # Record-shape refusals (cycle 972): load()
        # shape-checks latest.json records before writing
        # any outputs - missing keys, a string pass
        # (truthiness would miscount it), negative seconds,
        # and a non-object document each refuse by name at
        # exit 1 with prior outputs untouched. Verified
        # manually first in a temp layout.
        cases = [
            ({"provider": "mock", "model": "m1", "results": [
                {"task": "fix-average", "seconds": 1.5}]},
             "result record missing 'pass'"),
            ({"provider": "mock", "model": "m1", "results": [
                {"task": "fix-average", "pass": "false", "seconds": 1.5}]},
             "result pass must be a bool"),
            ({"provider": "mock", "model": "m1", "results": [
                {"task": "fix-average", "pass": True, "seconds": -1}]},
             "result seconds must be a finite number >= 0"),
            ([1, 2], "expected a JSON object"),
        ]
        for data, want in cases:
            (self.results / "latest.json").write_text(
                json.dumps(data), encoding="utf-8")
            proc = self.run_script()
            self.assertEqual(proc.returncode, 1, (data, proc.stdout, proc.stderr))
            self.assertIn(want, proc.stderr)
            self.assertEqual(proc.stdout, "")
            self.assertFalse((self.results / "comparison.md").exists())
            self.assertFalse((self.results / "comparison.json").exists())

    def test_bom_latest_refuses_subprocess(self):
        # BOM latest.json (cycle 970): compare.load decodes
        # strict utf-8 (unlike merge_official/run_official
        # utf-8-sig), so a BOM-prefixed results file refuses
        # as invalid JSON at exit 1 with no outputs written.
        # Verified manually first in a temp layout.
        data = {"provider": "mock", "model": "m1", "results": [
            {"task": "fix-average", "pass": True, "seconds": 1.5,
             "tool_calls": 3, "tool_errors": 0}]}
        (self.results / "latest.json").write_bytes(
            b"\xef\xbb\xbf" + json.dumps(data).encode())
        proc = self.run_script()
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("invalid JSON", proc.stderr)
        self.assertIn("BOM", proc.stderr)
        self.assertFalse((self.results / "comparison.md").exists())

    def test_seeded_latest_renders_recomputed_row(self):
        (self.results / "latest.json").write_text(json.dumps({
            "provider": "mock", "model": "m1",
            "results": [
                {"task": "fix-average", "pass": True, "seconds": 1.5,
                 "tool_calls": 3, "tool_errors": 0},
                {"task": "add-slugify", "pass": False, "seconds": 2.5,
                 "tool_calls": 5, "tool_errors": 1},
            ],
        }), encoding="utf-8")
        proc = self.run_script()
        self.assertEqual(proc.returncode, 0, proc.stderr)
        md = (self.results / "comparison.md").read_text(encoding="utf-8")
        self.assertIn("1/2 (50%)", md)
        data = json.loads(
            (self.results / "comparison.json").read_text(encoding="utf-8"))
        self.assertEqual(len(data["rows"]), 1)


if __name__ == "__main__":
    unittest.main()
