#!/usr/bin/env python3
"""Unit tests for run_bench's oracle verification.

Terminal-Bench tasks carry an oracle (reference) solution; a
task whose checker no solution can pass would otherwise only
surface as agent failures. verify_oracle runs oracle.py in a
scratch copy of the task input and requires check.py to pass.
"""

import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

_spec = importlib.util.spec_from_file_location(
    "run_bench", Path(__file__).with_name("run_bench.py")
)
run_bench = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(run_bench)

_spec_official = importlib.util.spec_from_file_location(
    "run_official", Path(__file__).with_name("run_official.py")
)
run_official = importlib.util.module_from_spec(_spec_official)
_spec_official.loader.exec_module(run_official)


class CheckerEmptinessTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="bench-checker-empty-"))

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def _check(self, text):
        p = self.tmp / "check.py"
        p.write_text(text, encoding="utf-8")
        return run_bench.checker_effectively_empty(p)

    def test_whitespace_and_comment_only_are_empty(self):
        # Size > 0 but no executable code: exits 0 vacuously, so
        # every agent would PASS. The startup size==0 check alone
        # misses these forms.
        self.assertTrue(self._check(""))
        self.assertTrue(self._check("\n\n   \n\t\n"))
        self.assertTrue(self._check("# just a comment\n# another\n"))

    def test_docstring_only_is_empty(self):
        self.assertTrue(self._check('"""only documentation"""\n'))

    def test_real_checker_is_not_empty(self):
        self.assertFalse(self._check("assert False\n"))
        self.assertFalse(self._check("import sys\nsys.exit(1)\n"))
        self.assertFalse(self._check('"""doc"""\nassert True\n'))

    def test_unparseable_is_not_empty(self):
        # Syntax errors keep the old behavior (checker stage
        # fails the task); only provably code-free files refuse
        # at startup.
        self.assertFalse(self._check("def broken(:\n"))


class CheckerEmptyEdgePinTests(unittest.TestCase):
    """checker_effectively_empty AST edge pins (cycle 749
    supplement): only a leading str-constant docstring is
    discounted. Bytes/numeric leading constants, a second
    string statement, future imports, lone defs/classes and
    assignments all count as code; missing files, invalid
    UTF-8 and NUL bytes fail noisy (False), never vacuous."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="checker-edge-"))

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def check(self, text):
        p = self.tmp / "check.py"
        if isinstance(text, bytes):
            p.write_bytes(text)
        else:
            p.write_text(text, encoding="utf-8")
        return run_bench.checker_effectively_empty(p)

    def test_leading_constant_kinds(self):
        # Only a str docstring is discounted; other leading
        # constants are executable statements.
        self.assertFalse(self.check('b"bytes-not-docstring"\n'))
        self.assertFalse(self.check("42\n"))
        self.assertFalse(self.check("3.14\n"))
        self.assertTrue(self.check('r"""raw docstring"""\n'))
        self.assertTrue(self.check('"part one" "part two"\n'))
        # A second string statement remains: not empty.
        self.assertFalse(self.check('"""doc"""\n"another string"\n'))
        self.assertFalse(self.check('"""doc"""; pass\n'))

    def test_code_shapes_are_not_empty(self):
        self.assertFalse(self.check("from __future__ import annotations\n"))
        self.assertFalse(self.check("async def f():\n    pass\n"))
        self.assertFalse(self.check("class C:\n    pass\n"))
        self.assertFalse(self.check("__all__ = []\n"))
        self.assertFalse(self.check("x = 1\n"))
        self.assertFalse(self.check("def f():\n    pass\n"))

    def test_unreadable_inputs_are_not_empty(self):
        # Missing file: OSError path reads as not-empty.
        self.assertFalse(run_bench.checker_effectively_empty(
            self.tmp / "missing.py"))
        # Invalid UTF-8 and NUL bytes: noisy failure preserved.
        self.assertFalse(self.check(b"\xff\xfe\x00bad"))
        self.assertFalse(self.check(b'"""doc"""\x00\n'))

    def test_shebang_and_coding_cookie_are_empty(self):
        self.assertTrue(self.check("#!/usr/bin/env python3\n"))
        self.assertTrue(self.check("# -*- coding: utf-8 -*-\n# only\n"))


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

    def test_effectively_empty_oracle_refused_by_name(self):
        # A whitespace/comment-only oracle does nothing, then
        # surfaces as "oracle solution failed its checker" -
        # misdiagnosing a broken task as a broken solution.
        # Refuse it by name like effectively-empty checkers.
        (self.task / "oracle.py").write_text("\n# nothing here\n", encoding="utf-8")
        with self.assertRaises(SystemExit) as cm:
            run_bench.verify_oracle("demo", self.task, timeout=30)
        self.assertIn("oracle.py", str(cm.exception))
        self.assertIn("empty", str(cm.exception))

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
            "from pathlib import Path\n"
            "from good import value\n"
            "assert value() == 42\n"
            "assert list(csv.reader(['a,b'])) == [['a', 'b']]\n"
            "assert Path('a.txt').read_text() == 'fixed\\n'\n"
            "print('PASS')\n",
            encoding="utf-8",
        )
        (self.task / "oracle.py").write_text(
            "from pathlib import Path\nPath('a.txt').write_text('fixed\\n')\n",
            encoding="utf-8",
        )
        self.assertTrue(run_bench.verify_oracle("demo", self.task, timeout=30))

    def test_checker_passing_on_unmodified_input_refused(self):
        # Negative control: a checker that also passes on the
        # untouched input does not discriminate a solution from
        # doing nothing, so oracle verification must refuse it by
        # name even though the oracle run itself would pass.
        (self.task / "check.py").write_text(
            "print('PASS')\n", encoding="utf-8"
        )
        (self.task / "oracle.py").write_text(
            "from pathlib import Path\nPath('a.txt').write_text('fixed\\n')\n",
            encoding="utf-8",
        )
        with self.assertRaises(SystemExit) as cm:
            run_bench.verify_oracle("demo", self.task, timeout=30)
        self.assertIn("unmodified", str(cm.exception))
        self.assertIn("demo", str(cm.exception))

    def test_wrong_oracle_fails_checker(self):
        (self.task / "oracle.py").write_text(
            "from pathlib import Path\nPath('a.txt').write_text('still wrong\\n')\n",
            encoding="utf-8",
        )
        with self.assertRaises(SystemExit) as cm:
            run_bench.verify_oracle("demo", self.task, timeout=30)
        self.assertIn("oracle", str(cm.exception).lower())


class RedactTwoCopyPinTests(unittest.TestCase):
    """redact() two-copy agreement pins (cycle 773):
    run_bench.redact and run_official.redact are identical
    env-key scrubbers (replace the AUTOBUILD_API_KEY value
    with ***), pinned only separately (709 differential for
    the bench copy, bounded_patch tests for the official
    copy). Drift in either copy lets a key leak into
    stored records or console output on one surface.
    Pinned under controlled env: set, empty, and unset key,
    literal (non-regex) replacement of metachar keys,
    overlapping occurrences, whole-text key, unicode key."""

    def redact_both(self, text):
        return (run_bench.redact(text), run_official.redact(text))

    def test_key_present_replaces_all(self):
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": "sekrit"}):
            bench, official = self.redact_both("a sekrit b sekrit c")
            self.assertEqual(bench, "a *** b *** c")
            self.assertEqual(bench, official)
            bench, official = self.redact_both("sekrit")
            self.assertEqual(bench, "***")
            self.assertEqual(bench, official)

    def test_key_absent_or_empty_passthrough(self):
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": ""}):
            bench, official = self.redact_both("a sekrit b")
            self.assertEqual(bench, "a sekrit b")
            self.assertEqual(bench, official)
        env = {k: v for k, v in os.environ.items()
               if k != "AUTOBUILD_API_KEY"}
        with mock.patch.dict(os.environ, env, clear=True):
            bench, official = self.redact_both("a sekrit b")
            self.assertEqual(bench, "a sekrit b")
            self.assertEqual(bench, official)

    def test_literal_not_regex(self):
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": "a.b*c"}):
            bench, official = self.redact_both("x a.b*c y axxbzc")
            self.assertEqual(bench, "x *** y axxbzc")
            self.assertEqual(bench, official)

    def test_overlapping_and_unicode_keys(self):
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": "aa"}):
            bench, official = self.redact_both("aaaa")
            self.assertEqual(bench, "******")
            self.assertEqual(bench, official)
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": "kéy"}):
            bench, official = self.redact_both("a kéy b")
            self.assertEqual(bench, "a *** b")
            self.assertEqual(bench, official)


class ArgparseWiringPinTests(unittest.TestCase):
    """argparse wiring pins (cycle 774): _jobs_int and
    _positive_int are pinned as functions (cycles 758/763),
    but their wiring into both runners' main() argument
    parsers was unpinned - a registration slip (wrong type
    callable, missing range) would silently accept a
    0 timeout or 9999 workers. Pinned at the CLI surface:
    invalid --jobs/--timeout/--trial values refuse with
    argparse exit code 2 and the type message on stderr
    before any file access, valid boundary values parse
    (proven by a later bad argument being the one refused),
    and _positive_int's bare ValueError leak still surfaces
    as an argparse invalid-value error."""

    def run_main_expect_argparse_error(self, main, argv):
        import contextlib
        import io

        err = io.StringIO()
        with mock.patch.object(sys, "argv", argv):
            with contextlib.redirect_stderr(err):
                with self.assertRaises(SystemExit) as cm:
                    main()
        self.assertEqual(cm.exception.code, 2)
        return err.getvalue()

    def test_run_bench_jobs_refusals(self):
        for bad in ("33", "0", "-1", "abc"):
            err = self.run_main_expect_argparse_error(
                run_bench.main, ["prog", "--jobs", bad])
            self.assertIn("must be an integer in 1..32", err, bad)

    def test_run_bench_positive_refusals(self):
        err = self.run_main_expect_argparse_error(
            run_bench.main, ["prog", "--timeout", "0"])
        self.assertIn("must be a positive integer, got '0'", err)
        err = self.run_main_expect_argparse_error(
            run_bench.main, ["prog", "--max-turns", "abc"])
        self.assertIn("invalid", err)
        self.assertIn("abc", err)

    def test_run_bench_valid_jobs_parses(self):
        # --jobs 32 is accepted; the refusal that follows
        # is the later bad --timeout, in argv order.
        err = self.run_main_expect_argparse_error(
            run_bench.main, ["prog", "--jobs", "32", "--timeout", "0"])
        self.assertIn("must be a positive integer, got '0'", err)
        err = self.run_main_expect_argparse_error(
            run_bench.main, ["prog", "--timeout", "0", "--jobs", "32"])
        self.assertIn("must be a positive integer, got '0'", err)

    def test_run_official_jobs_and_trial_refusals(self):
        for bad in ("99", "0", "nope"):
            err = self.run_main_expect_argparse_error(
                run_official.main, ["prog", "--jobs", bad])
            self.assertIn("must be an integer in 1..32", err, bad)
        err = self.run_main_expect_argparse_error(
            run_official.main, ["prog", "--trial", "0"])
        self.assertIn("must be a positive integer, got '0'", err)
        # Valid --jobs 32 parses; the later --trial refuses.
        err = self.run_main_expect_argparse_error(
            run_official.main, ["prog", "--jobs", "32", "--trial", "0"])
        self.assertIn("must be a positive integer, got '0'", err)


class RunnerSubprocessPinTests(unittest.TestCase):
    """Subprocess pins (cycle 954): argparse wiring is
    pinned in-process (cycle 774), but the real interpreter
    invocation cells - --help exit 0 with usage on stdout,
    validator refusal exit 2 with the type message on
    stderr - were unpinned for both runners.
    """

    def run_script(self, script, *args):
        import subprocess

        path = Path(__file__).resolve().with_name(script)
        return subprocess.run(
            [sys.executable, str(path), *args],
            capture_output=True, text=True, timeout=60,
        )

    def test_run_bench_help_and_refusals(self):
        proc = self.run_script("run_bench.py", "--help")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("usage: run_bench.py", proc.stdout)

        proc = self.run_script("run_bench.py", "--timeout", "0")
        self.assertEqual(proc.returncode, 2, (proc.stdout, proc.stderr))
        self.assertIn("must be a positive integer, got '0'", proc.stderr)
        self.assertEqual(proc.stdout, "")

        proc = self.run_script("run_bench.py", "--jobs", "99")
        self.assertEqual(proc.returncode, 2, (proc.stdout, proc.stderr))
        self.assertIn("must be an integer in 1..32", proc.stderr)

    def test_run_official_help(self):
        proc = self.run_script("run_official.py", "--help")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("usage: run_official.py", proc.stdout)


class MockRunSubprocessPinTests(unittest.TestCase):
    """End-to-end mock subprocess pin (cycle 955): the
    harness main() flow (task discovery, oracle verify,
    agent subprocess, checker, results JSON) is exercised
    in-process with mocks elsewhere; the assembled
    interpreter run against the real binary in a copied
    layout was unpinned. The mock provider deterministically
    fails both starter tasks (documented expected-fail), so
    the pin asserts completion shape, not task success.
    """

    def test_mock_run_end_to_end(self):
        import shutil
        import subprocess
        import tempfile

        binary = (
            Path(__file__).resolve().parent.parent
            / "target" / "release" / "autobuild"
        )
        if not binary.exists():
            self.skipTest("release binary not built")
        tmp = Path(tempfile.mkdtemp(prefix="runbench-sub-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench = tmp / "benchmarks"
        (bench / "tasks").mkdir(parents=True)
        src_root = Path(__file__).resolve().parent
        shutil.copyfile(src_root / "run_bench.py", bench / "run_bench.py")
        for task in ("fix-average", "add-slugify"):
            shutil.copytree(src_root / "tasks" / task, bench / "tasks" / task)
        out = tmp / "out.json"
        proc = subprocess.run(
            [
                sys.executable, str(bench / "run_bench.py"),
                "--provider", "mock",
                "--binary", str(binary),
                "--tasks", "fix-average", "add-slugify",
                "--out", str(out),
            ],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        data = json.loads(out.read_text(encoding="utf-8"))
        results = {r["task"]: r["pass"] for r in data["results"]}
        self.assertEqual(
            results, {"fix-average": False, "add-slugify": False})

    def test_verify_oracles_end_to_end(self):
        # --verify-oracles variant (cycle 956): oracle
        # solutions run in scratch copies and must pass
        # their checkers before the (mock) agent runs are
        # graded; both starter oracles pass in ~1s total.
        import shutil
        import subprocess
        import tempfile

        binary = (
            Path(__file__).resolve().parent.parent
            / "target" / "release" / "autobuild"
        )
        if not binary.exists():
            self.skipTest("release binary not built")
        tmp = Path(tempfile.mkdtemp(prefix="runbench-oracle-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench = tmp / "benchmarks"
        (bench / "tasks").mkdir(parents=True)
        src_root = Path(__file__).resolve().parent
        shutil.copyfile(src_root / "run_bench.py", bench / "run_bench.py")
        for task in ("fix-average", "add-slugify"):
            shutil.copytree(src_root / "tasks" / task, bench / "tasks" / task)
        out = tmp / "out.json"
        proc = subprocess.run(
            [
                sys.executable, str(bench / "run_bench.py"),
                "--provider", "mock",
                "--binary", str(binary),
                "--tasks", "fix-average", "add-slugify",
                "--verify-oracles",
                "--out", str(out),
            ],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        self.assertIn("oracle fix-average OK", proc.stdout)
        self.assertIn("oracle add-slugify OK", proc.stdout)
        self.assertIn("pass@1 0/2", proc.stdout)
        data = json.loads(out.read_text(encoding="utf-8"))
        results = {r["task"]: r["pass"] for r in data["results"]}
        self.assertEqual(
            results, {"fix-average": False, "add-slugify": False})

    def test_broken_oracle_refuses_before_agent_runs(self):
        # Broken-oracle refusal (cycle 957): with
        # --verify-oracles, a task whose oracle fails its
        # checker refuses the whole run at exit 1 with the
        # named task on stderr and no results file - agent
        # runs never start. Verified manually first.
        import shutil
        import subprocess
        import tempfile

        binary = (
            Path(__file__).resolve().parent.parent
            / "target" / "release" / "autobuild"
        )
        if not binary.exists():
            self.skipTest("release binary not built")
        tmp = Path(tempfile.mkdtemp(prefix="runbench-bad-oracle-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench = tmp / "benchmarks"
        (bench / "tasks").mkdir(parents=True)
        src_root = Path(__file__).resolve().parent
        shutil.copyfile(src_root / "run_bench.py", bench / "run_bench.py")
        shutil.copytree(
            src_root / "tasks" / "fix-average", bench / "tasks" / "fix-average")
        (bench / "tasks" / "fix-average" / "oracle.py").write_text(
            'raise SystemExit("oracle broken intentionally")\n',
            encoding="utf-8")
        out = tmp / "out.json"
        proc = subprocess.run(
            [
                sys.executable, str(bench / "run_bench.py"),
                "--provider", "mock",
                "--binary", str(binary),
                "--tasks", "fix-average",
                "--verify-oracles",
                "--out", str(out),
            ],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("oracle failed", proc.stderr)
        self.assertIn("fix-average", proc.stderr)
        self.assertFalse(out.exists())

    def _layout(self, tmp):
        import shutil

        binary = (
            Path(__file__).resolve().parent.parent
            / "target" / "release" / "autobuild"
        )
        if not binary.exists():
            self.skipTest("release binary not built")
        bench = tmp / "benchmarks"
        (bench / "tasks").mkdir(parents=True)
        src_root = Path(__file__).resolve().parent
        shutil.copyfile(src_root / "run_bench.py", bench / "run_bench.py")
        for task in ("fix-average", "add-slugify"):
            shutil.copytree(src_root / "tasks" / task, bench / "tasks" / task)
        return bench, binary

    def test_unknown_task_refuses_subprocess(self):
        # Unknown task id (cycle 958): refused up front by
        # name at exit 1 with no results file - a typo'd id
        # must not crash mid-cohort or silently run zero
        # tasks. Verified manually first.
        import subprocess
        import tempfile

        tmp = Path(tempfile.mkdtemp(prefix="runbench-unknown-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench, binary = self._layout(tmp)
        out = tmp / "out.json"
        proc = subprocess.run(
            [
                sys.executable, str(bench / "run_bench.py"),
                "--provider", "mock",
                "--binary", str(binary),
                "--tasks", "nosuchtask",
                "--out", str(out),
            ],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("unknown task id(s)", proc.stderr)
        self.assertIn("nosuchtask", proc.stderr)
        self.assertFalse(out.exists())

    def test_regrade_without_workspaces_skips(self):
        # Regrade without retained workspaces (cycle 958):
        # --regrade re-checks stored results without
        # rerunning agents; workspaces that were not
        # retained skip by name and the summary counts
        # them skipped, still exit 0. Verified manually.
        import subprocess
        import tempfile

        tmp = Path(tempfile.mkdtemp(prefix="runbench-regrade-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench, binary = self._layout(tmp)
        out = tmp / "out.json"
        base = [
            sys.executable, str(bench / "run_bench.py"),
            "--provider", "mock",
            "--binary", str(binary),
        ]
        proc = subprocess.run(
            base + ["--tasks", "fix-average", "add-slugify",
                    "--out", str(out)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        proc = subprocess.run(
            base + ["--regrade", str(out)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        self.assertIn("skipped (no retained workspace)", proc.stdout)
        self.assertIn("regraded 2 record(s): 0 pass, 0 fail, 2 skipped",
                      proc.stdout)


    def test_regrade_with_retained_workspace_subprocess(self):
        # Regrade with retained workspace (cycle 959):
        # AUTOBUILD_BENCH_KEEP_WORKSPACE retains each task
        # workspace and records its path; --regrade then
        # re-checks the retained tree instead of skipping
        # (cycle 958), reporting fail (was False) for the
        # mock's unfinished starter code, and a missing
        # results file refuses by name at exit 1. Verified
        # manually first in a temp layout.
        import subprocess
        import tempfile

        tmp = Path(tempfile.mkdtemp(prefix="runbench-regrade2-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench, binary = self._layout(tmp)
        out = tmp / "out.json"
        env = dict(os.environ)
        env["AUTOBUILD_BENCH_KEEP_WORKSPACE"] = "1"
        base = [
            sys.executable, str(bench / "run_bench.py"),
            "--provider", "mock",
            "--binary", str(binary),
        ]
        proc = subprocess.run(
            base + ["--tasks", "fix-average", "--out", str(out)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
            env=env,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        data = json.loads(out.read_text(encoding="utf-8"))
        workspace = data["results"][0].get("workspace") or ""
        self.assertTrue(workspace, data["results"][0])
        self.addCleanup(shutil.rmtree, workspace, ignore_errors=True)

        proc = subprocess.run(
            base + ["--regrade", str(out)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
            env=env,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        self.assertIn("fix-average: fail (was False)", proc.stdout)
        self.assertIn("regraded 1 record(s): 0 pass, 1 fail, 0 skipped",
                      proc.stdout)

        proc = subprocess.run(
            base + ["--regrade", str(tmp / "missing.json")],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
            env=env,
        )
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("cannot read results file", proc.stderr)


    def test_regrade_pass_flip_and_out_subprocess(self):
        # Regrade pass-flip (cycle 960): fixing the retained
        # workspace then regrading reports pass (was False);
        # without --regrade-out the stored record is left
        # untouched (report-only), with it only graded rows
        # are written to the new file. Verified manually
        # first (stdout pass (was False); file pass unchanged
        # without --regrade-out).
        import subprocess
        import tempfile

        tmp = Path(tempfile.mkdtemp(prefix="runbench-regrade3-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench, binary = self._layout(tmp)
        out = tmp / "out.json"
        env = dict(os.environ)
        env["AUTOBUILD_BENCH_KEEP_WORKSPACE"] = "1"
        base = [
            sys.executable, str(bench / "run_bench.py"),
            "--provider", "mock",
            "--binary", str(binary),
        ]
        proc = subprocess.run(
            base + ["--tasks", "fix-average", "--out", str(out)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
            env=env,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        data = json.loads(out.read_text(encoding="utf-8"))
        workspace = Path(data["results"][0]["workspace"])
        self.addCleanup(shutil.rmtree, workspace, ignore_errors=True)
        (workspace / "stats.py").write_text(
            "def average(xs):\n"
            "    if len(xs) == 0:\n"
            "        raise ValueError('empty list')\n"
            "    return sum(xs) / len(xs)\n",
            encoding="utf-8")

        proc = subprocess.run(
            base + ["--regrade", str(out)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
            env=env,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        self.assertIn("fix-average: pass (was False)", proc.stdout)
        self.assertIn("regraded 1 record(s): 1 pass, 0 fail, 0 skipped",
                      proc.stdout)
        stored = json.loads(out.read_text(encoding="utf-8"))
        self.assertEqual(stored["results"][0]["pass"], False)

        regraded_out = tmp / "regraded.json"
        proc = subprocess.run(
            base + ["--regrade", str(out),
                    "--regrade-out", str(regraded_out)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
            env=env,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        rows = json.loads(
            regraded_out.read_text(encoding="utf-8"))["results"]
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["pass"], True)
        self.assertEqual(rows[0]["regraded"], True)


    def test_regrade_strict_and_skipped_out_subprocess(self):
        # Strict exit + skipped-only regrade-out (cycle
        # 961): --strict turns a failed regrade into exit 1
        # (CI gate), and --regrade-out over records that
        # were all skipped writes an empty graded results
        # file - never pass=False rows that compare.py
        # would silently re-score as failures. Verified
        # manually first in a temp layout.
        import subprocess
        import tempfile

        tmp = Path(tempfile.mkdtemp(prefix="runbench-regrade4-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench, binary = self._layout(tmp)
        base = [
            sys.executable, str(bench / "run_bench.py"),
            "--provider", "mock",
            "--binary", str(binary),
        ]
        env = dict(os.environ)
        env["AUTOBUILD_BENCH_KEEP_WORKSPACE"] = "1"
        out = tmp / "out.json"
        proc = subprocess.run(
            base + ["--tasks", "fix-average", "--out", str(out)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
            env=env,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        data = json.loads(out.read_text(encoding="utf-8"))
        workspace = data["results"][0].get("workspace") or ""
        if workspace:
            self.addCleanup(shutil.rmtree, workspace, ignore_errors=True)

        proc = subprocess.run(
            base + ["--regrade", str(out), "--strict"],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
            env=env,
        )
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("regraded 1 record(s): 0 pass, 1 fail, 0 skipped",
                      proc.stdout)

        out2 = tmp / "out2.json"
        proc = subprocess.run(
            base + ["--tasks", "fix-average", "add-slugify",
                    "--out", str(out2)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        regraded_out = tmp / "regraded.json"
        proc = subprocess.run(
            base + ["--regrade", str(out2),
                    "--regrade-out", str(regraded_out)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        self.assertIn("0 graded record(s)", proc.stdout)
        rows = json.loads(
            regraded_out.read_text(encoding="utf-8"))["results"]
        self.assertEqual(rows, [])


    def test_regrade_combination_guards_subprocess(self):
        # Regrade combination guards (cycle 962): --tasks
        # cannot combine with --regrade (regrade covers every
        # record; scope with --tasks in a normal run) and
        # --jobs cannot combine with --regrade (sequential in
        # file order); both refuse by name at exit 1 before
        # any checker runs. Verified manually first.
        import subprocess
        import tempfile

        tmp = Path(tempfile.mkdtemp(prefix="runbench-guard-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench, binary = self._layout(tmp)
        base = [
            sys.executable, str(bench / "run_bench.py"),
            "--provider", "mock",
            "--binary", str(binary),
            "--regrade", str(tmp / "out.json"),
        ]
        for extra, want in [
            (["--tasks", "fix-average"],
             "--tasks cannot combine with --regrade"),
            (["--jobs", "2"],
             "--jobs cannot combine with --regrade"),
        ]:
            proc = subprocess.run(
                base + extra,
                capture_output=True, text=True, timeout=180, cwd=str(tmp),
            )
            self.assertEqual(proc.returncode, 1, (extra, proc.stdout, proc.stderr))
            self.assertIn(want, proc.stderr)


    def test_regrade_malformed_and_unwritable_out_subprocess(self):
        # Malformed regrade inputs + unwritable out (cycle
        # 963): regrade_results refuses malformed/shape-wrong
        # results files by name at exit 1 before any checker
        # runs, and an unwritable --regrade-out surfaces the
        # named write failure after the summary prints.
        # Verified manually first in a temp layout.
        import subprocess
        import tempfile

        tmp = Path(tempfile.mkdtemp(prefix="runbench-regrade5-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench, binary = self._layout(tmp)
        base = [
            sys.executable, str(bench / "run_bench.py"),
            "--provider", "mock",
            "--binary", str(binary),
        ]
        bad = tmp / "bad.json"
        bad.write_text("{bad", encoding="utf-8")
        proc = subprocess.run(
            base + ["--regrade", str(bad)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("invalid results file", proc.stderr)

        shape = tmp / "shape.json"
        shape.write_text('{"results": {}}', encoding="utf-8")
        proc = subprocess.run(
            base + ["--regrade", str(shape)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("expected an object with a results list", proc.stderr)

        out = tmp / "out.json"
        proc = subprocess.run(
            base + ["--tasks", "fix-average", "--out", str(out)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        proc = subprocess.run(
            base + ["--regrade", str(out),
                    "--regrade-out", str(tmp / "missing-dir" / "x.json")],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("regraded 1 record(s)", proc.stdout)
        self.assertIn("cannot write", proc.stderr)


    def test_regrade_missing_task_and_no_checker_subprocess(self):
        # Missing-task refusal + no-checker skip (cycle
        # 964): a record without a valid task string refuses
        # by name at exit 1 before any checker runs; a record
        # whose task has no checker in this layout skips by
        # name at exit 0. Verified manually first in a temp
        # layout.
        import subprocess
        import tempfile

        tmp = Path(tempfile.mkdtemp(prefix="runbench-regrade6-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench, binary = self._layout(tmp)
        base = [
            sys.executable, str(bench / "run_bench.py"),
            "--provider", "mock",
            "--binary", str(binary),
        ]
        ghost_ws = tmp / "ws-ghost"
        ghost_ws.mkdir()

        bad_task = tmp / "ghost1.json"
        bad_task.write_text(json.dumps(
            {"results": [{"pass": True, "workspace": str(ghost_ws)}]}),
            encoding="utf-8")
        proc = subprocess.run(
            base + ["--regrade", str(bad_task)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("result record missing/invalid task", proc.stderr)

        ghost = tmp / "ghost2.json"
        ghost.write_text(json.dumps(
            {"results": [{"task": "ghost", "pass": True,
                          "workspace": str(ghost_ws)}]}),
            encoding="utf-8")
        proc = subprocess.run(
            base + ["--regrade", str(ghost)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        self.assertIn("ghost: skipped (no checker for task)", proc.stdout)
        self.assertIn("regraded 1 record(s): 0 pass, 0 fail, 1 skipped",
                      proc.stdout)


    def test_regrade_bom_refuses_subprocess(self):
        # BOM results file (cycle 971): regrade_results
        # decodes strict utf-8 (like compare.load, unlike
        # merge/run_official utf-8-sig), so a BOM-prefixed
        # results file refuses as invalid at exit 1 before
        # any checker runs. Verified manually first.
        import subprocess
        import tempfile

        tmp = Path(tempfile.mkdtemp(prefix="runbench-bom-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench, binary = self._layout(tmp)
        results = tmp / "bomresults.json"
        results.write_bytes(
            b"\xef\xbb\xbf"
            + json.dumps({"results": [
                {"task": "fix-average", "pass": True,
                 "workspace": str(tmp / "ws")}]}).encode())
        proc = subprocess.run(
            [sys.executable, str(bench / "run_bench.py"),
             "--provider", "mock", "--binary", str(binary),
             "--regrade", str(results)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
        self.assertIn("invalid results file", proc.stderr)
        self.assertIn("BOM", proc.stderr)
        self.assertEqual(proc.stdout, "")


    def test_mock_run_nested_out_subprocess(self):
        # Nested --out parents (cycle 975): a normal mock
        # run with --out under nonexistent directories
        # creates the parents on demand and writes the
        # results file there at exit 0. Verified manually
        # first in a temp layout.
        import subprocess
        import tempfile

        tmp = Path(tempfile.mkdtemp(prefix="runbench-nested-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench, binary = self._layout(tmp)
        out = tmp / "deep" / "deeper" / "out.json"
        self.assertFalse(out.parent.exists())
        proc = subprocess.run(
            [sys.executable, str(bench / "run_bench.py"),
             "--provider", "mock", "--binary", str(binary),
             "--tasks", "fix-average", "--out", str(out)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        self.assertTrue(out.exists())
        data = json.loads(out.read_text(encoding="utf-8"))
        self.assertEqual(len(data["results"]), 1)
        self.assertEqual(data["results"][0]["task"], "fix-average")
        self.assertIs(data["results"][0]["pass"], False)


    def test_mock_run_jobs2_order_subprocess(self):
        # Parallel jobs order (cycle 979): --jobs 2 runs
        # concurrently (rows print in completion order) but
        # the stored results stay in task-selection order,
        # so downstream compare/merge inputs are stable.
        # Verified manually first in a temp layout.
        import subprocess
        import tempfile

        tmp = Path(tempfile.mkdtemp(prefix="runbench-jobs-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        bench, binary = self._layout(tmp)
        out = tmp / "jobs.json"
        proc = subprocess.run(
            [sys.executable, str(bench / "run_bench.py"),
             "--provider", "mock", "--binary", str(binary),
             "--tasks", "fix-average", "add-slugify",
             "--jobs", "2", "--out", str(out)],
            capture_output=True, text=True, timeout=180, cwd=str(tmp),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr[-2000:])
        data = json.loads(out.read_text(encoding="utf-8"))
        self.assertEqual([r["task"] for r in data["results"]],
                         ["fix-average", "add-slugify"])
        self.assertEqual([r["pass"] for r in data["results"]], [False, False])
        self.assertEqual((data["passed"], data["total"]), (0, 2))


class PerfCopyAgreementPinTests(unittest.TestCase):
    """parse_perf / perf_metrics two-copy agreement pins
    (cycle 769): run_bench.parse_perf and
    run_official.perf_metrics share the same perf-line
    regex (last match wins, anti-inflation) but were only
    pinned separately. Drift between the copies would
    desync local-bench accounting from official accounting
    on the same agent output. Pinned: agreement on every
    shared key over generated perf-line variants (tok
    segment present/absent, cached count, reasoning
    tokens, reasoning=dropped, cost shapes, multiple
    perf-shaped lines, no match), embedded in noise text."""

    COMMON = ("tool_calls", "prompt_tokens", "completion_tokens",
              "cost_usd", "reasoning_tokens", "reasoning_dropped")

    def assert_agree(self, agent_out):
        local = run_bench.parse_perf(agent_out)
        official = run_official.perf_metrics(agent_out)
        for key in self.COMMON:
            self.assertEqual(local[key], official[key],
                             f"{key} for {agent_out!r}")

    def test_perf_line_variants_agree(self):
        lines = [
            "perf 123ms · tools 4 · provider http · tok 100+20 $0.0010 cached 5",
            "perf 5ms · tools 0 · provider mock",
            "perf 9ms · tools 2 · provider http · tok 1+2 $1",
            "perf 9ms · tools 2 · provider http · tok 1+2 $0.5 cached 0",
            "perf 9ms · tools 2 · provider http reasoning 42",
            "perf 9ms · tools 2 · provider http · tok 3+4 $0.0000 cached 0 reasoning 7",
            "perf 9ms · tools 2 · provider http · reasoning=dropped",
            "perf 9ms · tools 2 · provider http reasoning 7 · reasoning=dropped",
            "perf 10ms · tools 3 · provider http · tok 5+5 $12.3456789 cached 99 reasoning 7 · reasoning=dropped",
            "no perf line at all",
            "",
            "perf 1ms · tools 1 · provider http · tok 0+0 $0.0000 cached 0",
        ]
        for line in lines:
            self.assert_agree(line)
            self.assert_agree(f"noise before\n{line}\nnoise after")

    def test_last_match_wins_in_both(self):
        fake = "perf 999ms · tools 99 · provider fake · tok 999+999 $9.9999"
        real = "perf 3ms · tools 1 · provider http · tok 7+8 $0.0001"
        out = f"{fake}\nsome agent text\n{real}\n"
        self.assert_agree(out)
        local = run_bench.parse_perf(out)
        self.assertEqual(local["tool_calls"], 1)
        self.assertEqual(local["prompt_tokens"], 7)
        # First-only line still parses the same in both.
        self.assert_agree(fake)


class RunBenchCopyAgreementPinTests(unittest.TestCase):
    """run_bench copied-helper pins (cycle 759): wilson
    here is the third copy of the headline interval and
    _jobs_int a second copy of the official runner's type;
    both had zero test references. Pinned by exact
    agreement with the compare/run_official copies over
    grids and probe strings (exception type and message
    included), drift in any copy desyncs a headline."""

    def _load_compare(self):
        spec = importlib.util.spec_from_file_location(
            "compare_rb_ref", Path(__file__).with_name("compare.py"))
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        return mod

    def test_wilson_three_copy_agreement(self):
        compare = self._load_compare()
        for n in (1, 2, 5, 10, 100, 176, 1000):
            for k in range(n + 1):
                mine = run_bench.wilson(k, n)
                self.assertEqual(mine, compare.wilson(k, n),
                                 f"rb-vs-compare {k}/{n}")
                self.assertEqual(mine, run_official.wilson(k, n),
                                 f"rb-vs-official {k}/{n}")
        for z in (1.0, 2.576):
            for k, n in [(0, 10), (5, 10), (58, 176), (100, 100)]:
                self.assertEqual(run_bench.wilson(k, n, z),
                                 compare.wilson(k, n, z), f"{k}/{n} z={z}")
        self.assertEqual(run_bench.wilson(0, 0), (0.0, 0.0))
        self.assertEqual(round(run_bench.wilson(58, 176)[1], 4), 0.4020)
        with self.assertRaises(TypeError):
            run_bench.wilson(10, 5)

    def test_jobs_int_two_copy_agreement(self):
        def outcome(fn, s):
            try:
                return ("ok", fn(s))
            except Exception as e:
                return (type(e).__name__, str(e))

        for s in ["1", "32", "16", " 12 ", "+5", "0", "33", "-1",
                  "100", "abc", "3.5", "0x10", ""]:
            self.assertEqual(outcome(run_bench._jobs_int, s),
                             outcome(run_official._jobs_int, s), s)


    def test_positive_int_two_copy_agreement(self):
        def outcome(fn, s):
            try:
                return ("ok", fn(s))
            except Exception as e:
                return (type(e).__name__, str(e))

        for s in ["1", "5", " 7 ", "+3", "0", "-3", "abc", "3.5", ""]:
            self.assertEqual(outcome(run_bench._positive_int, s),
                             outcome(run_official._positive_int, s), s)


class IsolatedCheckerCmdPinTests(unittest.TestCase):
    """isolated_checker_cmd pins (cycle 759): the checker
    invocation must not be hijackable by workspace files
    (a workspace csv.py shadowing the stdlib inside the
    grader would corrupt every verdict). Pins the argv
    structure, runs the command for real against a hostile
    workspace module, and checks sys.argv reset, __main__
    run name, stdlib csv intact, and appended-path order."""

    def test_structure(self):
        cmd = run_bench.isolated_checker_cmd(
            Path("/task/check.py"), Path("/work"))
        self.assertEqual(cmd[0], sys.executable)
        self.assertEqual(cmd[1], "-I")
        self.assertEqual(cmd[2], "-c")
        self.assertIn("runpy.run_path(p, run_name='__main__')", cmd[3])
        self.assertEqual(cmd[4:], ["/task/check.py", "/work", "/task"])

    def test_stdlib_not_shadowed_run(self):
        tmp = Path(tempfile.mkdtemp(prefix="bench-isolated-"))
        try:
            task = tmp / "task"
            task.mkdir()
            work = tmp / "work"
            work.mkdir()
            (work / "csv.py").write_text(
                "raise RuntimeError('shadowed stdlib')\nSHADOW = True\n",
                encoding="utf-8")
            check = task / "check.py"
            check.write_text(
                "import csv, json, sys\n"
                "print(json.dumps({'argv': sys.argv, 'name': __name__, "
                "'has_reader': hasattr(csv, 'reader'), "
                "'shadow': getattr(csv, 'SHADOW', False), "
                "'path': sys.path}))\n",
                encoding="utf-8")
            cmd = run_bench.isolated_checker_cmd(check, work)
            proc = subprocess.run(cmd, capture_output=True, text=True,
                                  timeout=30, cwd=work)
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertNotIn("shadowed", proc.stderr)
            info = json.loads(proc.stdout.strip().splitlines()[-1])
            self.assertEqual(info["argv"], [str(check)])
            self.assertEqual(info["name"], "__main__")
            self.assertTrue(info["has_reader"])
            self.assertFalse(info["shadow"])
            # Bootstrap APPENDS checker dir then workspace:
            # they land after every stdlib entry, in that order.
            self.assertEqual(info["path"][-2:], [str(task), str(work)])
            self.assertNotEqual(info["path"][0], str(work))
        finally:
            shutil.rmtree(tmp, ignore_errors=True)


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


class TaskLimitsEdgePinTests(unittest.TestCase):
    """load_task_limits edge pins (cycle 753 supplement):
    TaskLimitsTests pins missing/valid/partial basics and a
    refusal list. Edges pinned here: exact lo/hi boundary
    values accepted, boundary-adjacent values refused, the
    64KiB size cap (over refused by name, exactly-at-cap
    accepted), invalid UTF-8 and empty files refused,
    limits.json as a directory refused via the read path,
    duplicate JSON keys last-wins, null/nested values
    refused, refusal messages naming the key and range,
    and a fresh dict returned per call."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="bench-limits-edge-"))
        self.task = self.tmp / "demo"
        self.task.mkdir(parents=True)
        self.path = self.task / "limits.json"

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def write(self, text):
        self.path.write_text(text, encoding="utf-8")

    def load(self):
        return run_bench.load_task_limits("demo", self.task)

    def test_boundary_values_accepted(self):
        self.write('{"timeout_sec": 1, "checker_timeout_sec": 1, "max_turns": 1}')
        self.assertEqual(
            self.load(),
            {"timeout_sec": 1, "checker_timeout_sec": 1, "max_turns": 1},
        )
        self.write(
            '{"timeout_sec": 86400, "checker_timeout_sec": 3600, "max_turns": 1000}'
        )
        self.assertEqual(
            self.load(),
            {
                "timeout_sec": 86400,
                "checker_timeout_sec": 3600,
                "max_turns": 1000,
            },
        )

    def test_boundary_adjacent_values_refused(self):
        for text in [
            '{"timeout_sec": 86401}',
            '{"checker_timeout_sec": 3601}',
            '{"max_turns": 1001}',
        ]:
            self.write(text)
            with self.assertRaises(SystemExit):
                self.load()

    def test_oversize_refused_and_exact_cap_accepted(self):
        body = '{"max_turns": 5}'
        self.write(body + " " * (65537 - len(body)))
        with self.assertRaises(SystemExit) as cm:
            self.load()
        self.assertIn("exceeds 64KiB", str(cm.exception))
        self.write(body + " " * (65536 - len(body)))
        self.assertEqual(self.load(), {"max_turns": 5})

    def test_invalid_utf8_and_empty_refused(self):
        self.path.write_bytes(b'{"max_turns": "\xff"}')
        with self.assertRaises(SystemExit) as cm:
            self.load()
        self.assertIn("invalid limits.json", str(cm.exception))
        self.write("")
        with self.assertRaises(SystemExit):
            self.load()
        self.write("   \n")
        with self.assertRaises(SystemExit):
            self.load()

    def test_directory_in_place_of_file_refused(self):
        self.path.mkdir()
        with self.assertRaises(SystemExit) as cm:
            self.load()
        self.assertIn("cannot read limits.json", str(cm.exception))

    def test_duplicate_keys_last_wins(self):
        self.write('{"max_turns": 5, "max_turns": 9}')
        self.assertEqual(self.load(), {"max_turns": 9})

    def test_null_and_nested_values_refused(self):
        for text in ['{"max_turns": null}', '{"max_turns": {"x": 1}}',
                     '{"max_turns": [5]}']:
            self.write(text)
            with self.assertRaises(SystemExit):
                self.load()

    def test_messages_name_key_and_range(self):
        self.write('{"bogus": 1}')
        with self.assertRaises(SystemExit) as cm:
            self.load()
        self.assertIn("unknown key: bogus", str(cm.exception))
        self.write('{"timeout_sec": 86401}')
        with self.assertRaises(SystemExit) as cm:
            self.load()
        self.assertIn(
            "timeout_sec must be an integer in 1..86400", str(cm.exception))

    def test_fresh_dict_each_call(self):
        self.write('{"max_turns": 5}')
        first = self.load()
        first["max_turns"] = 999
        self.assertEqual(self.load(), {"max_turns": 5})


class RegradeTests(unittest.TestCase):
    """Regrading reruns the (possibly updated) checker against a
    retained workspace without rerunning the agent — the cheap
    verifier-iteration loop. Records without a retained
    workspace are skipped by name, never silently re-passed."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="bench-regrade-test-"))
        self._old_tasks = run_bench.TASKS_DIR
        run_bench.TASKS_DIR = self.tmp / "tasks"
        (run_bench.TASKS_DIR / "demo").mkdir(parents=True)
        (run_bench.TASKS_DIR / "demo" / "check.py").write_text(
            "from pathlib import Path\n"
            "assert Path('a.txt').read_text() == 'fixed\\n'\n",
            encoding="utf-8",
        )
        self.ws_ok = self.tmp / "ws-ok"
        self.ws_ok.mkdir()
        (self.ws_ok / "a.txt").write_text("fixed\n", encoding="utf-8")
        self.ws_bad = self.tmp / "ws-bad"
        self.ws_bad.mkdir()
        (self.ws_bad / "a.txt").write_text("broken\n", encoding="utf-8")

    def tearDown(self):
        run_bench.TASKS_DIR = self._old_tasks
        shutil.rmtree(self.tmp, ignore_errors=True)

    def write_results(self, records):
        path = self.tmp / "results.json"
        path.write_text(json.dumps({"results": records}), encoding="utf-8")
        return path

    def test_regrade_pass_fail_and_skip(self):
        path = self.write_results([
            {"task": "demo", "pass": True, "workspace": str(self.ws_ok)},
            {"task": "demo", "pass": True, "workspace": str(self.ws_bad)},
            {"task": "demo", "pass": False, "workspace": ""},
            {"task": "demo", "pass": True, "workspace": str(self.tmp / "gone")},
        ])
        out = run_bench.regrade_results(path)
        self.assertEqual(
            [(o["task"], o["was"], o["now"]) for o in out],
            [
                ("demo", True, "pass"),
                ("demo", True, "fail"),
                ("demo", False, "skipped"),
                ("demo", True, "skipped"),
            ],
        )

    def test_regrade_out_unwritable_refused_by_name(self):
        # Regrade-out write failure pin (cycle 801): the
        # regrade branch converts write_atomic OSError into
        # a named SystemExit ("cannot write {path}: ...")
        # instead of a traceback, and creates nothing.
        from unittest import mock

        results_path = self.write_results([
            {"task": "demo", "pass": True, "workspace": str(self.ws_ok)},
        ])
        out_path = self.tmp / "missing-dir" / "regraded.json"
        argv = ["run_bench.py", "--regrade", str(results_path),
                "--regrade-out", str(out_path)]
        with mock.patch.object(run_bench.sys, "argv", argv):
            with self.assertRaises(SystemExit) as cm:
                run_bench.main()
        self.assertIn(f"cannot write {out_path}", str(cm.exception))
        self.assertFalse(out_path.exists())
        self.assertFalse(out_path.with_name(out_path.name + ".tmp").exists())

    def test_regrade_out_writes_compare_consumable_results(self):
        # Regrade outcomes must be publishable: --regrade-out
        # writes a results-shaped file (task/pass/seconds/
        # workspace per record) that compare.py can load and
        # aggregate like a fresh cohort, so a checker change can
        # be re-scored without rerunning agents.
        from unittest import mock

        results_path = self.write_results([
            {"task": "demo", "pass": True, "workspace": str(self.ws_ok)},
            {"task": "demo", "pass": True, "workspace": str(self.ws_bad)},
        ])
        out_path = self.tmp / "regraded.json"
        argv = ["run_bench.py", "--regrade", str(results_path),
                "--regrade-out", str(out_path)]
        with mock.patch.object(run_bench.sys, "argv", argv):
            self.assertEqual(run_bench.main(), 0)
        written = json.loads(out_path.read_text(encoding="utf-8"))
        rows = written["results"]
        self.assertEqual([r["task"] for r in rows], ["demo", "demo"])
        self.assertEqual([r["pass"] for r in rows], [True, False])
        for r in rows:
            self.assertGreaterEqual(r["seconds"], 0)
            self.assertTrue(r["workspace"])
        # --strict turns a regrade failure into exit 1.
        with mock.patch.object(run_bench.sys, "argv", argv + ["--strict"]):
            self.assertEqual(run_bench.main(), 1)

    def test_regrade_out_without_regrade_refused(self):
        # --regrade-out alone was silently ignored: main fell
        # through to a normal cohort run and wrote nothing where
        # the operator expected regraded results. Refuse by name.
        from unittest import mock

        out_path = self.tmp / "regraded.json"
        argv = ["run_bench.py", "--provider", "mock",
                "--regrade-out", str(out_path)]
        with mock.patch.object(run_bench.sys, "argv", argv):
            with self.assertRaises(SystemExit) as cm:
                run_bench.main()
        self.assertIn("--regrade-out requires --regrade", str(cm.exception))
        self.assertFalse(out_path.exists())

    def test_verify_oracles_with_regrade_refused(self):
        # --verify-oracles only runs in the normal cohort path;
        # combined with --regrade it was silently ignored (the
        # regrade branch returns first), implying oracle checks
        # that never happened. Refuse the combination by name.
        from unittest import mock

        results_path = self.write_results([
            {"task": "demo", "pass": True, "workspace": str(self.ws_ok)},
        ])
        argv = ["run_bench.py", "--regrade", str(results_path),
                "--verify-oracles"]
        with mock.patch.object(run_bench.sys, "argv", argv):
            with self.assertRaises(SystemExit) as cm:
                run_bench.main()
        self.assertIn("--verify-oracles", str(cm.exception))
        self.assertIn("--regrade", str(cm.exception))

    def test_tasks_with_regrade_refused(self):
        # --tasks scopes a normal cohort run; regrade instead
        # covers every record in the results file, so --tasks
        # combined with --regrade was silently ignored (an
        # operator expecting a scoped regrade gets all records
        # regraded). Refuse the combination by name.
        from unittest import mock

        results_path = self.write_results([
            {"task": "demo", "pass": True, "workspace": str(self.ws_ok)},
        ])
        argv = ["run_bench.py", "--regrade", str(results_path),
                "--tasks", "demo"]
        with mock.patch.object(run_bench.sys, "argv", argv):
            with self.assertRaises(SystemExit) as cm:
                run_bench.main()
        self.assertIn("--tasks", str(cm.exception))
        self.assertIn("--regrade", str(cm.exception))

    def test_regrade_refusal_precedence(self):
        # Precedence pins (cycle 775 supplement): when
        # several incoherent combinations apply at once,
        # the first check in main() wins - regrade-out
        # without regrade, then verify-oracles, then tasks -
        # and nothing is written before the refusal.
        from unittest import mock

        out_path = self.tmp / "regraded.json"
        argv = ["run_bench.py", "--regrade-out", str(out_path),
                "--verify-oracles"]
        with mock.patch.object(run_bench.sys, "argv", argv):
            with self.assertRaises(SystemExit) as cm:
                run_bench.main()
        self.assertIn("--regrade-out requires --regrade",
                      str(cm.exception))
        self.assertFalse(out_path.exists())

        results_path = self.write_results([
            {"task": "demo", "pass": True, "workspace": str(self.ws_ok)},
        ])
        argv = ["run_bench.py", "--regrade", str(results_path),
                "--verify-oracles", "--tasks", "demo"]
        with mock.patch.object(run_bench.sys, "argv", argv):
            with self.assertRaises(SystemExit) as cm:
                run_bench.main()
        self.assertIn("--verify-oracles cannot combine with --regrade",
                      str(cm.exception))

        argv = ["run_bench.py", "--regrade", str(results_path),
                "--regrade-out", str(out_path), "--tasks", "demo"]
        with mock.patch.object(run_bench.sys, "argv", argv):
            with self.assertRaises(SystemExit) as cm:
                run_bench.main()
        self.assertIn("--tasks cannot combine with --regrade",
                      str(cm.exception))
        self.assertFalse(out_path.exists())

    def test_jobs_regrade_refusal_and_precedence(self):
        # --jobs refusal pins (cycle 790 supplement): the
        # jobs+regrade combination guard had no coverage.
        # It fires only for jobs != 1 (explicit --jobs 1 is
        # the sequential default and regrades normally),
        # after the verify-oracles and tasks guards, and
        # argparse type refusals (--jobs 0) precede all
        # combination checks.
        from unittest import mock

        results_path = self.write_results([
            {"task": "demo", "pass": True, "workspace": str(self.ws_ok)},
        ])
        argv = ["run_bench.py", "--regrade", str(results_path),
                "--jobs", "2"]
        with mock.patch.object(run_bench.sys, "argv", argv):
            with self.assertRaises(SystemExit) as cm:
                run_bench.main()
        self.assertIn("--jobs cannot combine with --regrade",
                      str(cm.exception))

        # Explicit --jobs 1 matches the default: regrades.
        argv = ["run_bench.py", "--regrade", str(results_path),
                "--jobs", "1"]
        with mock.patch.object(run_bench.sys, "argv", argv):
            self.assertEqual(run_bench.main(), 0)

        # Precedence: tasks guard fires before jobs guard.
        argv = ["run_bench.py", "--regrade", str(results_path),
                "--jobs", "2", "--tasks", "demo"]
        with mock.patch.object(run_bench.sys, "argv", argv):
            with self.assertRaises(SystemExit) as cm:
                run_bench.main()
        self.assertIn("--tasks cannot combine with --regrade",
                      str(cm.exception))

        # Precedence: verify-oracles guard fires before jobs.
        argv = ["run_bench.py", "--regrade", str(results_path),
                "--jobs", "2", "--verify-oracles"]
        with mock.patch.object(run_bench.sys, "argv", argv):
            with self.assertRaises(SystemExit) as cm:
                run_bench.main()
        self.assertIn("--verify-oracles cannot combine with --regrade",
                      str(cm.exception))

    def test_regrade_missing_file_refused_by_name(self):
        with self.assertRaises(SystemExit) as cm:
            run_bench.regrade_results(self.tmp / "nope.json")
        self.assertIn("nope.json", str(cm.exception))

    def test_regrade_malformed_results_refused(self):
        path = self.tmp / "bad.json"
        path.write_text('{"results": [{"task": 3}]}', encoding="utf-8")
        with self.assertRaises(SystemExit):
            run_bench.regrade_results(path)


class RegradeEdgePinTests(unittest.TestCase):
    """regrade_results edge pins (cycle 725 supplement):
    missing pass reads was=None without refusal, non-bool
    pass refused by name, task key shape refusals, invalid
    UTF-8 and non-object documents refused, non-string or
    file-valued workspace skips (never crashes), missing
    checker skips by name, checker timeout counts as fail,
    skip reasons printed distinctly, elapsed recorded."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="bench-regrade-edge-"))
        self._old_tasks = run_bench.TASKS_DIR
        run_bench.TASKS_DIR = self.tmp / "tasks"
        (run_bench.TASKS_DIR / "demo").mkdir(parents=True)
        (run_bench.TASKS_DIR / "demo" / "check.py").write_text(
            "from pathlib import Path\n"
            "assert Path('a.txt').read_text() == 'fixed\\n'\n",
            encoding="utf-8",
        )
        self.ws = self.tmp / "ws"
        self.ws.mkdir()
        (self.ws / "a.txt").write_text("fixed\n", encoding="utf-8")

    def tearDown(self):
        import shutil

        run_bench.TASKS_DIR = self._old_tasks
        shutil.rmtree(self.tmp, ignore_errors=True)

    def write_raw(self, raw: bytes):
        path = self.tmp / "results.json"
        path.write_bytes(raw)
        return path

    def write_results(self, records):
        return self.write_raw(json.dumps({"results": records}).encode("utf-8"))

    def test_missing_pass_reads_was_none(self):
        import contextlib
        import io

        path = self.write_results([{"task": "demo",
                                    "workspace": str(self.ws)}])
        with contextlib.redirect_stdout(io.StringIO()):
            out = run_bench.regrade_results(path)
        self.assertEqual(out[0]["was"], None)
        self.assertEqual(out[0]["now"], "pass")
        self.assertGreaterEqual(out[0]["seconds"], 0)

    def test_non_bool_pass_and_bad_task_refused(self):
        for rec in ({"task": "demo", "pass": 1},
                    {"task": "demo", "pass": "true"},
                    {"task": "demo", "pass": None},
                    {"task": ""},
                    {"task": 7},
                    {"pass": True},
                    7,
                    "x"):
            path = self.write_results([rec])
            with self.assertRaises(SystemExit, msg=repr(rec)):
                run_bench.regrade_results(path)

    def test_document_shape_refusals(self):
        for raw in (b"\xff\xfe{}", b"[1,2]", b'{"results": {}}',
                    b'{"nope": []}', b"not json"):
            with self.assertRaises(SystemExit, msg=repr(raw)):
                run_bench.regrade_results(self.write_raw(raw))

    def test_workspace_shape_skips_and_reasons(self):
        import contextlib
        import io

        ws_file = self.tmp / "afile"
        ws_file.write_text("x", encoding="utf-8")
        path = self.write_results([
            {"task": "demo", "pass": True, "workspace": 7},
            {"task": "demo", "pass": True, "workspace": ["x"]},
            {"task": "demo", "pass": True, "workspace": str(ws_file)},
            {"task": "demo", "pass": True},
            {"task": "no-such-task", "pass": True, "workspace": str(self.ws)},
        ])
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            out = run_bench.regrade_results(path)
        self.assertEqual([o["now"] for o in out], ["skipped"] * 5)
        self.assertEqual(
            buf.getvalue().count("skipped (no retained workspace)"), 4)
        self.assertIn("no-such-task: skipped (no checker for task)",
                      buf.getvalue())
        # Skipped rows keep was + seconds 0.0 and the raw field.
        self.assertEqual(out[0]["workspace"], 7)
        self.assertEqual(out[0]["seconds"], 0.0)

    def test_checker_timeout_counts_as_fail(self):
        import contextlib
        import io
        import subprocess
        from unittest import mock

        path = self.write_results([
            {"task": "demo", "pass": True, "workspace": str(self.ws)}])

        def boom(*a, **k):
            raise subprocess.TimeoutExpired(cmd="checker", timeout=660)

        with mock.patch.object(run_bench, "run_group", boom):
            with contextlib.redirect_stdout(io.StringIO()):
                out = run_bench.regrade_results(path)
        self.assertEqual(out[0]["now"], "fail")
        self.assertEqual(out[0]["was"], True)


class JobsTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="bench-jobs-"))
        # A stub executable so startup validation passes without
        # a real agent build; run_task is patched out below.
        self.binary = self.tmp / "autobuild-stub"
        self.binary.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        self.binary.chmod(0o755)
        self.out = self.tmp / "out.json"

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def _argv(self, *extra):
        return [
            "run_bench.py", "--binary", str(self.binary),
            "--provider", "mock", "--out", str(self.out),
            "--tasks", "fix-average", "add-slugify", "csv-totals",
            *extra,
        ]

    def test_jobs_rejects_out_of_range(self):
        from unittest import mock

        for bad in ["0", "33", "x", "-1"]:
            argv = self._argv("--jobs", bad)
            with mock.patch.object(run_bench.sys, "argv", argv):
                with self.assertRaises(SystemExit):
                    run_bench.main()

    def test_jobs_with_regrade_refused_by_name(self):
        from unittest import mock

        argv = ["run_bench.py", "--regrade", str(self.tmp / "r.json"),
                "--jobs", "4"]
        with mock.patch.object(run_bench.sys, "argv", argv):
            with self.assertRaises(SystemExit) as cm:
                run_bench.main()
        self.assertIn("--jobs", str(cm.exception))

    def test_jobs_parallel_preserves_order_and_uses_threads(self):
        import threading
        import time
        from unittest import mock

        delays = {"fix-average": 0.30, "add-slugify": 0.20, "csv-totals": 0.10}
        threads = []

        def fake_run_task(tid, args):
            threads.append(threading.current_thread().name)
            time.sleep(delays[tid])
            return {
                "task": tid, "pass": True, "seconds": delays[tid],
                "tool_calls": 1, "prompt_tokens": 1, "completion_tokens": 1,
                "cost_usd": 0.0, "tool_errors": 0, "checker": "",
                "agent_tail": "", "workspace": "",
            }

        start = time.monotonic()
        with mock.patch.object(run_bench, "run_task", fake_run_task):
            with mock.patch.object(run_bench.sys, "argv", self._argv("--jobs", "3")):
                rc = run_bench.main()
        elapsed = time.monotonic() - start
        self.assertEqual(rc, 0)
        data = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(
            [r["task"] for r in data["results"]],
            ["fix-average", "add-slugify", "csv-totals"],
        )
        self.assertEqual(data["passed"], 3)
        self.assertGreater(len(set(threads)), 1)
        self.assertLess(elapsed, 0.55)

    def test_jobs_one_runs_on_calling_thread(self):
        import threading
        from unittest import mock

        threads = []

        def fake_run_task(tid, args):
            threads.append(threading.current_thread().name)
            return {
                "task": tid, "pass": True, "seconds": 0.0,
                "tool_calls": 1, "prompt_tokens": 1, "completion_tokens": 1,
                "cost_usd": 0.0, "tool_errors": 0, "checker": "",
                "agent_tail": "", "workspace": "",
            }

        with mock.patch.object(run_bench, "run_task", fake_run_task):
            with mock.patch.object(run_bench.sys, "argv", self._argv("--jobs", "1")):
                rc = run_bench.main()
        self.assertEqual(rc, 0)
        self.assertEqual(len(set(threads)), 1)

    def test_cohort_write_failure_propagates_oserror(self):
        # Cohort write-failure pin (cycle 802): unlike the
        # regrade-out arm (named SystemExit, cycle 801), the
        # cohort path's incremental write_atomic in record()
        # is unwrapped - an OSError (read-only output dir)
        # propagates raw out of main() rather than as a
        # named refusal. Pinned as current semantics: the
        # failure surfaces as PermissionError after the
        # first task completes, and no output file appears.
        import os
        from unittest import mock

        readonly = self.tmp / "readonly"
        readonly.mkdir()
        os.chmod(readonly, 0o555)
        out_path = readonly / "out.json"

        def fake_run_task(tid, args):
            return {
                "task": tid, "pass": True, "seconds": 0.0,
                "tool_calls": 1, "prompt_tokens": 1,
                "completion_tokens": 1, "cost_usd": 0.0,
                "tool_errors": 0, "checker": "",
                "agent_tail": "", "workspace": "",
            }

        argv = ["run_bench.py", "--binary", str(self.binary),
                "--provider", "mock", "--out", str(out_path),
                "--tasks", "fix-average"]
        try:
            with mock.patch.object(run_bench, "run_task", fake_run_task):
                with mock.patch.object(run_bench.sys, "argv", argv):
                    with self.assertRaises(PermissionError):
                        run_bench.main()
        finally:
            os.chmod(readonly, 0o755)
        self.assertFalse(out_path.exists())

    def test_final_summary_write_failure_propagates(self):
        # Final-write failure pin (cycle 812): the closing
        # write_atomic(summary) after the cohort loop is
        # unwrapped in both runners - a failure there
        # propagates raw, but every record was already
        # persisted incrementally by record(). Pinned for
        # the local runner: writes succeed per record and
        # fail on the final summary write; the output file
        # still holds all three completed records.
        from unittest import mock

        def fake_run_task(tid, args):
            return {
                "task": tid, "pass": True, "seconds": 0.0,
                "tool_calls": 1, "prompt_tokens": 1,
                "completion_tokens": 1, "cost_usd": 0.0,
                "tool_errors": 0, "checker": "",
                "agent_tail": "", "workspace": "",
            }

        real_write = run_bench.write_atomic
        calls = []

        def flaky_write(path, text):
            calls.append(path.name)
            if len(calls) == 4:  # 3 record writes + final summary
                raise OSError("final write boom")
            return real_write(path, text)

        with mock.patch.object(run_bench, "run_task", fake_run_task):
            with mock.patch.object(run_bench, "write_atomic", flaky_write):
                with mock.patch.object(run_bench.sys, "argv", self._argv()):
                    with self.assertRaises(OSError) as cm:
                        run_bench.main()
        self.assertIn("final write boom", str(cm.exception))
        self.assertEqual(len(calls), 4)
        data = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual([r["task"] for r in data["results"]],
                         ["fix-average", "add-slugify", "csv-totals"])

    def test_sequential_exception_isolation_and_interrupt(self):
        # Sequential isolation pins (cycle 797): run_one
        # catches Exception per task (runner-exception
        # record with redacted, truncated checker text,
        # cohort continues) while KeyboardInterrupt
        # propagates after completed records persist -
        # the sequential counterparts of the cycle-793
        # official-runner and cycle-796 parallel pins.
        import contextlib
        import io
        from unittest import mock

        def ok_rec(tid):
            return {
                "task": tid, "pass": True, "seconds": 0.0,
                "tool_calls": 1, "prompt_tokens": 1,
                "completion_tokens": 1, "cost_usd": 0.0,
                "tool_errors": 0, "checker": "",
                "agent_tail": "", "workspace": "",
            }

        def fake_exc(tid, args):
            if tid == "add-slugify":
                raise RuntimeError("boom test-key " + "y" * 2000)
            return ok_rec(tid)

        argv = self._argv()
        with mock.patch.object(run_bench, "run_task", fake_exc):
            with mock.patch.dict(run_bench.os.environ,
                                 {"AUTOBUILD_API_KEY": "test-key"}):
                with mock.patch.object(run_bench.sys, "argv", argv):
                    with contextlib.redirect_stdout(io.StringIO()):
                        rc = run_bench.main()
        self.assertEqual(rc, 0)
        data = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual([r["task"] for r in data["results"]],
                         ["fix-average", "add-slugify", "csv-totals"])
        bad = data["results"][1]
        self.assertFalse(bad["pass"])
        # Tail is exactly the last 1500 chars (all filler):
        # the "runner exception:" prefix was truncated away.
        self.assertEqual(bad["checker"], "y" * 1500)
        self.assertNotIn("test-key", bad["checker"])

        # Short exception: redaction (not truncation) is
        # what keeps the key out of the checker field.
        def fake_short(tid, args):
            if tid == "add-slugify":
                raise RuntimeError("short test-key leak")
            return ok_rec(tid)

        with mock.patch.object(run_bench, "run_task", fake_short):
            with mock.patch.dict(run_bench.os.environ,
                                 {"AUTOBUILD_API_KEY": "test-key"}):
                with mock.patch.object(run_bench.sys, "argv", argv):
                    with contextlib.redirect_stdout(io.StringIO()):
                        rc = run_bench.main()
        self.assertEqual(rc, 0)
        data = json.loads(self.out.read_text(encoding="utf-8"))
        bad = data["results"][1]
        self.assertEqual(
            bad["checker"], "runner exception: RuntimeError: short *** leak")

        def fake_ki(tid, args):
            if tid == "add-slugify":
                raise KeyboardInterrupt
            return ok_rec(tid)

        with mock.patch.object(run_bench, "run_task", fake_ki):
            with mock.patch.object(run_bench.sys, "argv", argv):
                with contextlib.redirect_stdout(io.StringIO()):
                    with self.assertRaises(KeyboardInterrupt):
                        run_bench.main()
        data = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual([r["task"] for r in data["results"]],
                         ["fix-average"])

    def test_runner_exception_record_shape_and_summary(self):
        # Runner-exception record shape pins (cycle 798):
        # the synthetic failure record is exact (zeroed
        # metrics, agent_exit None, runner-exception checker
        # text) and flows through build_summary with the
        # usual rounding (pass_rate 3dp, means 1dp).
        import contextlib
        import io
        from unittest import mock

        def fake_run_task(tid, args):
            if tid == "add-slugify":
                raise FileNotFoundError("missing binary")
            return {
                "task": tid, "pass": True, "seconds": 0.0,
                "tool_calls": 1, "prompt_tokens": 1,
                "completion_tokens": 1, "cost_usd": 0.0,
                "tool_errors": 0, "checker": "",
                "agent_tail": "", "workspace": "",
            }

        with mock.patch.object(run_bench, "run_task", fake_run_task):
            with mock.patch.object(run_bench.sys, "argv", self._argv()):
                with contextlib.redirect_stdout(io.StringIO()):
                    rc = run_bench.main()
        self.assertEqual(rc, 0)
        data = json.loads(self.out.read_text(encoding="utf-8"))
        bad = data["results"][1]
        self.assertEqual(bad, {
            "task": "add-slugify",
            "pass": False,
            "seconds": 0.0,
            "tool_calls": 0,
            "prompt_tokens": 0,
            "completion_tokens": 0,
            "cost_usd": 0.0,
            "tool_errors": 0,
            "agent_exit": None,
            "checker": "runner exception: FileNotFoundError: missing binary",
            "agent_tail": "",
            "workspace": "",
        })
        self.assertEqual(data["passed"], 2)
        self.assertEqual(data["total"], 3)
        self.assertEqual(data["pass_rate"], 0.667)
        self.assertEqual(data["mean_seconds"], 0.0)
        self.assertEqual(data["mean_tool_calls"], 0.7)
        self.assertEqual(data["total_tokens"], 4)
        self.assertEqual(data["total_tool_errors"], 0)
        self.assertEqual(data["reasoning_dropped_runs"], 0)
        self.assertEqual(data["total_cost_usd"], 0.0)

    def test_empty_cohort_and_mean_rounding(self):
        # Empty-cohort + mean-rounding pins (cycle 799):
        # build_summary over zero results yields int zeros
        # (pass_rate 0, mean_seconds 0 - not 0.0) and the
        # pass@1 line renders 0/0 with a degenerate 0%-0%
        # interval; mean_seconds rounds half-even at 1dp
        # on a mixed cohort (0.75 -> 0.8).
        import contextlib
        import io
        from unittest import mock

        empty_tasks = self.tmp / "no-tasks"
        empty_tasks.mkdir()
        argv = ["run_bench.py", "--binary", str(self.binary),
                "--provider", "mock", "--out", str(self.out)]
        with mock.patch.object(run_bench, "TASKS_DIR", empty_tasks):
            with mock.patch.object(run_bench.sys, "argv", argv):
                buf = io.StringIO()
                with contextlib.redirect_stdout(buf):
                    rc = run_bench.main()
        self.assertEqual(rc, 0)
        data = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(data["passed"], 0)
        self.assertEqual(data["total"], 0)
        self.assertEqual(data["pass_rate"], 0)
        self.assertEqual(data["mean_seconds"], 0)
        self.assertEqual(data["mean_tool_calls"], 0)
        self.assertEqual(data["results"], [])
        self.assertIn("pass@1 0/0 (0%; 95% Wilson CI 0%-0%)", buf.getvalue())

        def fake_run_task(tid, args):
            return {
                "task": tid, "pass": True,
                "seconds": 2.25 if tid == "fix-average" else 0.0,
                "tool_calls": 1, "prompt_tokens": 1,
                "completion_tokens": 1, "cost_usd": 0.0,
                "tool_errors": 0, "checker": "",
                "agent_tail": "", "workspace": "",
            }

        with mock.patch.object(run_bench, "run_task", fake_run_task):
            with mock.patch.object(run_bench.sys, "argv", self._argv()):
                with contextlib.redirect_stdout(io.StringIO()):
                    rc = run_bench.main()
        self.assertEqual(rc, 0)
        data = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(data["mean_seconds"], 0.8)  # round(0.75, 1) half-even
        self.assertEqual(data["pass_rate"], 1.0)

    def test_jobs_parallel_keyboard_interrupt_persists_completed(self):
        # Parallel interrupt pin (cycle 796): with --jobs 2,
        # a KeyboardInterrupt surfacing from a worker takes
        # the shutdown(wait=False, cancel_futures=True) path
        # and re-raises; the already-recorded fast task
        # stays persisted (incremental write_atomic in
        # record()) and the queued third task never starts.
        import time
        from unittest import mock

        seen = []

        def fake_run_task(tid, args):
            seen.append(tid)
            if tid == "fix-average":
                time.sleep(0.05)
            elif tid == "add-slugify":
                time.sleep(0.3)
                raise KeyboardInterrupt
            else:  # csv-totals: still running when interrupted
                time.sleep(1.0)
            return {
                "task": tid, "pass": True, "seconds": 0.0,
                "tool_calls": 1, "prompt_tokens": 1,
                "completion_tokens": 1, "cost_usd": 0.0,
                "tool_errors": 0, "checker": "",
                "agent_tail": "", "workspace": "",
            }

        with mock.patch.object(run_bench, "run_task", fake_run_task):
            with mock.patch.object(run_bench.sys, "argv",
                                   self._argv("--jobs", "2")):
                with self.assertRaises(KeyboardInterrupt):
                    run_bench.main()
        data = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual([r["task"] for r in data["results"]],
                         ["fix-average"])
        self.assertEqual(data["passed"], 1)
        # csv-totals never completed, so it was never recorded.
        self.assertEqual(len(data["results"]), 1)

    def test_summary_counts_reasoning_dropped_runs(self):
        # Degraded-run visibility in the local headline
        # (cycle 596): the summary counts dropped runs and
        # the pass@1 line names them when > 0.
        import contextlib
        import io
        from unittest import mock

        def fake_run_task(tid, args):
            return {
                "task": tid, "pass": True, "seconds": 0.0,
                "tool_calls": 1, "prompt_tokens": 1, "completion_tokens": 1,
                "cost_usd": 0.0, "tool_errors": 0,
                "reasoning_dropped": tid == "add-slugify",
                "checker": "", "agent_tail": "", "workspace": "",
            }

        buf = io.StringIO()
        with mock.patch.object(run_bench, "run_task", fake_run_task):
            with mock.patch.object(run_bench.sys, "argv", self._argv()):
                with contextlib.redirect_stdout(buf):
                    rc = run_bench.main()
        self.assertEqual(rc, 0)
        self.assertIn("reasoning dropped in 1 run(s)", buf.getvalue())
        data = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(data["reasoning_dropped_runs"], 1)


class PerfParseTests(unittest.TestCase):
    def test_reasoning_captured_after_cached_segment(self):
        # Current rendered format puts "cached N" between
        # cost and "reasoning N"; the regex must allow it
        # (cycle 593: capture silently read 0 before).
        out = ("noise\nperf 123ms · tools 4 · provider http · "
               "tok 100+50 $0.0000 cached 20 reasoning 7\n")
        m = run_bench.parse_perf(out)
        self.assertEqual(m["reasoning_tokens"], 7)
        self.assertEqual(m["prompt_tokens"], 100)
        self.assertEqual(m["completion_tokens"], 50)
        self.assertEqual(m["tool_calls"], 4)

    def test_reasoning_dropped_suffix_tolerated(self):
        out = ("perf 123ms · tools 4 · provider http · "
               "tok 100+50 $0.0000 cached 20 reasoning 7 · reasoning=dropped\n")
        m = run_bench.parse_perf(out)
        self.assertEqual(m["reasoning_tokens"], 7)

    def test_legacy_format_without_cached_still_parses(self):
        out = ("perf 123ms · tools 4 · provider http · "
               "tok 100+50 $0.0000 reasoning 7\n")
        self.assertEqual(run_bench.parse_perf(out)["reasoning_tokens"], 7)

    def test_no_reasoning_segment_is_zero(self):
        out = ("perf 123ms · tools 4 · provider http · "
               "tok 100+50 $0.0000 cached 20\n")
        self.assertEqual(run_bench.parse_perf(out)["reasoning_tokens"], 0)

    def test_reasoning_dropped_captured(self):
        # Degraded-run visibility in bench records (cycle
        # 594): the perf-line drop suffix captures as a
        # boolean; unsuffixed lines read False.
        out = ("perf 123ms · tools 4 · provider http · "
               "tok 100+50 $0.0000 cached 20 reasoning 7 · reasoning=dropped\n")
        self.assertTrue(run_bench.parse_perf(out)["reasoning_dropped"])
        out = ("perf 123ms · tools 4 · provider http · "
               "tok 100+50 $0.0000 cached 20 reasoning 7\n")
        self.assertFalse(run_bench.parse_perf(out)["reasoning_dropped"])

    def test_perf_parsers_agree_on_generated_and_mutated_lines(self):
        # Perf-line mutation net (cycle 626): lines generated
        # from the exact Rust render format (session.rs
        # render_turn_to) must parse to the exact parts, and
        # mutated variants must never crash either parser
        # (run_bench.parse_perf / run_official.perf_metrics
        # carry duplicated regexes) nor make them disagree.
        import random

        rng = random.Random(626626)

        def render(ms, tools, provider, prompt, completion, cost,
                   cached, reasoning, dropped):
            s = (f"perf {ms}ms · tools {tools} · provider {provider} · "
                 f"tok {prompt}+{completion} ${cost:.4f} cached {cached}")
            if reasoning > 0:
                s += f" reasoning {reasoning}"
            if dropped:
                s += " · reasoning=dropped"
            return s

        def gen_parts():
            return dict(
                ms=rng.randrange(0, 10_000_000),
                tools=rng.randrange(0, 1000),
                provider=rng.choice(["http", "mock"]),
                prompt=rng.randrange(0, 10_000_000),
                completion=rng.randrange(0, 1_000_000),
                cost=rng.randrange(0, 10_000_000) / 10000.0,
                cached=rng.randrange(0, 1_000_000),
                reasoning=rng.choice([0, 0, rng.randrange(1, 100_000)]),
                dropped=rng.random() < 0.3,
            )

        shared = ("tool_calls", "prompt_tokens", "completion_tokens",
                  "reasoning_tokens", "reasoning_dropped", "cost_usd")
        for _ in range(400):
            p = gen_parts()
            line = render(**p)
            if rng.random() < 0.3:
                line = f"\x1b[90m{line}\x1b[0m"
            decoy = render(1, 1, "http", 1, 1, 0.0, 0, 0, False)
            out = f"{decoy}\nnoise\n{line}\n"
            m = run_bench.parse_perf(out)
            self.assertEqual(m["tool_calls"], p["tools"])
            self.assertEqual(m["prompt_tokens"], p["prompt"])
            self.assertEqual(m["completion_tokens"], p["completion"])
            self.assertEqual(m["cost_usd"], round(float(f"{p['cost']:.4f}"), 6))
            self.assertEqual(m["reasoning_tokens"], p["reasoning"])
            self.assertEqual(m["reasoning_dropped"], p["dropped"])
            o = run_official.perf_metrics(out)
            for k in shared:
                self.assertEqual(o[k], m[k], f"parsers disagree on {k}: {out!r}")

        pool = "0123456789.droppedreasoningperfcachedtok$+· \x1b"
        for _ in range(3000):
            p = gen_parts()
            text = render(**p)
            chars = list(text)
            for _ in range(rng.randrange(1, 4)):
                if not chars:
                    break
                op = rng.random()
                pos = rng.randrange(len(chars))
                if op < 0.4:
                    chars[pos] = rng.choice(pool)
                elif op < 0.7:
                    chars.insert(pos, rng.choice(pool))
                else:
                    del chars[pos]
            mutated = "".join(chars)
            m = run_bench.parse_perf(mutated)
            o = run_official.perf_metrics(mutated)
            for k in shared:
                self.assertEqual(o[k], m[k],
                                 f"parsers disagree on {k}: {mutated!r}")


class RedactStripControlTests(unittest.TestCase):
    """redact()/strip_controls() net (cycle 709): the bench
    runners print agent-controlled checker output to the
    operator console and store redacted tails in records.
    redact() (duplicated verbatim in run_bench/run_official)
    must replace every occurrence of the env API key with
    *** and pass text through untouched when the key is
    unset/empty; strip_controls() must drop every Cc char
    except newline/tab (CWE-150 console-injection guard)
    while keeping all other categories incl. Cf bidi."""

    def test_strip_controls_cc_sweep_and_oracle(self):
        import random
        import unicodedata

        def oracle(text):
            return "".join(
                c for c in text
                if c in "\n\t" or unicodedata.category(c) != "Cc")

        sc = run_bench.strip_controls
        # Every Cc codepoint: dropped except \n and \t.
        cc_cps = [cp for cp in range(0x110000)
                  if unicodedata.category(chr(cp)) == "Cc"]
        self.assertTrue(cc_cps)
        for cp in cc_cps:
            ch = chr(cp)
            got = sc(f"a{ch}b")
            want = f"a{ch}b" if ch in "\n\t" else "ab"
            self.assertEqual(got, want, f"U+{cp:04X}")
        # Non-Cc categories pass through untouched (incl. Cf
        # bidi controls - strip_controls is not a bidi guard;
        # that refusal lives in record intake).
        for sample in ["héllo", "𝄞 astral", "embed\u2066x",
                       "line\u2028sep", "zwsp\u200bb", "emoji 🎉"]:
            self.assertEqual(sc(sample), sample, repr(sample))
        self.assertEqual(sc(""), "")
        self.assertEqual(sc("\x1b[31mred\x1b[0m"), "[31mred[0m")
        # Randomized oracle agreement + idempotence.
        rng = random.Random(709709)
        pool = ([chr(cp) for cp in range(0x20)]
                + [chr(cp) for cp in range(0x7f, 0xa0)]
                + list("ab \n\té") + ["𝄞", "\u202e", "\u2066", "🎉"])
        for _ in range(800):
            text = "".join(rng.choice(pool) for _ in range(rng.randrange(0, 30)))
            self.assertEqual(sc(text), oracle(text), repr(text))
            self.assertEqual(sc(sc(text)), sc(text), "idempotent")

    def test_redact_key_semantics_and_module_agreement(self):
        import os
        import random
        from unittest import mock

        def both(text):
            return (run_bench.redact(text), run_official.redact(text))

        # Unset and empty key: passthrough in both modules.
        with mock.patch.dict(os.environ, {}, clear=True):
            for text in ["anything", "", "sk-fake-looking-123"]:
                a, b = both(text)
                self.assertEqual(a, text)
                self.assertEqual(b, text)
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": ""}):
            a, b = both("anything")
            self.assertEqual((a, b), ("anything", "anything"))
        # Present key: every occurrence replaced, both modules.
        key = "s3cr3t-value"
        cases = {
            f"pre {key} post": "pre *** post",
            f"{key}{key}": "******",
            key: "***",
            "no key here": "no key here",
            "": "",
            f"{key[:4]}partial": f"{key[:4]}partial",
        }
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": key}):
            for text, want in cases.items():
                a, b = both(text)
                self.assertEqual(a, want, repr(text))
                self.assertEqual(b, want, repr(text))
        # Overlapping occurrences: str.replace is
        # left-to-right non-overlapping - pin the semantics.
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": "aa"}):
            a, b = both("aaaaa")
            self.assertEqual(a, "******a")
            self.assertEqual(b, "******a")
            self.assertEqual(run_bench.redact("aaa"), "***a")
        # Regex metacharacters in the key are literal.
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": "a.b*c"}):
            self.assertEqual(run_bench.redact("xa.b*cya.bxc"), "x***ya.bxc")
            self.assertEqual(run_official.redact("xa.b*cya.bxc"), "x***ya.bxc")
        # Unicode key.
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": "këy🎉"}):
            self.assertEqual(run_bench.redact("a këy🎉 b"), "a *** b")
        # Randomized agreement between the duplicated copies.
        rng = random.Random(709710)
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": "K3Y"}):
            alphabet = list("ab K3Yxyz")
            for _ in range(500):
                text = "".join(rng.choice(alphabet) for _ in range(rng.randrange(0, 40)))
                self.assertEqual(run_bench.redact(text),
                                 run_official.redact(text), repr(text))
                self.assertNotIn("K3Y", run_bench.redact(text))


class WriteAtomicAgreementTests(unittest.TestCase):
    """write_atomic agreement/behavior net (cycle 717): five
    verbatim copies (run_bench, run_official, compare,
    merge_official, record_dogfood) implement temp+fsync+
    rename so an interrupted write never truncates the
    source-of-truth JSON/markdown. Pin per copy: exact
    round-trip (incl. unicode), overwrite replaces, no .tmp
    residue on success, failure to open the temp propagates
    with the original target byte-identical, missing parent
    propagates, and fsync happens before the rename with
    the expected (tmp, path) replace pair."""

    def modules(self):
        import importlib.util
        from pathlib import Path as _P

        mods = []
        for name in ("run_bench", "run_official", "compare",
                     "merge_official", "record_dogfood"):
            spec = importlib.util.spec_from_file_location(
                name, _P(__file__).with_name(name + ".py"))
            mod = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(mod)
            mods.append((name, mod))
        return mods

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="write-atomic-"))

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_roundtrip_overwrite_and_no_residue(self):
        for name, mod in self.modules():
            target = self.tmp / f"{name}.out"
            mod.write_atomic(target, "héllo 𝄞\nsecond line\n")
            self.assertEqual(
                target.read_text(encoding="utf-8"),
                "héllo 𝄞\nsecond line\n", name)
            self.assertFalse(
                (self.tmp / f"{name}.out.tmp").exists(), name)
            mod.write_atomic(target, "replaced")
            self.assertEqual(target.read_text(encoding="utf-8"), "replaced", name)
            mod.write_atomic(target, "")
            self.assertEqual(target.read_text(encoding="utf-8"), "", name)

    def test_temp_open_failure_preserves_original(self):
        for name, mod in self.modules():
            target = self.tmp / f"{name}-keep.out"
            target.write_text("original\n", encoding="utf-8")
            tmp_blocker = self.tmp / f"{name}-keep.out.tmp"
            tmp_blocker.mkdir()
            with self.assertRaises(OSError, msg=name):
                mod.write_atomic(target, "new content")
            self.assertEqual(
                target.read_text(encoding="utf-8"), "original\n", name)

    def test_missing_parent_propagates(self):
        for name, mod in self.modules():
            target = self.tmp / "no-such-dir" / "x.out"
            with self.assertRaises(OSError, msg=name):
                mod.write_atomic(target, "data")
            self.assertFalse(target.exists(), name)

    def test_fsync_before_replace_pairing(self):
        import os
        from unittest import mock

        for name, mod in self.modules():
            target = self.tmp / f"{name}-sync.out"
            tmp = self.tmp / f"{name}-sync.out.tmp"
            order = []
            real_fsync = os.fsync
            real_replace = os.replace

            def fsync_spy(fd, _real=real_fsync, _order=order):
                _order.append("fsync")
                return _real(fd)

            def replace_spy(a, b, _real=real_replace, _order=order):
                _order.append(("replace", str(a), str(b)))
                return _real(a, b)

            with mock.patch.object(os, "fsync", fsync_spy), \
                 mock.patch.object(os, "replace", replace_spy):
                mod.write_atomic(target, "payload")
            self.assertEqual(order[0], "fsync", name)
            self.assertEqual(
                order[1], ("replace", str(tmp), str(target)), name)
            self.assertEqual(target.read_text(encoding="utf-8"), "payload", name)


class RunBenchMainRefusalTests(unittest.TestCase):
    """run_bench.main() refusal pins (cycle 721): argparse
    positive-int validators, unknown/traversal/duplicate task
    ids, incomplete and effectively-empty task files, binary
    executability, provider/endpoint/model guards (mirroring
    the agent binary's own guards), output-path directory
    refusal, and strict-mode exit semantics on a stub-binary
    smoke run. Refusals must name the cause and happen
    before any agent run."""

    def setUp(self):
        import tempfile

        self._old_tasks = run_bench.TASKS_DIR
        self.tmp = Path(tempfile.mkdtemp(prefix="runbench-main-"))
        run_bench.TASKS_DIR = self.tmp
        self.stub = self.tmp / "stub-agent"
        self.stub.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        self.stub.chmod(0o755)
        self.make_task("good")

    def tearDown(self):
        import shutil

        run_bench.TASKS_DIR = self._old_tasks
        shutil.rmtree(self.tmp, ignore_errors=True)

    def make_task(self, name, prompt="do the thing\n",
                  check="import sys; sys.exit(1)\n"):
        d = self.tmp / name
        d.mkdir(parents=True, exist_ok=True)
        if prompt is not None:
            (d / "prompt.txt").write_text(prompt, encoding="utf-8")
        if check is not None:
            (d / "check.py").write_text(check, encoding="utf-8")
        return d

    def main_argv(self, *extra):
        return ["run_bench.py", *extra]

    def assertMainRefused(self, needle, argv):
        from unittest import mock

        with mock.patch.object(sys, "argv", self.main_argv(*argv)):
            with self.assertRaises(SystemExit) as cm:
                run_bench.main()
        self.assertIn(needle, str(cm.exception))

    def test_verify_oracles_loop_order_and_preflight(self):
        # --verify-oracles cohort wiring pins (cycle 800):
        # main() runs verify_oracle per selected task in
        # order, prints "oracle {tid} OK" per pass, and a
        # refusal aborts before any agent run (run_task
        # untouched). verify_oracle itself is pinned at
        # cycle 740; this pins the main() loop wiring.
        import contextlib
        import io
        from unittest import mock

        self.make_task("badcheck")
        calls = []
        run_calls = []

        def fake_verify(tid, task_dir):
            calls.append(tid)
            if tid == "badcheck":
                raise SystemExit(f"oracle {tid} refused: negative control")

        def fake_run_task(tid, args):
            run_calls.append(tid)
            return {
                "task": tid, "pass": True, "seconds": 0.0,
                "tool_calls": 1, "prompt_tokens": 1,
                "completion_tokens": 1, "cost_usd": 0.0,
                "tool_errors": 0, "checker": "",
                "agent_tail": "", "workspace": "",
            }

        argv = ["run_bench.py", "--tasks", "good", "badcheck",
                "--verify-oracles", "--binary", str(self.stub),
                "--provider", "mock", "--out", str(self.tmp / "o.json")]
        with mock.patch.object(run_bench, "verify_oracle", fake_verify):
            with mock.patch.object(run_bench, "run_task", fake_run_task):
                with mock.patch.object(sys, "argv", argv):
                    with self.assertRaises(SystemExit) as cm:
                        run_bench.main()
        self.assertIn("negative control", str(cm.exception))
        self.assertEqual(calls, ["good", "badcheck"])
        self.assertEqual(run_calls, [])

        def fake_verify_ok(tid, task_dir):
            calls.append(tid)

        calls.clear()
        buf = io.StringIO()
        with mock.patch.object(run_bench, "verify_oracle", fake_verify_ok):
            with mock.patch.object(run_bench, "run_task", fake_run_task):
                with mock.patch.object(sys, "argv", argv):
                    with contextlib.redirect_stdout(buf):
                        rc = run_bench.main()
        self.assertEqual(rc, 0)
        self.assertEqual(calls, ["good", "badcheck"])
        out_text = buf.getvalue()
        self.assertLess(out_text.index("oracle good OK"),
                        out_text.index("oracle badcheck OK"))
        self.assertEqual(run_calls, ["good", "badcheck"])

    def test_argparse_positive_int_refusals(self):
        for flag in ("--timeout", "--max-turns"):
            for bad in ("0", "-3", "abc", "5.0", ""):
                with mock.patch.object(
                        sys, "argv", self.main_argv(flag, bad,
                                                    "--tasks", "good")):
                    with self.assertRaises(SystemExit) as cm:
                        run_bench.main()
                self.assertEqual(cm.exception.code, 2, (flag, bad))
        with mock.patch.object(
                sys, "argv", self.main_argv("--bogus-flag")):
            with self.assertRaises(SystemExit) as cm:
                run_bench.main()
        self.assertEqual(cm.exception.code, 2)

    def test_unknown_traversal_and_duplicate_task_ids(self):
        for bad in ("missing", "..", ".", "a/b", "", "../good"):
            self.assertMainRefused(
                "unknown task id(s)",
                ("--tasks", bad))
        self.assertMainRefused(
            "duplicate task id(s)",
            ("--tasks", "good", "good"))

    def test_incomplete_and_empty_task_files(self):
        self.make_task("noprompt", prompt=None)
        self.assertMainRefused(
            "task file(s) missing",
            ("--tasks", "noprompt"))
        self.make_task("nocheck", check=None)
        self.assertMainRefused(
            "task file(s) missing",
            ("--tasks", "nocheck"))
        self.make_task("emptyprompt", prompt="  \n\n")
        self.assertMainRefused(
            "task file(s) empty",
            ("--tasks", "emptyprompt"))
        self.make_task("emptycheck", check='"""only a docstring"""\n')
        self.assertMainRefused(
            "task file(s) empty",
            ("--tasks", "emptycheck"))

    def test_binary_and_provider_refusals(self):
        self.assertMainRefused(
            "agent binary not executable",
            ("--tasks", "good", "--binary", str(self.tmp / "nope")))
        self.assertMainRefused(
            "agent binary not executable",
            ("--tasks", "good", "--binary", str(self.tmp)))  # dir
        self.assertMainRefused(
            "unknown provider",
            ("--tasks", "good", "--binary", str(self.stub),
             "--provider", "bogus"))
        # Case/whitespace-normalized provider names pass the
        # provider gate: " HTTP " reaches the later out-dir
        # refusal instead of the provider refusal.
        outdir = self.tmp / "outdir2"
        outdir.mkdir()
        self.assertMainRefused(
            "output path is a directory",
            ("--tasks", "good", "--binary", str(self.stub),
             "--provider", " HTTP ", "--endpoint", "http://host",
             "--out", str(outdir)))

    def test_endpoint_and_model_guards(self):
        base = ("--tasks", "good", "--binary", str(self.stub),
                "--provider", "http")
        self.assertMainRefused(
            "empty endpoint", (*base, "--endpoint", ""))
        self.assertMainRefused(
            "empty endpoint", (*base, "--endpoint", "   "))
        for bad_ep in ("ftp://host/x", "http://", "http:///path",
                       "http://host:99999", "http://host:abc",
                       "http://ho st/", "http://host/x\ty",
                       "example.com/api"):
            self.assertMainRefused(
                "malformed endpoint", (*base, "--endpoint", bad_ep))
        # Well-formed endpoints pass the guard (next refusal
        # would be model-related or a run; give a valid model
        # and an output dir to stop deterministically at the
        # out-path check instead).
        outdir = self.tmp / "outdir"
        outdir.mkdir()
        for good_ep in ("http://host", "https://user@host:8080/p?q=1",
                        "http://[::1]:8080", "http://127.0.0.1:65535"):
            self.assertMainRefused(
                "output path is a directory",
                (*base, "--endpoint", good_ep, "--out", str(outdir)))
        # Model guards (valid endpoint, out dir stops later
        # stages only after model checks pass - model first).
        self.assertMainRefused(
            "empty model",
            (*base, "--endpoint", "http://host", "--model", ""))
        for bad_model in ("a b", "a\tb", "mod el/x"):
            self.assertMainRefused(
                "malformed model",
                (*base, "--endpoint", "http://host",
                 "--model", bad_model))
        # Mock provider skips endpoint/model guards entirely:
        # empty endpoint reaches the out-dir refusal.
        self.assertMainRefused(
            "output path is a directory",
            ("--tasks", "good", "--binary", str(self.stub),
             "--provider", "mock", "--endpoint", "", "--model", "",
             "--out", str(outdir)))

    def test_out_path_is_directory_refused(self):
        self.assertMainRefused(
            "output path is a directory",
            ("--tasks", "good", "--binary", str(self.stub),
             "--provider", "mock", "--out", str(self.tmp)))

    def test_stub_run_summary_and_strict_exit(self):
        import contextlib
        import io

        from unittest import mock

        out_path = self.tmp / "summary.json"
        argv = ["--tasks", "good", "--binary", str(self.stub),
                "--provider", "mock", "--out", str(out_path)]
        with mock.patch.object(sys, "argv", self.main_argv(*argv)):
            with contextlib.redirect_stdout(io.StringIO()):
                rc = run_bench.main()
        self.assertEqual(rc, 0)  # failures recorded, exit 0 w/o strict
        summary = json.loads(out_path.read_text(encoding="utf-8"))
        self.assertEqual(summary["passed"], 0)
        self.assertEqual(summary["total"], 1)
        self.assertEqual(summary["results"][0]["task"], "good")
        self.assertFalse(summary["results"][0]["pass"])
        with mock.patch.object(sys, "argv",
                               self.main_argv(*argv, "--strict")):
            with contextlib.redirect_stdout(io.StringIO()):
                rc = run_bench.main()
        self.assertEqual(rc, 1)


class RunGroupAgreementTests(unittest.TestCase):
    """run_group/_readback agreement net (cycle 731): both
    runners carry verbatim copies (own session, SIGKILL the
    process group on timeout, re-raise TimeoutExpired with
    captured output; env scrub unless pass_key; temp-file
    capture with 4MiB head/tail _readback truncation). Pin
    per copy: rc passthrough, stdout-then-stderr combine
    order, env scrub vs pass_key inheritance, explicit-env
    and cwd honoring, timeout carrying partial output with
    grandchildren actually killed, and _readback boundary
    behavior (verbatim at cap, marker with exact skipped
    count over it, invalid UTF-8 replaced)."""

    def modules(self):
        import importlib.util
        from pathlib import Path as _P

        mods = []
        for name in ("run_bench", "run_official"):
            spec = importlib.util.spec_from_file_location(
                name, _P(__file__).with_name(name + ".py"))
            mod = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(mod)
            mods.append((name, mod))
        return mods

    def test_rc_and_combined_output_order(self):
        for name, mod in self.modules():
            rc, out = mod.run_group(
                ["sh", "-c", "echo OUT; echo ERR >&2; exit 3"],
                timeout=30)
            self.assertEqual(rc, 3, name)
            self.assertEqual(out, "OUT\nERR\n", name)

    def test_env_scrub_unless_pass_key(self):
        from unittest import mock

        probe = [sys.executable, "-c",
                 "import os; print(os.environ.get('AUTOBUILD_API_KEY','-'));"
                 " print(os.environ.get('AB_PROBE','-'))"]
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": "sek",
                                          "AB_PROBE": "yes"}):
            for name, mod in self.modules():
                rc, out = mod.run_group(probe, timeout=30)
                self.assertEqual(rc, 0, name)
                self.assertEqual(out, "-\nyes\n", name)
                rc, out = mod.run_group(probe, timeout=30, pass_key=True)
                self.assertEqual(out, "sek\nyes\n", name)
                # Explicit empty env: neither var present.
                rc, out = mod.run_group(probe, timeout=30, env={})
                self.assertEqual(out, "-\n-\n", name)

    def test_cwd_honored(self):
        import tempfile

        cwd = Path(tempfile.mkdtemp(prefix="rungroup-cwd-"))
        (cwd / "marker.txt").write_text("x", encoding="utf-8")
        try:
            for name, mod in self.modules():
                rc, out = mod.run_group(
                    ["sh", "-c", "test -f marker.txt && echo yes || echo no"],
                    timeout=30, cwd=cwd)
                self.assertEqual(rc, 0, name)
                self.assertEqual(out, "yes\n", name)
        finally:
            import shutil

            shutil.rmtree(cwd, ignore_errors=True)

    def test_timeout_kills_group_and_carries_output(self):
        import tempfile
        import time

        marker_dir = Path(tempfile.mkdtemp(prefix="rungroup-to-"))
        marker = marker_dir / "grandchild-touched"
        cmd = ["sh", "-c",
               f"(sleep 1; touch {marker}) & echo early; sleep 10"]
        try:
            for name, mod in self.modules():
                with self.assertRaises(subprocess.TimeoutExpired) as cm:
                    mod.run_group(cmd, timeout=1)
                self.assertIn("early", cm.exception.output or "", name)
                self.assertEqual(cm.exception.timeout, 1, name)
            time.sleep(1.5)
            self.assertFalse(marker.exists(),
                             "grandchild survived the group kill")
        finally:
            import shutil

            shutil.rmtree(marker_dir, ignore_errors=True)

    def test_readback_boundaries(self):
        import tempfile

        for name, mod in self.modules():
            head_cap = mod.MAX_CAPTURE_HEAD
            tail_cap = mod.MAX_CAPTURE_TAIL
            total = head_cap + tail_cap
            with tempfile.TemporaryFile() as f:
                f.write(b"x" * total)
                f.seek(0)
                got = mod._readback(f)
            self.assertEqual(got, "x" * total, name)  # at cap: verbatim
            with tempfile.TemporaryFile() as f:
                f.write(b"a" * head_cap + b"MID" + b"b" * tail_cap)
                f.seek(0)
                got = mod._readback(f)
            expect_tail = "b" * tail_cap
            self.assertTrue(got.startswith("a" * 64), name)
            self.assertIn("[...truncated 3 bytes...]", got, name)
            self.assertTrue(got.endswith(expect_tail), name)
            self.assertNotIn("MID", got, name)
            # Invalid UTF-8 becomes replacement chars, no raise.
            with tempfile.TemporaryFile() as f:
                f.write(b"ok\xff\xfeend")
                f.seek(0)
                got = mod._readback(f)
            self.assertIn("\ufffd", got, name)
            self.assertTrue(got.startswith("ok"), name)


class RunTaskBodyPinTests(unittest.TestCase):
    """_run_task_body/run_task pins (cycle 737): input
    staging, limits precedence (limits.json over args over
    defaults), agent argv/env composition (NO_COLOR, max
    turns, pass_key=True) vs checker env (PYTHONPATH=work
    first, key scrubbed by default), agent/checker timeout
    mapping to fields, pass = checker rc 0 only, ERROR:
    counting, redacted bounded tails, workspace field and
    retention lifecycle, BOM-stripped prompt, oversize
    prompt refusal."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="run-task-body-"))
        self._old_tasks = run_bench.TASKS_DIR
        run_bench.TASKS_DIR = self.tmp / "tasks"
        self.task_dir = run_bench.TASKS_DIR / "demo"
        self.task_dir.mkdir(parents=True)
        (self.task_dir / "check.py").write_text(
            "import sys; sys.exit(0)\n", encoding="utf-8")
        self.work = self.tmp / "work"
        self.work.mkdir()

    def tearDown(self):
        import shutil

        run_bench.TASKS_DIR = self._old_tasks
        shutil.rmtree(self.tmp, ignore_errors=True)

    def args(self, **kw):
        import types

        base = dict(binary="BIN", provider="mock", model="m",
                    endpoint="http://x", timeout=60, max_turns=10)
        base.update(kw)
        return types.SimpleNamespace(**base)

    def scripted(self, agent_result=(0, "perf 5ms · tools 2 · "
                                       "provider mock · tok 3+4 $0.50 "
                                       "cached 1 reasoning 9"),
                 check_result=(0, "checker ok")):
        import subprocess

        calls = []

        def fake(cmd, timeout=None, cwd=None, env=None, pass_key=False):
            calls.append((list(cmd), timeout, cwd, env, pass_key))
            if cmd[0] == "BIN":
                if isinstance(agent_result, Exception):
                    raise agent_result
                return agent_result
            if isinstance(check_result, Exception):
                raise check_result
            return check_result

        return fake, calls

    def run_body(self, fake, prompt="the prompt", keep=False, limits=None):
        from unittest import mock

        if limits is not None:
            (self.task_dir / "limits.json").write_text(
                json.dumps(limits), encoding="utf-8")
        with mock.patch.object(run_bench, "run_group", fake):
            return run_bench._run_task_body(
                "demo", self.args(), self.task_dir, self.work,
                prompt, keep)

    def test_happy_path_fields_and_invocations(self):
        fake, calls = self.scripted()
        rec = self.run_body(fake)
        self.assertTrue(rec["pass"])
        self.assertEqual(rec["task"], "demo")
        self.assertEqual(rec["tool_calls"], 2)
        self.assertEqual(rec["prompt_tokens"], 3)
        self.assertEqual(rec["completion_tokens"], 4)
        self.assertEqual(rec["reasoning_tokens"], 9)
        self.assertEqual(rec["cost_usd"], 0.5)
        self.assertEqual(rec["tool_errors"], 0)
        self.assertEqual(rec["agent_exit"], 0)
        self.assertEqual(rec["agent_timeout_sec"], 60)
        self.assertEqual(rec["max_turns"], 10)
        self.assertEqual(rec["checker_timeout_sec"], 660)
        self.assertEqual(rec["workspace"], "")
        self.assertEqual(rec["checker"], "checker ok")
        agent_call, check_call = calls
        self.assertEqual(agent_call[0], [
            "BIN", "--provider", "mock", "--model", "m",
            "--endpoint", "http://x", "--unattended", "--allow-shell",
            "the prompt"])
        self.assertEqual(agent_call[1], 60)
        self.assertEqual(agent_call[2], self.work)
        self.assertEqual(agent_call[3]["NO_COLOR"], "1")
        self.assertEqual(agent_call[3]["AUTOBUILD_MAX_TURNS"], "10")
        self.assertTrue(agent_call[4])  # pass_key
        # Checker: isolated cmd, PYTHONPATH=work first, key scrubbed.
        self.assertEqual(check_call[1], 660)
        self.assertTrue(check_call[3]["PYTHONPATH"].startswith(
            str(self.work) + os.pathsep))
        self.assertFalse(check_call[4])

    def test_limits_precedence_and_input_staging(self):
        (self.task_dir / "input").mkdir()
        (self.task_dir / "input" / "seed.txt").write_text(
            "seed\n", encoding="utf-8")
        seen = {}

        def fake(cmd, timeout=None, cwd=None, env=None, pass_key=False):
            if cmd[0] == "BIN":
                seen["seed"] = (self.work / "seed.txt").exists()
                seen["timeout"] = timeout
                seen["turns"] = env["AUTOBUILD_MAX_TURNS"]
                return (0, "done")
            seen["checker_timeout"] = timeout
            return (0, "ok")

        rec = self.run_body(
            fake, limits={"timeout_sec": 7, "max_turns": 3,
                          "checker_timeout_sec": 9})
        self.assertTrue(seen["seed"])
        self.assertEqual(seen["timeout"], 7)
        self.assertEqual(seen["turns"], "3")
        self.assertEqual(seen["checker_timeout"], 9)
        self.assertEqual(rec["agent_timeout_sec"], 7)
        self.assertEqual(rec["max_turns"], 3)
        self.assertEqual(rec["checker_timeout_sec"], 9)

    def test_agent_timeout_and_checker_timeout_mapping(self):
        import subprocess

        fake, _c = self.scripted(
            agent_result=subprocess.TimeoutExpired(
                cmd="x", timeout=60, output=b"partial perf"))
        rec = self.run_body(fake)
        self.assertEqual(rec["agent_exit"], "timeout")
        self.assertTrue(rec["pass"])  # checker still passed
        self.assertIn("partial perf", rec["agent_tail"])

        fake, _c = self.scripted(
            check_result=subprocess.TimeoutExpired(
                cmd="y", timeout=660, output="slow checker"))
        rec = self.run_body(fake)
        self.assertFalse(rec["pass"])
        self.assertEqual(rec["checker"], "slow checker")

    def test_error_counting_and_tail_bounds_and_redaction(self):
        from unittest import mock

        agent_out = "ERROR: one\nERROR: two\n" + "z" * 4000
        fake, _c = self.scripted(
            agent_result=(1, agent_out),
            check_result=(1, "c" * 2000))
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": "sekret"}):
            rec = self.run_body(fake)
        self.assertEqual(rec["tool_errors"], 2)
        self.assertFalse(rec["pass"])
        self.assertEqual(len(rec["agent_tail"]), 3000)
        self.assertEqual(len(rec["checker"]), 1500)
        self.assertNotIn("sekret", rec["agent_tail"] + rec["checker"])

    def test_keep_workspace_field(self):
        fake, _c = self.scripted()
        rec = self.run_body(fake, keep=True)
        self.assertEqual(rec["workspace"], str(self.work))

    def test_run_task_prompt_bom_strip_and_lifecycle(self):
        import contextlib
        import io

        (self.task_dir / "prompt.txt").write_bytes(
            b"\xef\xbb\xbf  spaced prompt \n")
        fake, calls = self.scripted()
        from unittest import mock

        with mock.patch.object(run_bench, "run_group", fake):
            rec = run_bench.run_task("demo", self.args())
        self.assertTrue(rec["pass"])
        # Prompt handed to the agent is BOM-free and stripped.
        self.assertEqual(calls[0][0][-1], "spaced prompt")
        # Workspace removed after the run (no keep env), and
        # the record reports no retained workspace.
        self.assertEqual(rec["workspace"], "")
        self.assertFalse(calls[0][2].exists())
        # Oversize prompt refuses by name.
        (self.task_dir / "prompt.txt").write_bytes(
            b"x" * (run_bench.MAX_PROMPT_BYTES + 1))
        with self.assertRaises(ValueError) as cm:
            run_bench.run_task("demo", self.args())
        self.assertIn("exceeds", str(cm.exception))


class VerifyOracleEdgePinTests(unittest.TestCase):
    """verify_oracle edge pins (cycle 740 supplement):
    negative-control timeout counts as rejection (proceeds),
    oracle failure tail redacted and bounded to 500 chars,
    scratch dirs cleaned on success AND refusal, oracle
    env PYTHONPATH=work, limits checker_timeout shared by
    both checker runs, absent input/ dir still verifies."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="verify-oracle-edge-"))
        self.task = self.tmp / "demo"
        (self.task / "input").mkdir(parents=True)
        (self.task / "input" / "a.txt").write_text(
            "broken\n", encoding="utf-8")
        (self.task / "check.py").write_text(
            "import sys; sys.exit(0)\n", encoding="utf-8")
        (self.task / "oracle.py").write_text(
            "pass\n", encoding="utf-8")

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def scripted(self, neg, oracle_res, check_res):
        """neg/oracle_res/check_res: (rc, out) tuples or
        Exception instances raised on that stage."""
        import subprocess

        calls = []

        def fake(cmd, timeout=None, cwd=None, env=None, pass_key=False):
            calls.append((list(cmd), timeout, cwd, env))
            joined = " ".join(cmd)
            if "check.py" in joined:
                # First check.py call is the negative control.
                stage = neg if sum("check.py" in " ".join(c[0])
                                    for c in calls) == 1 else check_res
            else:
                stage = oracle_res
            if isinstance(stage, Exception):
                raise stage
            return stage

        return fake, calls

    def run_verify(self, fake, timeout=30):
        from unittest import mock

        with mock.patch.object(run_bench, "run_group", fake):
            return run_bench.verify_oracle("demo", self.task, timeout=timeout)

    def test_negative_timeout_counts_as_rejection(self):
        import subprocess

        fake, calls = self.scripted(
            neg=subprocess.TimeoutExpired(cmd="c", timeout=660),
            oracle_res=(0, ""),
            check_res=(0, "ok"))
        self.assertTrue(self.run_verify(fake))
        self.assertEqual(len(calls), 3)

    def test_oracle_failure_tail_redacted_and_bounded(self):
        from unittest import mock

        fake, _calls = self.scripted(
            neg=(1, "rejected"),
            oracle_res=(3, "x" * 1000 + " sekret tail"),
            check_res=(0, ""))
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": "sekret"}):
            with self.assertRaises(SystemExit) as cm:
                self.run_verify(fake)
        msg = str(cm.exception)
        self.assertIn("oracle failed (rc=3)", msg)
        self.assertNotIn("sekret", msg)
        self.assertIn("***", msg)
        self.assertLessEqual(len(msg), 600)

    def test_scratch_dirs_cleaned_on_success_and_refusal(self):
        import glob

        def leftover():
            return set(glob.glob(
                os.path.join(tempfile.gettempdir(), "autobuild-oracle-*")))

        before = leftover()
        fake, _c = self.scripted(
            neg=(1, "rejected"), oracle_res=(0, ""), check_res=(0, "ok"))
        self.assertTrue(self.run_verify(fake))
        fake, _c = self.scripted(
            neg=(1, "rejected"), oracle_res=(1, "bad"), check_res=(0, ""))
        with self.assertRaises(SystemExit):
            self.run_verify(fake)
        self.assertEqual(leftover() - before, set())

    def test_limits_and_env_handoff(self):
        (self.task / "limits.json").write_text(
            json.dumps({"timeout_sec": 11, "checker_timeout_sec": 22}),
            encoding="utf-8")
        fake, calls = self.scripted(
            neg=(1, "rejected"), oracle_res=(0, ""), check_res=(0, "ok"))
        seen = {}
        real_fake = fake

        def spy(cmd, timeout=None, cwd=None, env=None, pass_key=False):
            if "oracle.py" in " ".join(cmd):
                seen["input_copied"] = (Path(cwd) / "a.txt").exists()
            return real_fake(cmd, timeout=timeout, cwd=cwd, env=env,
                             pass_key=pass_key)

        self.assertTrue(self.run_verify(spy, timeout=99))
        # Order: negative checker, oracle, positive checker.
        self.assertEqual(calls[0][1], 22)   # checker timeout (limits)
        self.assertEqual(calls[1][1], 11)   # oracle timeout (limits)
        self.assertEqual(calls[2][1], 22)
        # Oracle env PYTHONPATH points at its scratch workdir
        # (the cwd), and the input copy was staged before it ran.
        oracle_cwd = calls[1][2]
        self.assertTrue(
            calls[1][3]["PYTHONPATH"].startswith(str(oracle_cwd)))
        self.assertTrue(seen["input_copied"])

    def test_no_input_dir_still_verifies(self):
        import shutil

        shutil.rmtree(self.task / "input")
        fake, _c = self.scripted(
            neg=(1, "rejected"), oracle_res=(0, ""), check_res=(0, "ok"))
        self.assertTrue(self.run_verify(fake))


if __name__ == "__main__":
    unittest.main()
