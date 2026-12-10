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

    def test_wrong_oracle_fails_checker(self):
        (self.task / "oracle.py").write_text(
            "from pathlib import Path\nPath('a.txt').write_text('still wrong\\n')\n",
            encoding="utf-8",
        )
        with self.assertRaises(SystemExit) as cm:
            run_bench.verify_oracle("demo", self.task, timeout=30)
        self.assertIn("oracle", str(cm.exception).lower())


if __name__ == "__main__":
    unittest.main()
