#!/usr/bin/env python3
"""Unit tests for record_dogfood.py intake validation.

The recorder is the append-only gatekeeper for the published
dogfood scorecard: every record that reaches
benchmarks/results/dogfood.json passed validate(), and
docs/DOGFOOD.md is regenerated from those records. Fields
are printed to terminals and rendered as markdown, so
intake must refuse not only wrong types but also terminal
control characters (CWE-150 class) in text fields.
"""

import contextlib
import importlib.util
import io
import json
import sys
import unittest
from pathlib import Path

_spec = importlib.util.spec_from_file_location(
    "record_dogfood", Path(__file__).with_name("record_dogfood.py")
)
record_dogfood = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(record_dogfood)


class RecordWilsonFourCopyPinTests(unittest.TestCase):
    """record_dogfood.wilson four-copy agreement pins
    (cycle 764 supplement): the existing pins cross-check
    this copy against compare.wilson over a small grid
    only. Extended here to exact agreement with all three
    other copies (compare, run_official, run_bench) over
    a wide grid incl. spot z values, the published dogfood
    headline anchor, z=0 collapse, and out-of-range
    TypeError semantics shared by every copy."""

    def _load(self, name, fname):
        spec = importlib.util.spec_from_file_location(
            name, Path(__file__).with_name(fname))
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        return mod

    def test_four_copy_agreement(self):
        compare = self._load("compare_dog_ref", "compare.py")
        official = self._load("official_dog_ref", "run_official.py")
        bench = self._load("bench_dog_ref", "run_bench.py")
        mine = record_dogfood.wilson
        for n in (1, 2, 5, 10, 100, 176, 763, 1000):
            for k in range(n + 1):
                want = compare.wilson(k, n)
                self.assertEqual(mine(k, n), want, f"vs-compare {k}/{n}")
                self.assertEqual(mine(k, n), official.wilson(k, n),
                                 f"vs-official {k}/{n}")
                self.assertEqual(mine(k, n), bench.wilson(k, n),
                                 f"vs-bench {k}/{n}")
        for z in (1.0, 2.576):
            for k, n in [(0, 10), (5, 10), (58, 176), (591, 763)]:
                self.assertEqual(mine(k, n, z), compare.wilson(k, n, z),
                                 f"{k}/{n} z={z}")

    def test_anchor_and_degenerates(self):
        lo, hi = record_dogfood.wilson(591, 763)
        self.assertEqual((round(lo, 4), round(hi, 4)), (0.7436, 0.8028))
        self.assertEqual(record_dogfood.wilson(0, 763)[0], 0.0)
        lo, hi = record_dogfood.wilson(3, 10, 0.0)
        self.assertEqual((lo, hi), (0.3, 0.3))
        with self.assertRaises(TypeError):
            record_dogfood.wilson(10, 5)
        with self.assertRaises(TypeError):
            record_dogfood.wilson(-1, 10)


class EscPinTests(unittest.TestCase):
    """esc() pins (cycle 763): the one-line markdown-cell
    escaper (pipe -> backslash-pipe, newline -> space, no
    other normalization) had only indirect render coverage.
    Pinned literally (incl. CR survival, pre-existing
    backslash handling, str() coercion of non-strings) and
    differentially against a per-character model over
    generated strings."""

    def test_literal_cases(self):
        e = record_dogfood.esc
        self.assertEqual(e("a|b"), "a\\|b")
        self.assertEqual(e("a\nb"), "a b")
        self.assertEqual(e("a\r\nb"), "a\r b")
        self.assertEqual(e("\\|"), "\\\\|")
        self.assertEqual(e("||\n\n"), "\\|\\|  ")
        self.assertEqual(e(""), "")
        self.assertEqual(e("plain"), "plain")
        self.assertEqual(e(123), "123")
        self.assertEqual(e(None), "None")
        self.assertEqual(e(1.5), "1.5")
        self.assertEqual(e(True), "True")

    def test_differential_model(self):
        alphabet = ["a", "|", "\\", "\n", "\r", " ", "é", "="]

        def model(s):
            out = []
            for c in str(s):
                if c == "|":
                    out.append("\\|")
                elif c == "\n":
                    out.append(" ")
                else:
                    out.append(c)
            return "".join(out)

        state = 0x65736331

        def nxt():
            nonlocal state
            state ^= state >> 12
            state ^= state << 25
            state ^= state >> 27
            return (state * 0x2545F4914F6CDD1D) & (2**64 - 1)

        for _ in range(2000):
            n = nxt() % 24
            s = "".join(alphabet[nxt() % len(alphabet)] for _ in range(n))
            self.assertEqual(record_dogfood.esc(s), model(s), repr(s))


class WriteAtomicPinTests(unittest.TestCase):
    """write_atomic direct pins (cycle 897): temp+fsync+rename
    must leave the target byte-identical when the write fails
    (a regression to direct truncation would corrupt the
    scorecard JSON on interruption); success leaves no .tmp
    residue and overwrites exactly."""

    def test_success_overwrites_and_leaves_no_tmp(self):
        import tempfile

        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "data.json"
            p.write_text("old\n", encoding="utf-8")
            record_dogfood.write_atomic(p, "new \u00e9 content\n")
            self.assertEqual(p.read_text(encoding="utf-8"), "new \u00e9 content\n")
            self.assertFalse(Path(str(p) + ".tmp").exists())
            self.assertEqual(sorted(x.name for x in Path(d).iterdir()), ["data.json"])

    def test_blocked_tmp_preserves_original(self):
        import tempfile

        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "data.json"
            p.write_text("precious\n", encoding="utf-8")
            (Path(d) / "data.json.tmp").mkdir()
            with self.assertRaises(OSError):
                record_dogfood.write_atomic(p, "replacement\n")
            self.assertEqual(p.read_text(encoding="utf-8"), "precious\n")

    def test_missing_parent_raises_and_creates_nothing(self):
        import tempfile

        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "nope" / "data.json"
            with self.assertRaises(OSError):
                record_dogfood.write_atomic(p, "x\n")
            self.assertFalse((Path(d) / "nope").exists())


class WriteNamedPinTests(unittest.TestCase):
    """write_named pins (cycle 759): the recorder's named
    write surface converts OSError from write_atomic into
    a SystemExit naming the path (unpinned; a silent or
    misnamed failure here loses the scorecard update).
    Success writes the exact text."""

    def test_success_writes_content(self):
        import tempfile

        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "out.md"
            record_dogfood.write_named(p, "hello\n")
            self.assertEqual(p.read_text(encoding="utf-8"), "hello\n")

    def test_oserror_becomes_named_systemexit(self):
        import tempfile

        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "missing-dir" / "out.md"
            with self.assertRaises(SystemExit) as cm:
                record_dogfood.write_named(p, "hello\n")
            self.assertIn(f"cannot write {p}", str(cm.exception))
            self.assertFalse(p.exists())


def valid_record():
    return {
        "cycle": 631,
        "date": "2026-12-12",
        "project": "Mutation net fixture",
        "checker": "hidden checker",
        "result": "pass",
        "perf_ms": 123,
        "tools": 4,
        "tool_errors": 0,
        "prompt_tokens": 100,
        "completion_tokens": 50,
        "cost_usd": 0,
        "commit": "abc1234",
        "features": "plain features text",
    }


BIDI_CONTROLS = (
    "\u061c\u200e\u200f\u202a\u202b\u202c\u202d\u202e"
    "\u2066\u2067\u2068\u2069"
)


class ValidateMutationNetTests(unittest.TestCase):
    def test_valid_record_validates_and_renders(self):
        rec = valid_record()
        record_dogfood.validate(rec)
        rendered = record_dogfood.render([rec])
        self.assertIn("Mutation net fixture", rendered)

    def test_mutated_records_refuse_or_validate_cleanly(self):
        # Mutation net (cycle 631): mutated records must
        # either refuse by name (SystemExit from validate)
        # or validate AND render without smuggling terminal
        # control/bidi characters into the published output.
        import random

        rng = random.Random(631631)
        wrong_pool = [
            None, True, False, 1, 1.5, -1, "", "  ", "x", [], {},
            float("nan"), float("inf"),
            "bad\x1b[31mred", "bell\x07", "carriage\rreturn",
            "bidi\u202eoverride", "embed\u2066x", "mark\u200fx",
        ]
        benign = {
            "cycle": [631, 632, 700],
            "date": ["2026-12-12", "2026-01-15"],
            "project": ["Mutation net fixture", "other project"],
            "checker": ["hidden checker", "oracle script"],
            "result": ["pass", "fail"],
            "perf_ms": [0, 123, 99999],
            "tools": [0, 4],
            "tool_errors": [0, 3],
            "prompt_tokens": [0, 100],
            "completion_tokens": [0, 50],
            "cost_usd": [0, 0.25, 3],
            "commit": ["abc1234", "def5678"],
            "features": ["plain features text", "more features 🎉"],
        }
        keys = list(valid_record())
        successes = 0
        refusals = 0
        for _ in range(1500):
            rec = valid_record()
            for _ in range(rng.randrange(1, 4)):
                op = rng.random()
                key = rng.choice(keys)
                if op < 0.15:
                    rec.pop(key, None)
                elif op < 0.3:
                    rec[f"unknown_{rng.randrange(1000)}"] = 1
                elif rng.random() < 0.4:
                    rec[key] = rng.choice(benign[key])
                else:
                    rec[key] = rng.choice(wrong_pool)
            try:
                record_dogfood.validate(rec)
            except SystemExit:
                refusals += 1
                continue
            successes += 1
            rendered = record_dogfood.render([rec])
            for ch in BIDI_CONTROLS:
                self.assertNotIn(
                    ch, rendered,
                    f"bidi control U+{ord(ch):04X} reached rendered output",
                )
            self.assertNotIn("\x1b", rendered)
            self.assertNotIn("\x07", rendered)
        self.assertTrue(successes > 100, f"barely validated: {successes}")
        self.assertTrue(refusals > 100, f"barely refused: {refusals}")


class ValidatePrecedencePinTests(unittest.TestCase):
    """validate() precedence and calendar-edge pins (cycle
    770 supplement): the per-rule pins (cycle 708) check
    each rule alone; here the refusal ORDER when several
    rules are broken at once is pinned (missing before
    unknown, tool_errors before result before date before
    text fields infield order, int keys in declared order
    before cost), message key lists are pinned in their
    emitted order, and calendar edges the regex alone
    would pass (unicode decimal digits, year 0000) refuse
    through strptime. Non-dict records pin current
    behavior (list -> missing-keys refusal with every key
    named; None -> TypeError)."""

    def assertRefused(self, rec, needle):
        with self.assertRaises(SystemExit) as cm:
            record_dogfood.validate(rec)
        self.assertIn(needle, str(cm.exception))

    def test_missing_before_unknown_and_listed(self):
        rec = valid_record()
        rec.pop("date")
        rec.pop("tools")
        rec["surprise"] = 1
        self.assertRefused(rec, "missing keys: ['date', 'tools']")
        rec = valid_record()
        rec["zzz"] = 1
        rec["aaa"] = 2
        self.assertRefused(rec, "unknown keys: ['aaa', 'zzz']")

    def test_rule_precedence_chain(self):
        rec = valid_record()
        rec["tool_errors"] = -1
        rec["result"] = "bogus"
        rec["date"] = "bogus"
        self.assertRefused(rec, "tool_errors")
        rec = valid_record()
        rec["result"] = "bogus"
        rec["date"] = "bogus"
        self.assertRefused(rec, "result must be pass|fail")
        rec = valid_record()
        rec["date"] = "bogus"
        rec["project"] = "bad\x07field"
        self.assertRefused(rec, "date must be YYYY-MM-DD")
        rec = valid_record()
        rec["project"] = "bad\x07field"
        rec["checker"] = ""
        self.assertRefused(rec, "project must not contain control")
        rec = valid_record()
        rec["project"] = ""
        self.assertRefused(rec, "project must be a non-empty string")

    def test_int_key_order_and_message_split(self):
        rec = valid_record()
        rec["cycle"] = "x"
        rec["tools"] = "y"
        self.assertRefused(rec, "cycle must be int")
        rec = valid_record()
        rec["tools"] = -1
        rec["cost_usd"] = "x"
        self.assertRefused(rec, "tools must be >= 0")
        rec = valid_record()
        rec["cost_usd"] = float("nan")
        rec["cycle"] = -1
        self.assertRefused(rec, "cycle must be >= 0")

    def test_calendar_unicode_and_year_zero(self):
        for bad in ("٢٠٢٦-١٢-١٢", "0000-01-01", "0000-02-29"):
            rec = valid_record()
            rec["date"] = bad
            self.assertRefused(rec, "date must be YYYY-MM-DD")

    def test_non_dict_records(self):
        with self.assertRaises(SystemExit) as cm:
            record_dogfood.validate([])
        msg = str(cm.exception)
        self.assertIn("missing keys", msg)
        for key in record_dogfood.REQUIRED:
            self.assertIn(key, msg)
        with self.assertRaises(TypeError):
            record_dogfood.validate(None)


class ValidateRulePinTests(unittest.TestCase):
    """Per-rule refusal pins (cycle 708 supplement to the
    631 mutation net): every documented validate() rule is
    pinned by name - missing/unknown keys, bool-as-int per
    numeric key, negatives, non-finite cost, exact calendar
    dates, result enum, full Cc and bidi sweeps per text
    field, optional tool_errors - plus esc()/wilson()
    rendering pins cross-checked against compare.py."""

    def assertRefused(self, rec, needle=None):
        with self.assertRaises(SystemExit) as cm:
            record_dogfood.validate(rec)
        if needle is not None:
            self.assertIn(needle, str(cm.exception))

    def test_missing_and_unknown_keys_refused_by_name(self):
        for key in record_dogfood.REQUIRED:
            rec = valid_record()
            rec.pop(key)
            self.assertRefused(rec, "missing")
        rec = valid_record()
        rec["surprise"] = 1
        self.assertRefused(rec, "unknown")
        rec = valid_record()
        rec["tool_errors"] = 0  # the one allowed optional
        record_dogfood.validate(rec)

    def test_bool_and_float_and_negative_ints_refused_per_key(self):
        for key in record_dogfood.INT_KEYS + ["tool_errors"]:
            for bad in (True, False, 1.5, 631.0, -1, "3", None):
                rec = valid_record()
                rec[key] = bad
                self.assertRefused(rec)
            rec = valid_record()
            rec[key] = 0
            record_dogfood.validate(rec)

    def test_cost_rules(self):
        for bad in (True, False, float("nan"), float("inf"),
                    float("-inf"), -0.01, -1, "0", None, []):
            rec = valid_record()
            rec["cost_usd"] = bad
            self.assertRefused(rec, "cost_usd")
        for good in (0, 3, 0.0, 0.25, 1e6):
            rec = valid_record()
            rec["cost_usd"] = good
            record_dogfood.validate(rec)

    def test_date_rules(self):
        for bad in ("2026-1-5", "2026-13-01", "2026-02-30",
                    "2023-02-29", "2026/01/05", "2026-01-05 ",
                    " 2026-01-05", "20260105", "", None, 20261212):
            rec = valid_record()
            rec["date"] = bad
            self.assertRefused(rec, "date")
        for good in ("2026-12-12", "2024-02-29", "0001-01-01", "9999-12-31"):
            rec = valid_record()
            rec["date"] = good
            record_dogfood.validate(rec)

    def test_result_enum(self):
        for bad in ("PASS", "passed", "Pass", "", " pass", None, 1, True):
            rec = valid_record()
            rec["result"] = bad
            self.assertRefused(rec, "result")
        for good in ("pass", "fail"):
            rec = valid_record()
            rec["result"] = good
            record_dogfood.validate(rec)

    def test_text_field_empty_and_whitespace_refused(self):
        for key in ("project", "checker", "commit", "features"):
            for bad in ("", "   ", "\t", None, 7, []):
                rec = valid_record()
                rec[key] = bad
                self.assertRefused(rec, key)

    def test_every_cc_char_refused_in_each_text_field(self):
        import unicodedata

        cc_chars = [chr(cp) for cp in range(0x110000)
                    if unicodedata.category(chr(cp)) == "Cc"]
        self.assertTrue(cc_chars)
        for key in ("project", "checker", "commit", "features"):
            for ch in cc_chars:
                rec = valid_record()
                rec[key] = f"a{ch}b"
                self.assertRefused(rec, "control")

    def test_every_bidi_control_refused_in_each_text_field(self):
        for key in ("project", "checker", "commit", "features"):
            for ch in BIDI_CONTROLS:
                rec = valid_record()
                rec[key] = f"a{ch}b"
                self.assertRefused(rec, "bidi")

    def test_tool_errors_optional_semantics(self):
        rec = valid_record()
        record_dogfood.validate(rec)  # absent: legacy-ok
        rec["tool_errors"] = 5
        record_dogfood.validate(rec)
        for bad in (None, True, -1, 1.5, "0"):
            rec = valid_record()
            rec["tool_errors"] = bad
            self.assertRefused(rec, "tool_errors")

    def test_esc_and_wilson_pins(self):
        esc = record_dogfood.esc
        self.assertEqual(esc("a|b"), "a\\|b")
        self.assertEqual(esc("a\nb"), "a b")
        self.assertEqual(esc("||\n\n"), "\\|\\|  ")
        self.assertEqual(esc("plain"), "plain")
        self.assertEqual(record_dogfood.wilson(0, 0), (0.0, 0.0))
        lo, hi = record_dogfood.wilson(0, 10)
        self.assertEqual(lo, 0.0)
        self.assertLess(hi, 0.5)
        lo, hi = record_dogfood.wilson(10, 10)
        self.assertEqual(hi, 1.0)
        self.assertGreater(lo, 0.5)
        # Cross-check the duplicated formula against compare.py.
        spec = importlib.util.spec_from_file_location(
            "bench_compare", Path(__file__).with_name("compare.py"))
        compare = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(compare)
        for k in range(0, 12):
            for n in range(k, 14):
                self.assertEqual(
                    record_dogfood.wilson(k, n), compare.wilson(k, n),
                    f"k={k} n={n}")


class LoadIntegrityTests(unittest.TestCase):
    """load() integrity net (cycle 714): every load (not only
    --add) re-validates the whole scorecard file - corrupt
    bytes, wrong document shape, non-object records, invalid
    member records and duplicate cycle ids must refuse by
    name instead of crashing render() or silently rendering
    duplicates. Missing file loads as an empty doc."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="dogfood-load-"))
        self.path = self.tmp / "dogfood.json"

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def load_patched(self):
        from unittest import mock

        with mock.patch.object(record_dogfood, "JSON_PATH", self.path):
            return record_dogfood.load()

    def assertLoadRefused(self, needle):
        with self.assertRaises(SystemExit) as cm:
            self.load_patched()
        self.assertIn(needle, str(cm.exception))

    def test_missing_file_loads_empty(self):
        doc = self.load_patched()
        self.assertEqual(doc, {"records": []})

    def test_corrupt_bytes_refused_by_name(self):
        self.path.write_bytes(b"\xff\xfe{}")
        self.assertLoadRefused("invalid UTF-8")
        self.path.write_bytes(b"{not json")
        self.assertLoadRefused("invalid JSON")
        self.path.write_bytes(b"")
        self.assertLoadRefused("invalid JSON")

    def test_document_shape_refusals(self):
        for payload in ('[]', '"x"', '7', '{}', '{"records": {}}',
                        '{"records": null}', '{"other": []}'):
            self.path.write_text(payload, encoding="utf-8")
            self.assertLoadRefused("records list")
        self.path.write_text('{"records": [7]}', encoding="utf-8")
        self.assertLoadRefused("not a JSON object")
        self.path.write_text('{"records": [null]}', encoding="utf-8")
        self.assertLoadRefused("not a JSON object")

    def test_member_record_validation_on_load(self):
        bad = valid_record()
        bad["result"] = "maybe"
        self.path.write_text(json.dumps({"records": [bad]}), encoding="utf-8")
        self.assertLoadRefused("result must be pass|fail")
        bad2 = valid_record()
        bad2["features"] = "bad\x1b[31mred"
        self.path.write_text(json.dumps({"records": [bad2]}), encoding="utf-8")
        self.assertLoadRefused("control characters")
        bad3 = valid_record()
        del bad3["tools"]
        self.path.write_text(json.dumps({"records": [bad3]}), encoding="utf-8")
        self.assertLoadRefused("missing keys")

    def test_duplicate_cycle_refused_and_valid_file_loads(self):
        rec = valid_record()
        self.path.write_text(
            json.dumps({"records": [rec, dict(rec)]}), encoding="utf-8")
        self.assertLoadRefused("duplicate cycle 631")
        other = valid_record()
        other["cycle"] = 632
        self.path.write_text(
            json.dumps({"records": [rec, other]}), encoding="utf-8")
        doc = self.load_patched()
        self.assertEqual([r["cycle"] for r in doc["records"]], [631, 632])
        # Order preserved as stored (append-only history).
        self.path.write_text(
            json.dumps({"records": [other, rec]}), encoding="utf-8")
        doc = self.load_patched()
        self.assertEqual([r["cycle"] for r in doc["records"]], [632, 631])


class RenderPinTests(unittest.TestCase):
    """render() output pins (cycle 715): the published
    scorecard headline (counts, percent, Wilson CI, mean
    tools with Python round-half-even, comma-grouped token
    totals, $-formatted cost) and per-row cells (tool_errors
    absent renders n/r, pipe escaping, bold result) are
    pinned byte-for-byte on hand-computed fixtures, plus
    the empty-history render."""

    def rec(self, cycle, result, tools, pt, ct, cost, te="ABSENT"):
        r = {
            "cycle": cycle, "date": "2026-12-12", "project": "p|pe",
            "checker": "chk", "result": result, "perf_ms": 10,
            "tools": tools, "prompt_tokens": pt, "completion_tokens": ct,
            "cost_usd": cost, "commit": "abc1234", "features": "feat|ure",
        }
        if te != "ABSENT":
            r["tool_errors"] = te
        return r

    def test_headline_and_rows_pinned(self):
        recs = [
            self.rec(1, "pass", 1, 1000, 234, 0.1),
            self.rec(2, "fail", 1, 2000, 0, 0.2, te=3),
            self.rec(3, "pass", 1, 0, 5, 0),
            self.rec(4, "pass", 2, 0, 0, 1.5, te=0),
        ]
        out = record_dogfood.render(recs)
        # 3/4 pass = 75%; Wilson(3,4) rounds to 30%-95%.
        # Mean tools 5/4 = 1.25 -> round-half-even 1.2.
        self.assertIn(
            "- Dogfood projects: **4** · passed: **3** (75%; "
            "95% Wilson CI 30%-95%)", out)
        self.assertIn(
            "- Mean tool calls: 1.2 · total tokens: 3,239 · "
            "total cost: $1.80", out)
        self.assertIn(
            "| 1 | 2026-12-12 | p\\|pe | chk | **pass** | 10 | 1 | "
            "n/r | 1,234 | 0.10 | abc1234 | feat\\|ure |", out)
        self.assertIn(
            "| 2 | 2026-12-12 | p\\|pe | chk | **fail** | 10 | 1 | "
            "3 | 2,000 | 0.20 | abc1234 | feat\\|ure |", out)
        self.assertIn("| 4 |", out)
        self.assertIn("| 2 | 0 | 0 | 1.50 | abc1234 |", out)  # te=0 renders 0
        # Rows keep input order.
        self.assertLess(out.index("| 1 |"), out.index("| 2 |"))
        self.assertLess(out.index("| 2 |"), out.index("| 4 |"))

    def test_empty_history_render(self):
        out = record_dogfood.render([])
        self.assertIn("- Dogfood projects: **0**", out)
        self.assertIn(
            "- Mean tool calls: 0 · total tokens: 0 · total cost: $0.00",
            out)
        self.assertNotIn("Wilson", out)

    def test_percent_rounding_and_single_record(self):
        # 1/8 = 12.5% formats half-even to 12%.
        recs = [self.rec(1, "pass", 0, 0, 0, 0)] + [
            self.rec(i, "fail", 0, 0, 0, 0) for i in range(2, 9)]
        out = record_dogfood.render(recs)
        self.assertIn("**8** · passed: **1** (12%;", out)
        # 1/2 = 50% exactly.
        recs2 = [self.rec(1, "pass", 3, 0, 0, 0),
                 self.rec(2, "fail", 4, 0, 0, 0)]
        out2 = record_dogfood.render(recs2)
        self.assertIn("(50%;", out2)
        self.assertIn("- Mean tool calls: 3.5", out2)

    def test_big_totals_grouping(self):
        recs = [self.rec(1, "pass", 0, 1234567, 7654321, 1234.567)]
        out = record_dogfood.render(recs)
        self.assertIn("total tokens: 8,888,888", out)
        self.assertIn("total cost: $1234.57", out)
        self.assertIn("| 8,888,888 | 1234.57 |", out)


class MainAddFlowTests(unittest.TestCase):
    """main() --add flow pins (cycle 716): valid append
    writes the JSON store (indent=2 + trailing newline) and
    regenerates the published markdown; duplicate cycle,
    malformed JSON argument, missing argument and
    validate()-failing records refuse by name with the
    store left byte-identical; a bare run regenerates the
    markdown from the existing store."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="dogfood-main-"))
        self.json_path = self.tmp / "dogfood.json"
        self.md_path = self.tmp / "DOGFOOD.md"

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_main(self, argv):
        from unittest import mock

        with mock.patch.object(record_dogfood, "JSON_PATH", self.json_path), \
             mock.patch.object(record_dogfood, "MD_PATH", self.md_path), \
             mock.patch.object(record_dogfood, "ROOT", self.tmp), \
             mock.patch.object(sys, "argv", ["record_dogfood.py"] + argv):
            return record_dogfood.main()

    def seed_store(self, records):
        self.json_path.write_text(
            json.dumps({"records": records}, indent=2) + "\n",
            encoding="utf-8")

    def test_add_write_failures_named_partial_publish(self):
        # Write-failure pins (cycle 814): JSON store write
        # failure refuses by name before anything lands;
        # markdown write failure after a successful JSON
        # append leaves the new record persisted with the
        # markdown stale (partial publish, JSON first);
        # bare regeneration failure leaves the store intact.
        rec = valid_record()
        # 1) JSON path unwritable (missing parent).
        self.json_path = self.tmp / "missing" / "dogfood.json"
        with self.assertRaises(SystemExit) as cm:
            self.run_main(["--add", json.dumps(rec)])
        self.assertIn(f"cannot write {self.json_path}", str(cm.exception))
        self.assertFalse(self.json_path.exists())
        self.assertFalse(self.md_path.exists())

        # 2) JSON appends, markdown fails: partial publish.
        self.json_path = self.tmp / "dogfood.json"
        self.seed_store([valid_record()])
        self.md_path = self.tmp / "missing-md" / "DOGFOOD.md"
        rec2 = dict(valid_record())
        rec2["cycle"] = 632
        with self.assertRaises(SystemExit) as cm:
            self.run_main(["--add", json.dumps(rec2)])
        self.assertIn(f"cannot write {self.md_path}", str(cm.exception))
        stored = json.loads(self.json_path.read_text(encoding="utf-8"))
        self.assertEqual([r["cycle"] for r in stored["records"]], [631, 632])
        self.assertFalse(self.md_path.exists())

        # 3) Bare regeneration with unwritable markdown:
        # store bytes unchanged.
        before = self.json_path.read_bytes()
        with self.assertRaises(SystemExit) as cm:
            self.run_main([])
        self.assertIn(f"cannot write {self.md_path}", str(cm.exception))
        self.assertEqual(self.json_path.read_bytes(), before)

    def test_valid_add_appends_and_regenerates(self):
        rec = valid_record()
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            rc = self.run_main(["--add", json.dumps(rec)])
        self.assertEqual(rc, 0)
        self.assertIn("appended cycle 631", buf.getvalue())
        stored = json.loads(self.json_path.read_text(encoding="utf-8"))
        self.assertEqual(stored["records"], [rec])
        raw = self.json_path.read_text(encoding="utf-8")
        self.assertTrue(raw.endswith("\n"))
        self.assertIn('\n  "', raw)  # indent=2 formatting
        md = self.md_path.read_text(encoding="utf-8")
        self.assertIn("Mutation net fixture", md)
        self.assertIn("**1**", md)

    def test_duplicate_cycle_refused_store_unchanged(self):
        self.seed_store([valid_record()])
        before = self.json_path.read_bytes()
        with self.assertRaises(SystemExit) as cm:
            self.run_main(["--add", json.dumps(valid_record())])
        self.assertIn("duplicate cycle 631", str(cm.exception))
        self.assertEqual(self.json_path.read_bytes(), before)

    def test_malformed_and_missing_argument_refused(self):
        with self.assertRaises(SystemExit) as cm:
            self.run_main(["--add", "{not json"])
        self.assertIn("not valid JSON", str(cm.exception))
        with self.assertRaises(SystemExit) as cm:
            self.run_main(["--add"])
        self.assertIn("--add needs", str(cm.exception))
        self.assertFalse(self.json_path.exists())

    def test_invalid_record_refused_store_unchanged(self):
        self.seed_store([])
        before = self.json_path.read_bytes()
        bad = valid_record()
        bad["result"] = "maybe"
        with self.assertRaises(SystemExit) as cm:
            self.run_main(["--add", json.dumps(bad)])
        self.assertIn("result must be pass|fail", str(cm.exception))
        self.assertEqual(self.json_path.read_bytes(), before)
        # Non-object JSON argument refuses through validate.
        with self.assertRaises(SystemExit) as cm:
            self.run_main(["--add", "[1, 2]"])
        self.assertIn("missing keys", str(cm.exception))
        self.assertEqual(self.json_path.read_bytes(), before)

    def test_bare_run_regenerates_markdown(self):
        rec = valid_record()
        self.seed_store([rec])
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            rc = self.run_main([])
        self.assertEqual(rc, 0)
        self.assertIn("(1 records)", buf.getvalue())
        self.assertIn("Mutation net fixture",
                      self.md_path.read_text(encoding="utf-8"))


class RecorderSubprocessPinTests(unittest.TestCase):
    """Subprocess pins (cycle 951): the in-process main()
    pins (cycle 716) catch SystemExit directly; the real
    interpreter invocation - argv handling, __main__ guard,
    SystemExit rendering to stderr with exit code 1, and
    file writes under a copied repo layout - was unpinned.
    The script copy derives ROOT from its own __file__, so
    a temp benchmarks/results + docs layout sandboxes it.
    """

    def setUp(self):
        import shutil
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="dogfood-sub-"))
        bench = self.tmp / "benchmarks"
        (bench / "results").mkdir(parents=True)
        (self.tmp / "docs").mkdir(parents=True)
        src = Path(__file__).resolve().parent / "record_dogfood.py"
        shutil.copyfile(src, bench / "record_dogfood.py")
        self.script = bench / "record_dogfood.py"
        self.json_path = bench / "results" / "dogfood.json"
        self.md_path = self.tmp / "docs" / "DOGFOOD.md"

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_script(self, *args):
        import subprocess

        return subprocess.run(
            [sys.executable, str(self.script), *args],
            capture_output=True, text=True, timeout=60,
        )

    def seed_store(self, records):
        self.json_path.write_text(
            json.dumps({"records": records}, indent=2) + "\n",
            encoding="utf-8")

    def test_malformed_missing_and_duplicate_refuse_exit1(self):
        self.seed_store([valid_record()])
        before = self.json_path.read_bytes()
        for argv, want in [
            (("--add", "{not json"), "not valid JSON"),
            (("--add",), "--add needs"),
            (("--add", json.dumps(valid_record())), "duplicate cycle 631"),
        ]:
            proc = self.run_script(*argv)
            self.assertEqual(proc.returncode, 1, (argv, proc.stdout, proc.stderr))
            self.assertIn(want, proc.stderr)
            self.assertEqual(proc.stdout, "")
            self.assertEqual(self.json_path.read_bytes(), before)
            self.assertFalse(self.md_path.exists())

    def test_bare_run_ignores_unknown_argv_subprocess(self):
        # Unknown argv falls through to regenerate (cycle
        # 977): the recorder has no --help/argparse surface;
        # any argv that is not --add regenerates the
        # markdown from the stored records at exit 0.
        # Verified manually first in a temp layout.
        self.seed_store([valid_record()])
        for argv in [("--help",), ("--bogus",), ("extra-positional",)]:
            proc = self.run_script(*argv)
            self.assertEqual(proc.returncode, 0, (argv, proc.stdout, proc.stderr))
            self.assertIn("wrote docs/DOGFOOD.md (1 records)", proc.stdout)
            self.assertTrue(self.md_path.exists())

    def test_bom_and_invalid_utf8_store_refuse_exit1(self):
        # BOM / invalid-UTF8 store (cycle 971): load()
        # decodes strict utf-8, so a BOM-prefixed store
        # refuses as invalid JSON and non-UTF8 bytes refuse
        # as invalid UTF-8 - both exit 1 with no writes.
        # Verified manually first in a temp layout.
        self.json_path.write_bytes(
            b"\xef\xbb\xbf" + json.dumps(
                {"records": [valid_record()]}).encode())
        before = self.json_path.read_bytes()
        proc = self.run_script()
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("invalid JSON", proc.stderr)
        self.assertIn("BOM", proc.stderr)
        self.assertEqual(self.json_path.read_bytes(), before)
        self.assertFalse(self.md_path.exists())

        self.json_path.write_bytes(b'{"records": [{"x": "\xff"}]}')
        before = self.json_path.read_bytes()
        proc = self.run_script()
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("invalid UTF-8", proc.stderr)
        self.assertEqual(self.json_path.read_bytes(), before)
        self.assertFalse(self.md_path.exists())

    def test_valid_add_and_bare_run_subprocess(self):
        proc = self.run_script("--add", json.dumps(valid_record()))
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("appended cycle 631", proc.stdout)
        self.assertIn("wrote docs/DOGFOOD.md (1 records)", proc.stdout)
        stored = json.loads(self.json_path.read_text(encoding="utf-8"))
        self.assertEqual([r["cycle"] for r in stored["records"]], [631])
        self.assertIn("Mutation net fixture",
                      self.md_path.read_text(encoding="utf-8"))

        proc = self.run_script()
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("(1 records)", proc.stdout)


if __name__ == "__main__":
    unittest.main()
