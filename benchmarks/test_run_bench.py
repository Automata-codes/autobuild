#!/usr/bin/env python3
"""Unit tests for run_bench's oracle verification.

Terminal-Bench tasks carry an oracle (reference) solution; a
task whose checker no solution can pass would otherwise only
surface as agent failures. verify_oracle runs oracle.py in a
scratch copy of the task input and requires check.py to pass.
"""

import importlib.util
import shutil
import tempfile
import unittest
from pathlib import Path

_spec = importlib.util.spec_from_file_location(
    "run_bench", Path(__file__).with_name("run_bench.py")
)
run_bench = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(run_bench)


class VerifyOracleTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="bench-oracle-test-"))
        self.task = self.tmp / "demo"
        (self.task / "input").mkdir(parents=True)
        (self.task / "input" / "a.txt").write_text("broken\n", encoding="utf-8")
        (self.task / "check.py").write_text(
            "from pathlib import Path\n"
            "assert Path('a.txt').read_text() == 'fixed\\n'\n"
            "print('PASS')\n",
            encoding="utf-8",
        )

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_good_oracle_passes(self):
        (self.task / "oracle.py").write_text(
            "from pathlib import Path\nPath('a.txt').write_text('fixed\\n')\n",
            encoding="utf-8",
        )
        self.assertTrue(run_bench.verify_oracle("demo", self.task, timeout=30))
        # Scratch workspace is cleaned / isolated: input untouched.
        self.assertEqual(
            (self.task / "input" / "a.txt").read_text(encoding="utf-8"), "broken\n"
        )

    def test_missing_oracle_refused_by_name(self):
        with self.assertRaises(SystemExit) as cm:
            run_bench.verify_oracle("demo", self.task, timeout=30)
        self.assertIn("oracle.py", str(cm.exception))

    def test_oracle_run_honors_task_limit_timeout(self):
        # Per-task limits (cycle 427) bound the agent and checker
        # runs; the oracle (reference solution) run kept the fixed
        # 120s default, so a compile-heavy task whose limits grant
        # 900s could still false-refuse the cohort at startup.
        (self.task / "oracle.py").write_text(
            "import time\nfrom pathlib import Path\n"
            "time.sleep(3)\nPath('a.txt').write_text('fixed\\n')\n",
            encoding="utf-8",
        )
        (self.task / "limits.json").write_text(
            '{"timeout_sec": 1}', encoding="utf-8"
        )
        with self.assertRaises(SystemExit) as cm:
            run_bench.verify_oracle("demo", self.task, timeout=30)
        self.assertIn("oracle timed out after 1s", str(cm.exception))

    def test_oracle_limit_extends_beyond_caller_default(self):
        # The task's declared budget wins over the caller default:
        # a 2s oracle under timeout=1 passes when limits grant 30s.
        (self.task / "oracle.py").write_text(
            "import time\nfrom pathlib import Path\n"
            "time.sleep(2)\nPath('a.txt').write_text('fixed\\n')\n",
            encoding="utf-8",
        )
        (self.task / "limits.json").write_text(
            '{"timeout_sec": 30}', encoding="utf-8"
        )
        self.assertTrue(run_bench.verify_oracle("demo", self.task, timeout=1))

    def test_oracle_checker_timeout_message_names_seconds(self):
        (self.task / "oracle.py").write_text(
            "from pathlib import Path\nPath('a.txt').write_text('fixed\\n')\n",
            encoding="utf-8",
        )
        (self.task / "check.py").write_text(
            "import time\ntime.sleep(3)\nprint('PASS')\n", encoding="utf-8"
        )
        (self.task / "limits.json").write_text(
            '{"checker_timeout_sec": 1, "timeout_sec": 30}', encoding="utf-8"
        )
        with self.assertRaises(SystemExit) as cm:
            run_bench.verify_oracle("demo", self.task, timeout=30)
        self.assertIn("oracle checker timed out after 1s", str(cm.exception))

    def test_checker_stdlib_not_shadowed_by_workspace(self):
        # Separate-verifier integrity: the checker must import the
        # real stdlib even when the (untrusted) workspace contains
        # a same-named module. The workspace is appended after the
        # stdlib paths under `python3 -I`, not prepended.
        (self.task / "input" / "csv.py").write_text(
            "raise RuntimeError('shadowed stdlib')\n", encoding="utf-8"
        )
        (self.task / "input" / "good.py").write_text(
            "def value():\n    return 42\n", encoding="utf-8"
        )
        (self.task / "check.py").write_text(
            "import csv\n"
            "from good import value\n"
            "assert value() == 42\n"
            "assert list(csv.reader(['a,b'])) == [['a', 'b']]\n"
            "print('PASS')\n",
            encoding="utf-8",
        )
        (self.task / "oracle.py").write_text(
            "from pathlib import Path\nPath('a.txt').write_text('fixed\\n')\n",
            encoding="utf-8",
        )
        self.assertTrue(run_bench.verify_oracle("demo", self.task, timeout=30))

    def test_wrong_oracle_fails_checker(self):
        (self.task / "oracle.py").write_text(
            "from pathlib import Path\nPath('a.txt').write_text('still wrong\\n')\n",
            encoding="utf-8",
        )
        with self.assertRaises(SystemExit) as cm:
            run_bench.verify_oracle("demo", self.task, timeout=30)
        self.assertIn("oracle", str(cm.exception).lower())


class TaskLimitsTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="bench-limits-test-"))
        self.task = self.tmp / "demo"
        self.task.mkdir(parents=True)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def write(self, text):
        (self.task / "limits.json").write_text(text, encoding="utf-8")

    def test_missing_file_gives_defaults(self):
        self.assertEqual(run_bench.load_task_limits("demo", self.task), {})

    def test_valid_limits(self):
        self.write(
            '{"timeout_sec": 900, "max_turns": 20, "checker_timeout_sec": 300}'
        )
        self.assertEqual(
            run_bench.load_task_limits("demo", self.task),
            {"timeout_sec": 900, "max_turns": 20, "checker_timeout_sec": 300},
        )

    def test_partial_limits(self):
        self.write('{"max_turns": 5}')
        self.assertEqual(
            run_bench.load_task_limits("demo", self.task), {"max_turns": 5}
        )

    def test_invalid_limits_refused_by_name(self):
        for text in [
            "{",
            "[1, 2]",
            '{"bogus": 1}',
            '{"timeout_sec": 0}',
            '{"timeout_sec": -5}',
            '{"timeout_sec": 1.5}',
            '{"timeout_sec": true}',
            '{"timeout_sec": "900"}',
            '{"max_turns": 0}',
            '{"checker_timeout_sec": 999999}',
        ]:
            self.write(text)
            with self.assertRaises(SystemExit) as cm:
                run_bench.load_task_limits("demo", self.task)
            self.assertIn("demo", str(cm.exception), text)


if __name__ == "__main__":
    unittest.main()
