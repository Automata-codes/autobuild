#!/usr/bin/env python3
"""Unit tests for run_official's per-test verdict parsing.

The evaluator must verdict FAIL_TO_PASS/PASS_TO_PASS per test
(official SWE-bench semantics), not by suite exit code alone:
an all-skipped pytest run exits 0 without resolving anything.
"""

import importlib.util
import unittest
from pathlib import Path

_spec = importlib.util.spec_from_file_location(
    "run_official", Path(__file__).with_name("run_official.py")
)
run_official = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(run_official)


XML = """<testsuites><testsuite name="pytest">
<testcase classname="tests.test_x.TestA" name="test_one"/>
<testcase classname="tests.test_x" name="test_two[param]"><skipped message="skip"/></testcase>
<testcase classname="tests.test_x.TestA" name="test_bad"><failure message="boom"/></testcase>
<testcase classname="tests.test_x.TestA" name="test_err"><error message="kaboom"/></testcase>
</testsuite></testsuites>"""


class JunitStatusTests(unittest.TestCase):
    def test_parse_statuses(self):
        st = run_official.parse_junit_statuses(XML)
        self.assertEqual(st["tests.test_x.TestA.test_one"], "passed")
        self.assertEqual(st["tests.test_x.test_two[param]"], "skipped")
        self.assertEqual(st["tests.test_x.TestA.test_bad"], "failed")
        self.assertEqual(st["tests.test_x.TestA.test_err"], "error")

    def test_path_and_dotted_ids_match(self):
        st = run_official.parse_junit_statuses(XML)
        self.assertTrue(
            run_official.junit_ids_all_passed(
                ["tests/test_x.py::TestA::test_one"], st
            )
        )
        self.assertTrue(
            run_official.junit_ids_all_passed(
                ["tests.test_x.TestA.test_one"], st
            )
        )
        # Bare names match by final component.
        self.assertTrue(run_official.junit_ids_all_passed(["test_one"], st))

    def test_skipped_failed_missing_are_not_passed(self):
        st = run_official.parse_junit_statuses(XML)
        self.assertFalse(
            run_official.junit_ids_all_passed(
                ["tests/test_x.py::test_two[param]"], st
            )
        )
        self.assertFalse(
            run_official.junit_ids_all_passed(
                ["tests/test_x.py::TestA::test_bad"], st
            )
        )
        self.assertFalse(
            run_official.junit_ids_all_passed(
                ["tests/test_x.py::TestA::test_absent"], st
            )
        )
        self.assertFalse(
            run_official.junit_ids_all_passed(
                ["tests/test_x.py::TestA::test_one", "tests/test_x.py::TestA::test_err"], st
            )
        )

    def test_malformed_xml_gives_empty_statuses(self):
        self.assertEqual(run_official.parse_junit_statuses("not xml"), {})


DJANGO_OUT = """\
test_one (mod.Class.test_one) ... ok
test_two (mod.Class.test_two) ... skipped 'no db'
test_bad (mod.Class.test_bad) ... FAIL
test_err (mod.Class.test_err) ... ERROR
"""


class DjangoLabelTests(unittest.TestCase):
    def test_ok_label_passes(self):
        self.assertTrue(
            run_official.django_labels_all_passed(["mod.Class.test_one"], DJANGO_OUT)
        )

    def test_skipped_failed_error_missing_do_not_pass(self):
        for label in (
            "mod.Class.test_two",
            "mod.Class.test_bad",
            "mod.Class.test_err",
            "mod.Class.test_absent",
        ):
            self.assertFalse(
                run_official.django_labels_all_passed([label], DJANGO_OUT), label
            )


if __name__ == "__main__":
    unittest.main()
