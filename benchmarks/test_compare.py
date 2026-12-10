#!/usr/bin/env python3
"""Unit tests for compare.py's trial-1 headline aggregation.

Headline rates are trial-1 per (agent, instance), deduplicated
with the last record winning. Infra failures (setup failures
that were never graded) are counted separately so the generated
headline can disclose them instead of silently folding them
into the denominator.
"""

import importlib.util
import unittest
from pathlib import Path

_spec = importlib.util.spec_from_file_location(
    "compare", Path(__file__).with_name("compare.py")
)
compare = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(compare)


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
        self.assertEqual(by_agent["autobuild"], [1, 3, 1])
        self.assertEqual(by_agent["codex"], [2, 2, 0])
        self.assertEqual(dupes, 0)

    def test_repeat_trials_excluded_from_headline(self):
        records = [
            rec("autobuild", "a", resolved=True),
            rec("autobuild", "a", resolved=False, trial=2),
            rec("autobuild", "b", trial=3),
        ]
        by_agent, dupes = compare.trial1_by_agent(records)
        self.assertEqual(by_agent["autobuild"], [1, 1, 0])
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
        self.assertEqual(by_agent["autobuild"], [1, 1, 0])
        self.assertEqual(dupes, 1)

    def test_missing_trial_defaults_to_one(self):
        records = [{"agent": "autobuild", "instance_id": "a", "resolved": True}]
        by_agent, _dupes = compare.trial1_by_agent(records)
        self.assertEqual(by_agent["autobuild"], [1, 1, 0])


if __name__ == "__main__":
    unittest.main()
