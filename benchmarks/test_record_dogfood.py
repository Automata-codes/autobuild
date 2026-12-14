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

import importlib.util
import unittest
from pathlib import Path

_spec = importlib.util.spec_from_file_location(
    "record_dogfood", Path(__file__).with_name("record_dogfood.py")
)
record_dogfood = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(record_dogfood)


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


if __name__ == "__main__":
    unittest.main()
