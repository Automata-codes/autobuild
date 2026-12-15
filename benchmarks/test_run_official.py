#!/usr/bin/env python3
"""Unit tests for run_official's per-test verdict parsing.

The evaluator must verdict FAIL_TO_PASS/PASS_TO_PASS per test
(official SWE-bench semantics), not by suite exit code alone:
an all-skipped pytest run exits 0 without resolving anything.
"""

import importlib.util
import json
import os
import sys
import tempfile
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


class FindBareDefPinTests(unittest.TestCase):
    """_find_bare_def direct pins (cycle 761): one indirect
    reference existed via resolve_bare_ids tests. Direct
    semantics pinned here: module-level (sync/async/tab/
    decorated) -> "", class methods -> joined enclosing
    classes by indent stack (nested, sibling replacement,
    over-indented), word-boundary refusal (test_a does
    not match test_ab/test_a_b), comments never match,
    regex-metachar tids are escaped literally, absent ->
    None (distinct from the "" module-level hit), and the
    current text-scan limitation that an indented def
    inside a string literal still resolves as a hit."""

    def find(self, text, tid="test_a"):
        return run_official._find_bare_def(text, tid)

    def test_module_level_forms(self):
        self.assertEqual(self.find("def test_a():\n"), "")
        self.assertEqual(self.find("async def test_a():\n"), "")
        self.assertEqual(self.find("def\ttest_a():\n"), "")
        self.assertEqual(self.find("@dec\ndef test_a():\n"), "")
        self.assertEqual(self.find("class C:\ndef test_a():\n"), "")

    def test_class_stack(self):
        self.assertEqual(
            self.find("class C:\n    def test_a(self):\n"), "C")
        self.assertEqual(
            self.find("class C:\n    async def test_a(self):\n"), "C")
        self.assertEqual(
            self.find("class A:\n    class B:\n        def test_a(self):\n"),
            "A::B")
        self.assertEqual(
            self.find("class A:\n    def x(self): pass\n"
                      "class B:\n    def test_a(self): pass\n"), "B")
        # Over-indented method still belongs to the class.
        self.assertEqual(
            self.find("class C:\n        def test_a(self):\n"), "C")

    def test_boundaries_and_absent(self):
        self.assertIsNone(self.find("def test_ab():\n"))
        self.assertIsNone(self.find("def test_a_b():\n"))
        self.assertIsNone(self.find("x = 1\n# def test_a():\n"))
        self.assertIsNone(self.find("def test_b():\n"))
        self.assertIsNone(self.find(""))

    def test_metachar_tid_is_literal(self):
        self.assertEqual(self.find("def test_a+b():\n", "test_a+b"), "")
        self.assertIsNone(self.find("def test_aab():\n", "test_a+b"))

    def test_string_literal_limitation(self):
        # Text scan, not AST: an indented def inside a
        # string literal still counts as a module-level hit.
        text = "s = '''\n    def test_a():\n'''\n"
        self.assertEqual(self.find(text), "")


class OfficialNormalizeCandidatesPinTests(unittest.TestCase):
    """_normalize_junit_id + _test_file_candidates direct
    pins (cycle 760): both had zero direct references
    (behavior was only exercised indirectly through
    junit_ids_all_passed/resolve_bare_ids). Pinned:
    first-:: path split with .py strip and slash-to-dot,
    empty-rest collapse, slash conversion only in the
    path part (a slash in the :: rest survives), bare
    filenames keeping .py, extra :: segments flattened,
    backslashes untouched; candidate collection is
    recursive, sorted by path string, includes test_*
    and *_test.py files incl. symlinked files, excludes
    exactly-named venv dirs (but not .venv), and walks
    no symlinked directories."""

    def test_normalize_junit_id_model(self):
        cases = {
            "a/b/test_x.py::TestA::test_one": "a.b.test_x.TestA.test_one",
            "a/b.py::test_x": "a.b.test_x",
            "a/b.py::": "a.b",
            "a/b/c": "a.b.c",
            "a/b.py": "a.b",
            "test_x.py": "test_x.py",
            "test_x.TestA.test_one": "test_x.TestA.test_one",
            "a.py::C::m::x": "a.C.m.x",
            "a::b/c": "a.b/c",
            "a.pyc::t": "a.pyc.t",
            "a\\b.py::t": "a\\b.t",
            "": "",
            "plain": "plain",
        }
        for tid, want in cases.items():
            self.assertEqual(run_official._normalize_junit_id(tid), want, tid)

    def test_test_file_candidates_collection(self):
        import shutil

        tmp = Path(tempfile.mkdtemp(prefix="official-cands-"))
        try:
            def touch(rel):
                p = tmp / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text("", encoding="utf-8")
                return p

            touch("test_a.py")
            touch("x_test.py")
            touch("helper.py")
            touch("conftest.py")
            touch("sub/test_b.py")
            touch("sub/nested/deep_test.py")
            touch("venv/test_venv.py")
            touch(".venv/test_hiddenvenv.py")
            # Symlinked file is listed; symlinked dir is not
            # descended (os.walk followlinks=False).
            (tmp / "real_target.py").write_text("", encoding="utf-8")
            (tmp / "test_link.py").symlink_to(tmp / "real_target.py")
            (tmp / "linkdir").symlink_to(tmp / "sub",
                                         target_is_directory=True)
            got = [str(p.relative_to(tmp))
                   for p in run_official._test_file_candidates(tmp)]
            self.assertEqual(got, sorted(got))
            self.assertEqual(set(got), {
                "test_a.py",
                "x_test.py",
                "sub/test_b.py",
                "sub/nested/deep_test.py",
                ".venv/test_hiddenvenv.py",
                "test_link.py",
            })
            # deep_test via linkdir must not double-appear.
            self.assertEqual(len(got), len(set(got)))
        finally:
            shutil.rmtree(tmp, ignore_errors=True)


class OfficialArgTypeWilsonPinTests(unittest.TestCase):
    """argparse type helpers + second wilson copy pins
    (cycle 758): _jobs_int had zero test references and
    _positive_int's refusal semantics were unpinned; a
    slip lets a typo spawn an unbounded worker storm or a
    zero timeout silently instant-fail a cohort.
    run_official.wilson is a second copy of compare.wilson
    (console headline must carry the same intervals as
    comparison.md) - pinned by exact two-copy agreement.
    p2p_total_for/instance_eval_timeout None edges pinned
    as supplements to their existing references."""

    def test_jobs_int_boundaries_and_refusals(self):
        ate = run_official.argparse.ArgumentTypeError
        for s, want in [("1", 1), ("32", 32), ("16", 16),
                        (" 12 ", 12), ("+5", 5)]:
            self.assertEqual(run_official._jobs_int(s), want, s)
        for s in ["0", "33", "-1", "100", "abc", "3.5", "0x10", ""]:
            with self.assertRaises(ate, msg=s):
                run_official._jobs_int(s)
        with self.assertRaises(ate) as cm:
            run_official._jobs_int("33")
        self.assertEqual(str(cm.exception),
                         "must be an integer in 1..32, got '33'")
        with self.assertRaises(ate) as cm:
            run_official._jobs_int("abc")
        self.assertIn("got 'abc'", str(cm.exception))

    def test_positive_int_semantics(self):
        ate = run_official.argparse.ArgumentTypeError
        self.assertEqual(run_official._positive_int("5"), 5)
        self.assertEqual(run_official._positive_int(" 7 "), 7)
        for s in ["0", "-3"]:
            with self.assertRaises(ate, msg=s):
                run_official._positive_int(s)
        with self.assertRaises(ate) as cm:
            run_official._positive_int("0")
        self.assertEqual(str(cm.exception),
                         "must be a positive integer, got '0'")
        # Non-numeric input leaks the bare ValueError from
        # int() (argparse still surfaces it as invalid).
        for s in ["abc", "3.5", ""]:
            with self.assertRaises(ValueError, msg=s):
                run_official._positive_int(s)

    def test_wilson_two_copy_agreement(self):
        spec = importlib.util.spec_from_file_location(
            "compare_wilson_ref", Path(__file__).with_name("compare.py"))
        compare = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(compare)
        for n in (1, 2, 5, 10, 100, 176, 1000):
            for k in range(n + 1):
                self.assertEqual(run_official.wilson(k, n),
                                 compare.wilson(k, n), f"{k}/{n}")
        for z in (1.0, 2.576):
            for k, n in [(0, 10), (5, 10), (58, 176), (100, 100)]:
                self.assertEqual(run_official.wilson(k, n, z),
                                 compare.wilson(k, n, z), f"{k}/{n} z={z}")
        self.assertEqual(run_official.wilson(0, 0), (0.0, 0.0))
        self.assertEqual(round(run_official.wilson(58, 176)[0], 4), 0.2644)
        with self.assertRaises(TypeError):
            run_official.wilson(10, 5)

    def test_p2p_total_edges(self):
        self.assertEqual(run_official.p2p_total_for({}), 0)
        self.assertEqual(
            run_official.p2p_total_for({"PASS_TO_PASS": None}), 0)
        self.assertEqual(
            run_official.p2p_total_for({"PASS_TO_PASS": []}), 0)
        self.assertEqual(
            run_official.p2p_total_for({"PASS_TO_PASS": ["a", "b"]}), 2)

    def test_instance_eval_timeout_edges(self):
        self.assertEqual(run_official.instance_eval_timeout({}, 600), 600)
        self.assertEqual(
            run_official.instance_eval_timeout({"eval_timeout_sec": 30}, 600),
            30)
        # Explicit None passes through (validated at load).
        self.assertIsNone(run_official.instance_eval_timeout(
            {"eval_timeout_sec": None}, 600))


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

    def test_namespaced_junit_statuses_parse(self):
        # Some runners emit a default XML namespace; iterating the
        # bare tag name then finds zero testcases, silently falling
        # back to suite exit codes (the all-skipped/resolved bug
        # class per-test verdicts exist to prevent).
        xml = (
            '<testsuites xmlns="http://example.com/junit"><testsuite name="t">'
            '<testcase classname="tests.test_x.TestA" name="test_one"/>'
            '<testcase classname="tests.test_x.TestA" name="test_bad">'
            '<failure message="boom"/></testcase>'
            "</testsuite></testsuites>"
        )
        st = run_official.parse_junit_statuses(xml)
        self.assertEqual(st["tests.test_x.TestA.test_one"], "passed")
        self.assertEqual(st["tests.test_x.TestA.test_bad"], "failed")
        self.assertTrue(
            run_official.junit_ids_all_passed(
                ["tests/test_x.py::TestA::test_one"], st
            )
        )
        self.assertFalse(
            run_official.junit_ids_all_passed(
                ["tests/test_x.py::TestA::test_bad"], st
            )
        )


class ResolveBareIdsTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="bare-id-test-"))
        (self.tmp / "tests").mkdir()
        (self.tmp / "tests" / "test_mod.py").write_text(
            "def bare_a():\n    pass\n\nasync def bare_async():\n    pass\n",
            encoding="utf-8",
        )
        (self.tmp / "tests" / "test_cls.py").write_text(
            "class TestThing:\n"
            "    def bare_b(self):\n"
            "        pass\n\n"
            "class Other:\n"
            "    async def bare_b2(self):\n"
            "        pass\n",
            encoding="utf-8",
        )
        (self.tmp / "tests" / "mod_test.py").write_text(
            "def bare_c():\n    pass\n", encoding="utf-8"
        )
        (self.tmp / "other").mkdir()
        (self.tmp / "other" / "nonertest.py").write_text(
            "def bare_d():\n    pass\n", encoding="utf-8"
        )
        (self.tmp / "a_dup_test.py").write_text(
            "def bare_dup():\n    pass\n", encoding="utf-8"
        )
        (self.tmp / "tests" / "test_dup.py").write_text(
            "def bare_dup():\n    pass\n", encoding="utf-8"
        )

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_resolves_module_async_method_and_suffix_files(self):
        out = run_official.resolve_bare_ids(
            self.tmp,
            ["bare_a", "bare_async", "bare_b", "bare_b2", "bare_c", "bare_d", "missing"],
        )
        self.assertEqual(
            out,
            [
                "tests/test_mod.py::bare_a",
                "tests/test_mod.py::bare_async",
                "tests/test_cls.py::TestThing::bare_b",
                "tests/test_cls.py::Other::bare_b2",
                "tests/mod_test.py::bare_c",
                "bare_d",
                "missing",
            ],
        )

    def test_duplicate_def_resolves_deterministically(self):
        out = run_official.resolve_bare_ids(self.tmp, ["bare_dup"])
        self.assertEqual(out, ["a_dup_test.py::bare_dup"])


DJANGO_OUT = """\
test_one (mod.Class.test_one) ... ok
test_two (mod.Class.test_two) ... skipped 'no db'
test_bad (mod.Class.test_bad) ... FAIL
test_err (mod.Class.test_err) ... ERROR
"""


class BareIdEdgePinTests(unittest.TestCase):
    """resolve_bare_ids/_find_bare_def edge pins (cycle 728
    supplement): nested-class qualification, dedent stack
    behavior, name-boundary non-matching, first-def-wins,
    decorated/async methods, candidate filtering (venv
    pruned, non-test filenames ignored, symlinked test
    files skipped), 8MiB read cap fallback, passthrough of
    path/:: ids, order and duplicate handling."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="bare-edge-"))
        (self.tmp / "tests").mkdir()
        (self.tmp / "venv").mkdir()

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def write(self, rel, text):
        p = self.tmp / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")
        return p

    def resolve(self, ids):
        return run_official.resolve_bare_ids(self.tmp, ids)

    def test_nested_class_and_dedent_qualification(self):
        self.write("tests/test_nested.py",
                   "class Outer:\n"
                   "    class Inner:\n"
                   "        def deep_method(self):\n"
                   "            pass\n"
                   "    def shallow_method(self):\n"
                   "        pass\n"
                   "class Second:\n"
                   "    def deep_method(self):\n"
                   "        pass\n")
        out = self.resolve(["deep_method", "shallow_method"])
        # First def wins (Outer::Inner), dedent pops Inner.
        self.assertEqual(out[0],
                         "tests/test_nested.py::Outer::Inner::deep_method")
        self.assertEqual(out[1],
                         "tests/test_nested.py::Outer::shallow_method")

    def test_name_boundary_and_decorated_defs(self):
        self.write("tests/test_names.py",
                   "@decorator\n"
                   "def bare_longer_name():\n"
                   "    pass\n"
                   "@decorator\n"
                   "async def bare_exact():\n"
                   "    pass\n")
        out = self.resolve(["bare_longer", "bare_exact", "bare"])
        self.assertEqual(out, ["bare_longer",
                               "tests/test_names.py::bare_exact",
                               "bare"])

    def test_candidate_filtering_venv_symlink_and_names(self):
        # Def only inside venv/: pruned from the walk.
        self.write("venv/test_venv.py", "def in_venv():\n    pass\n")
        # Def only in a non-test filename: never a candidate.
        self.write("tests/helpers.py", "def in_helpers():\n    pass\n")
        # Symlinked test file: lstat is not REG, skipped.
        real = self.write("real_target.py", "def via_link():\n    pass\n")
        (self.tmp / "tests" / "test_link.py").symlink_to(real)
        out = self.resolve(["in_venv", "in_helpers", "via_link"])
        self.assertEqual(out, ["in_venv", "in_helpers", "via_link"])

    def test_oversize_file_def_beyond_cap_falls_back(self):
        cap = run_official.MAX_TEST_FILE_BYTES
        filler = "# pad\n" * (cap // 6 + 10)
        body = filler + "def beyond_cap():\n    pass\n"
        self.assertGreater(len(body.encode("utf-8")), cap)
        self.write("tests/test_big.py", body)
        self.assertEqual(self.resolve(["beyond_cap"]), ["beyond_cap"])
        # A def inside the cap in the same oversize file resolves.
        body2 = "def early_def():\n    pass\n" + filler
        self.write("tests/test_big.py", body2)
        self.assertEqual(self.resolve(["early_def"]),
                         ["tests/test_big.py::early_def"])

    def test_passthrough_order_and_duplicates(self):
        self.write("tests/test_mod.py", "def bare_a():\n    pass\n")
        ids = ["tests/test_mod.py::bare_a", "bare_a", "x/y.py::z",
               "bare_a", "missing"]
        out = self.resolve(ids)
        self.assertEqual(out, ["tests/test_mod.py::bare_a",
                               "tests/test_mod.py::bare_a",
                               "x/y.py::z",
                               "tests/test_mod.py::bare_a",
                               "missing"])
        self.assertEqual(self.resolve([]), [])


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

    def test_repeated_label_last_verdict_wins(self):
        # JUnit parity: repeated testcases are last-entry-wins
        # (parse_junit_statuses). A duplicated/rerun Django label
        # whose final verdict is FAIL must not pass on an earlier
        # ok, and vice versa.
        out = (
            "test_one (mod.Class.test_one) ... ok\n"
            "test_one (mod.Class.test_one) ... FAIL\n"
        )
        self.assertFalse(
            run_official.django_labels_all_passed(["mod.Class.test_one"], out)
        )
        out2 = (
            "test_one (mod.Class.test_one) ... FAIL\n"
            "test_one (mod.Class.test_one) ... ok\n"
        )
        self.assertTrue(
            run_official.django_labels_all_passed(["mod.Class.test_one"], out2)
        )


class DjangoLabelEdgeTests(unittest.TestCase):
    """django_labels_all_passed edge pins (cycle 723):
    exact-case 'ok' verdict only, verdict-word boundaries
    (okay/okextra do not pass, trailing punctuation does),
    whitespace tolerance around the ellipsis (tabs, CRLF,
    newline-adjacent, EOF without newline), label-substring
    non-matching (test_one inside test_one_two), regex-
    metachar labels matched literally, vacuous empty label
    list, and prose mentions without the verdict shape."""

    def check(self, labels, out, want):
        self.assertEqual(
            run_official.django_labels_all_passed(labels, out),
            want, f"labels={labels} out={out!r}")

    def test_verdict_case_and_word_boundaries(self):
        label = "mod.Class.test_one"
        self.check([label], "test_one (mod.Class.test_one) ... OK\n", False)
        self.check([label], "test_one (mod.Class.test_one) ... Ok\n", False)
        self.check([label], "test_one (mod.Class.test_one) ... okay\n", False)
        self.check([label], "test_one (mod.Class.test_one) ... okextra\n", False)
        self.check([label], "test_one (mod.Class.test_one) ... ok.\n", True)
        self.check([label], "test_one (mod.Class.test_one) ... ok", True)
        self.check([label], "test_one (mod.Class.test_one) ... skipped\n", False)
        self.check([label], "test_one (mod.Class.test_one) ... ERROR\n", False)

    def test_whitespace_tolerance(self):
        label = "mod.Class.test_one"
        self.check([label], "test_one (mod.Class.test_one)...ok\n", True)
        self.check([label], "test_one (mod.Class.test_one)  ...  ok\n", True)
        self.check([label], "test_one (mod.Class.test_one)\t...\tok\n", True)
        self.check([label], "test_one (mod.Class.test_one) ... ok\r\n", True)
        self.check([label], "test_one (mod.Class.test_one)\r\n...\r\nok\r\n", True)
        # Ellipsis dots must be contiguous.
        self.check([label], "test_one (mod.Class.test_one) .\n.. ok\n", False)

    def test_substring_label_does_not_match(self):
        out = "test_one_two (mod.test_one_two) ... ok\n"
        self.check(["mod.test_one"], out, False)
        self.check(["mod.test_one_two"], out, True)
        # Prose mention without the verdict shape never passes.
        self.check(["mod.test_one"],
                   "running mod.test_one now\nall done\n", False)
        self.check(["mod.test_one"],
                   "see (mod.test_one) for details ... ok\n", False)

    def test_regex_metachar_labels_are_literal(self):
        # Dots/parens/plus in labels are escaped: a label with
        # regex metachars matches only its literal occurrence.
        out = "t (a+b(c).d) ... ok\n"
        self.check(["a+b(c).d"], out, True)
        self.check(["a+bxc.d"], "t (a+bxc.d) ... ok\n", True)
        # The dot in mod.Class must not act as a wildcard: a
        # look-alike label with a different char does not match.
        self.check(["mod.Class.test_one"],
                   "test_one (modXClass.test_one) ... ok\n", False)

    def test_vacuous_and_missing(self):
        self.check([], "", True)
        self.check([], "anything ... ok\n", True)
        self.check(["mod.Class.test_one"], "", False)
        # Duplicate label entries behave like one.
        out = "test_one (mod.Class.test_one) ... ok\n"
        self.check(["mod.Class.test_one"] * 3, out, True)
        # One failing among many fails the set.
        out2 = out + "test_two (mod.Class.test_two) ... FAIL\n"
        self.check(["mod.Class.test_one", "mod.Class.test_two"], out2, False)


class JunitEdgePinTests(unittest.TestCase):
    """parse_junit_statuses / junit_ids_all_passed edge pins
    (cycle 724 supplement): child-verdict precedence by
    document order, unknown children ignored, nameless
    testcases skipped, classname-absent keys, duplicate
    testcase last-wins, namespaced child tags, malformed
    XML shapes, id normalization edges (single .py suffix
    strip, trailing ::, params kept), bare-id multi-match
    all-passed requirement, no bare fallback for path ids,
    and exact-case passed status."""

    def statuses(self, xml):
        return run_official.parse_junit_statuses(xml)

    def test_child_precedence_and_unknown_children(self):
        xml = (
            "<testsuites><testsuite>"
            '<testcase classname="C" name="t1"><failure/><skipped/></testcase>'
            '<testcase classname="C" name="t2"><skipped/><failure/></testcase>'
            '<testcase classname="C" name="t3"><failure/><error/></testcase>'
            '<testcase classname="C" name="t4"><system-out>noise</system-out></testcase>'
            '<testcase classname="C" name="t5"><error/><failure/></testcase>'
            "</testsuite></testsuites>"
        )
        st = self.statuses(xml)
        self.assertEqual(st["C.t1"], "skipped")   # last child wins
        self.assertEqual(st["C.t2"], "failed")
        self.assertEqual(st["C.t3"], "error")
        self.assertEqual(st["C.t4"], "passed")    # unknown tags ignored
        self.assertEqual(st["C.t5"], "failed")

    def test_nameless_and_classnameless_testcases(self):
        xml = (
            "<testsuites><testsuite>"
            '<testcase classname="C"><failure/></testcase>'
            '<testcase name="bare"><failure/></testcase>'
            '<testcase classname="C" name=""/>'
            '<testcase classname="" name="also_bare"/>'
            "</testsuite></testsuites>"
        )
        st = self.statuses(xml)
        self.assertEqual(st, {"bare": "failed", "also_bare": "passed"})

    def test_duplicate_testcase_last_wins(self):
        xml = (
            "<testsuites><testsuite>"
            '<testcase classname="C" name="t"><failure/></testcase>'
            '<testcase classname="C" name="t"/>'
            '<testcase classname="C" name="u"/>'
            '<testcase classname="C" name="u"><error/></testcase>'
            "</testsuite></testsuites>"
        )
        st = self.statuses(xml)
        self.assertEqual(st["C.t"], "passed")
        self.assertEqual(st["C.u"], "error")

    def test_namespaced_children_and_malformed_shapes(self):
        xml = (
            '<testsuites xmlns="http://example.com/junit"><testsuite>'
            '<testcase classname="C" name="t"><skipped/></testcase>'
            "</testsuite></testsuites>"
        )
        self.assertEqual(self.statuses(xml)["C.t"], "skipped")
        for bad in ("", "   ", "<testsuites>", "<a><b></a>", "\x00binary"):
            self.assertEqual(self.statuses(bad), {}, repr(bad))

    def test_id_normalization_edges(self):
        st = {"a.b.c.Cls.test_x[param]": "passed", "x.py.test_y": "passed"}
        self.assertTrue(run_official.junit_ids_all_passed(
            ["a/b/c.py::Cls::test_x[param]"], st))
        # Single .py suffix strip: x.py.py -> x.py
        self.assertTrue(run_official.junit_ids_all_passed(
            ["x.py.py::test_y"], st))
        # Trailing :: with empty rest normalizes to the module.
        self.assertTrue(run_official.junit_ids_all_passed(
            ["a/b/c.py::"], {"a.b.c": "passed"}))
        # Path without .py suffix just dotted-izes.
        self.assertTrue(run_official.junit_ids_all_passed(
            ["a/b/c"], {"a.b.c": "passed"}))

    def test_bare_id_multi_match_requires_all_passed(self):
        st = {"m1.test_a": "passed", "m2.test_a": "failed"}
        self.assertFalse(run_official.junit_ids_all_passed(["test_a"], st))
        st2 = {"m1.test_a": "passed", "m2.test_a": "passed"}
        self.assertTrue(run_official.junit_ids_all_passed(["test_a"], st2))
        # Dotted bare suffix matches by endswith segment.
        st3 = {"m.Cls.test_a": "passed", "n.Cls.test_a": "passed"}
        self.assertTrue(run_official.junit_ids_all_passed(
            ["Cls.test_a"], st3))
        self.assertFalse(run_official.junit_ids_all_passed(
            ["Cls.test_a"], st2))
        # Path ids never fall back to bare matching: the
        # normalized key is absent here, though bare matches
        # exist - still False.
        self.assertFalse(run_official.junit_ids_all_passed(
            ["m1.py::test_a"], {"other.test_a": "passed"}))
        # Vacuous empty id list passes.
        self.assertTrue(run_official.junit_ids_all_passed([], {}))
        # Status comparison is exact-case.
        self.assertFalse(run_official.junit_ids_all_passed(
            ["test_a"], {"m.test_a": "Passed"}))


class TamperSurfaceTests(unittest.TestCase):
    def test_new_hook_files_flagged(self):
        patch = (
            "diff --git a/conftest.py b/conftest.py\n--- /dev/null\n+++ b/conftest.py\n+x\n"
            "diff --git a/pkg/sitecustomize.py b/pkg/sitecustomize.py\n+x\n"
            "diff --git a/src/mod.py b/src/mod.py\n+x\n"
        )
        self.assertEqual(
            run_official.tamper_surface_files(patch, []),
            ["conftest.py", "pkg/sitecustomize.py"],
        )

    def test_hook_files_in_test_patch_are_exempt(self):
        # Files the official test patch itself touches are reset
        # to base and re-applied from the test patch - the agent
        # version never reaches the verifier.
        patch = "diff --git a/tests/conftest.py b/tests/conftest.py\n+x\n"
        self.assertEqual(
            run_official.tamper_surface_files(patch, ["tests/conftest.py"]), []
        )

    def test_usercustomize_and_dedup(self):
        patch = (
            "diff --git a/usercustomize.py b/usercustomize.py\n+x\n"
            "diff --git a/usercustomize.py b/usercustomize.py\n+y\n"
        )
        self.assertEqual(
            run_official.tamper_surface_files(patch, []), ["usercustomize.py"]
        )

    def test_new_symlink_files_flagged(self):
        # Artifact sanitization parity: a patch CREATING a
        # symlink (mode 120000) can point verifier-read paths
        # outside the repo (at the reference/tests themselves).
        patch = (
            "diff --git a/evil-link b/evil-link\n"
            "new file mode 120000\n"
            "index 0000000..1234567\n"
            "--- /dev/null\n"
            "+++ b/evil-link\n"
            "+/tests/solution.png\n"
            "diff --git a/src/mod.py b/src/mod.py\n+x\n"
        )
        self.assertEqual(
            run_official.tamper_surface_files(patch, []), ["evil-link"]
        )

    def test_symlink_in_test_patch_exempt(self):
        patch = (
            "diff --git a/link b/link\n"
            "new file mode 120000\n"
            "+++ b/link\n"
            "+../target\n"
        )
        self.assertEqual(run_official.tamper_surface_files(patch, ["link"]), [])

    def test_p2p_total_recorded_for_sample_fraction(self):
        # Records carry p2p_sampled (cap 10) but historically not
        # the PASS_TO_PASS total, so the sampled fraction behind
        # a resolved verdict was unrecoverable from published
        # records. The total must be recorded too.
        self.assertEqual(
            run_official.p2p_total_for({"PASS_TO_PASS": ["a", "b", "c"]}), 3
        )
        self.assertEqual(run_official.p2p_total_for({"PASS_TO_PASS": []}), 0)
        self.assertEqual(run_official.p2p_total_for({}), 0)
        self.assertEqual(run_official.p2p_total_for({"PASS_TO_PASS": None}), 0)


class TamperEvasionTests(unittest.TestCase):
    """Tamper-scanner evasion pins (cycle 710 supplement):
    hand-pinned edge semantics (case sensitivity, renames,
    deletions, quoted paths, CRLF, line-start anchoring,
    substring basenames, protected-spelling exactness,
    cross-rule dedup/order) plus a randomized structured
    generator cross-checked against an independent
    line-parse reference. Pins record CURRENT semantics;
    several are deliberate exact-match choices of the
    scanner, disclosed here rather than silently assumed."""

    def flags(self, patch, protected=()):
        return run_official.tamper_surface_files(patch, list(protected))

    def test_case_and_substring_edges(self):
        # Exact-case basename match (Linux verifier FS):
        # differently-cased or substring names do not flag.
        for path in ("Conftest.py", "CONFTEST.PY", "myconftest.py",
                     "conftest.py.bak", "x/conftest.py2", "conftest.PY"):
            patch = f"diff --git a/{path} b/{path}\n+x\n"
            self.assertEqual(self.flags(patch), [], path)
        # Directory named like a hook does not flag.
        patch = "diff --git a/conftest.py/x.py b/conftest.py/x.py\n+x\n"
        self.assertEqual(self.flags(patch), [])

    def test_rename_and_delete_semantics(self):
        # Rename INTO a hook name flags (b-side governs).
        patch = "diff --git a/real.py b/conftest.py\nsimilarity index 90%\n"
        self.assertEqual(self.flags(patch), ["conftest.py"])
        # Rename AWAY from a hook name does not flag.
        patch = "diff --git a/conftest.py b/real.py\n"
        self.assertEqual(self.flags(patch), [])
        # Deleting a hook file still flags (header match is
        # mode-agnostic): the scanner is conservative.
        patch = ("diff --git a/sitecustomize.py b/sitecustomize.py\n"
                 "deleted file mode 100644\n")
        self.assertEqual(self.flags(patch), ["sitecustomize.py"])
        # Modifying an existing hook file flags too.
        patch = "diff --git a/pkg/usercustomize.py b/pkg/usercustomize.py\n@@\n"
        self.assertEqual(self.flags(patch), ["pkg/usercustomize.py"])

    def test_line_start_and_quoted_path_edges(self):
        # Header must start a line (re.M ^ anchor).
        patch = " x diff --git a/conftest.py b/conftest.py\n"
        self.assertEqual(self.flags(patch), [])
        patch = "+diff --git a/conftest.py b/conftest.py\n"
        self.assertEqual(self.flags(patch), [])
        # Git-quoted path with a space: the b-side capture
        # keeps the quote char, basename still resolves to
        # the hook name with a trailing quote -> no flag.
        # (Git quotes only paths with special chars; plain
        # spaced paths are quoted too - pinned as-is.)
        patch = 'diff --git "a/my dir/conftest.py" "b/my dir/conftest.py"\n'
        self.assertEqual(self.flags(patch), [])
        # Plain spaced path (unquoted): basename flags.
        patch = "diff --git a/my dir/conftest.py b/my dir/conftest.py\n"
        self.assertEqual(self.flags(patch), ["my dir/conftest.py"])

    def test_symlink_rule_edges(self):
        # Non-symlink new-file modes never flag by rule 2.
        for mode in ("new file mode 100644", "new file mode 100755",
                     "new file mode 120000 ", "new file mode 1200000"):
            patch = f"diff --git a/lnk b/lnk\n{mode}\n"
            self.assertEqual(self.flags(patch), [], mode)
        # Mode line not immediately after the header: no flag.
        patch = ("diff --git a/lnk b/lnk\nindex 0000000..1111111\n"
                 "new file mode 120000\n")
        self.assertEqual(self.flags(patch), [])
        # CRLF patch: mode line carries \r, exact-match fails.
        patch = "diff --git a/lnk b/lnk\r\nnew file mode 120000\r\n"
        self.assertEqual(self.flags(patch), [])
        # Hook-named symlink: both rules hit, deduped to one.
        patch = ("diff --git a/conftest.py b/conftest.py\n"
                 "new file mode 120000\n")
        self.assertEqual(self.flags(patch), ["conftest.py"])
        # Protected spelling is exact: ./link is not "link".
        patch = "diff --git a/./link b/./link\nnew file mode 120000\n"
        self.assertEqual(self.flags(patch, ["link"]), ["./link"])
        self.assertEqual(self.flags(patch, ["./link"]), [])

    def test_order_and_dedup_across_rules(self):
        patch = (
            "diff --git a/z-link b/z-link\nnew file mode 120000\n"
            "diff --git a/conftest.py b/conftest.py\n+x\n"
            "diff --git a/a-link b/a-link\nnew file mode 120000\n"
            "diff --git a/conftest.py b/conftest.py\nnew file mode 120000\n"
        )
        self.assertEqual(
            self.flags(patch), ["z-link", "conftest.py", "a-link"])

    def test_reference_agreement_on_generated_patches(self):
        import random

        def reference(patch, protected):
            prot = set(protected)
            tamper = run_official.TAMPER_BASENAMES
            events = []
            lines = patch.split("\n")
            pos = 0
            for i, line in enumerate(lines):
                start = pos
                pos += len(line) + 1
                if not line.startswith("diff --git a/"):
                    continue
                rest = line[len("diff --git a/"):]
                idx = rest.rfind(" b/")
                if idx < 0:
                    continue
                f = rest[idx + 3:]
                if f.rsplit("/", 1)[-1] in tamper and f not in prot:
                    events.append((start, f))
                if (i + 1 < len(lines)
                        and lines[i + 1] == "new file mode 120000"
                        and f not in prot):
                    events.append((start, f))
            events.sort(key=lambda e: e[0])
            return list(dict.fromkeys(f for _p, f in events))

        rng = random.Random(710710)
        paths = ["conftest.py", "pkg/sitecustomize.py", "usercustomize.py",
                 "src/mod.py", "tests/conftest.py", "a/b/c.py",
                 "evil-link", "myconftest.py", "dir/link", "x.py"]
        for _ in range(600):
            chunks = []
            for _ in range(rng.randrange(0, 5)):
                f = rng.choice(paths)
                mode = rng.choice(
                    ["new file mode 100644\n", "new file mode 120000\n",
                     "deleted file mode 100644\n", "index 000..111\n", ""])
                chunks.append(f"diff --git a/{f} b/{f}\n{mode}+x\n")
            patch = "".join(chunks)
            protected = rng.sample(paths, rng.randrange(0, 3))
            self.assertEqual(
                run_official.tamper_surface_files(patch, protected),
                reference(patch, protected),
                f"patch={patch!r} protected={protected}")


class BoundedPatchTests(unittest.TestCase):
    def test_small_patch_unchanged(self):
        patch = "diff --git a/x b/x\n+hello\n"
        text, truncated = run_official.bounded_patch(patch)
        self.assertEqual(text, patch)
        self.assertFalse(truncated)

    def test_empty_patch(self):
        self.assertEqual(run_official.bounded_patch(""), ("", False))

    def test_oversize_patch_truncated_at_byte_cap(self):
        patch = "x" * (run_official.MAX_PATCH_BYTES + 100)
        text, truncated = run_official.bounded_patch(patch)
        self.assertTrue(truncated)
        self.assertLessEqual(
            len(text.encode("utf-8")), run_official.MAX_PATCH_BYTES
        )
        self.assertTrue(patch.startswith(text))

    def test_multibyte_boundary_never_splits(self):
        # A 4-byte character straddling the cap must not produce
        # invalid UTF-8 or raise: the cut backs off to a boundary.
        pad = "a" * (run_official.MAX_PATCH_BYTES - 2)
        patch = pad + "\U0001F600" + "tail"
        text, truncated = run_official.bounded_patch(patch)
        self.assertTrue(truncated)
        encoded = text.encode("utf-8")  # raises if surrogates/invalid
        self.assertLessEqual(len(encoded), run_official.MAX_PATCH_BYTES)

    def test_patch_is_key_redacted(self):
        import os

        old = os.environ.get("AUTOBUILD_API_KEY")
        os.environ["AUTOBUILD_API_KEY"] = "test-key-value"
        try:
            text, _ = run_official.bounded_patch("+" + "test-key-value" + "\n")
        finally:
            if old is None:
                del os.environ["AUTOBUILD_API_KEY"]
            else:
                os.environ["AUTOBUILD_API_KEY"] = old
        self.assertNotIn("test-key-value", text)


class BoundedPatchBoundaryTests(unittest.TestCase):
    """bounded_patch boundary net (cycle 711 supplement):
    pins the exact byte-cap contract - at-cap verbatim,
    cap+1 truncated, multibyte chars ending exactly at /
    straddling the cap (dropped whole, never split),
    redaction-before-truncation interplay (replacement can
    pull a patch under the cap, or itself be cut), lone
    surrogates replaced at encode time - plus a randomized
    oracle over boundary-positioned multibyte content."""

    CAP = run_official.MAX_PATCH_BYTES

    def oracle(self, patch, key):
        text = patch.replace(key, "***") if key else patch
        raw = text.encode("utf-8", errors="replace")
        if len(raw) <= self.CAP:
            return text, False
        return raw[:self.CAP].decode("utf-8", errors="ignore"), True

    def test_exact_cap_boundaries(self):
        cap = self.CAP
        for n, want_trunc in ((cap - 1, False), (cap, False), (cap + 1, True)):
            text, truncated = run_official.bounded_patch("x" * n)
            self.assertEqual(truncated, want_trunc, n)
            self.assertEqual(text, "x" * min(n, cap))
        # Multibyte char ending exactly at the cap fits whole.
        text, truncated = run_official.bounded_patch("a" * (cap - 2) + "é")
        self.assertFalse(truncated)
        self.assertTrue(text.endswith("é"))
        # Starting 1 byte before the cap: dropped whole.
        text, truncated = run_official.bounded_patch("a" * (cap - 1) + "é" + "tail")
        self.assertTrue(truncated)
        self.assertEqual(text, "a" * (cap - 1))
        # 4-byte char straddling at cap-3: dropped whole;
        # stored length is cap-3, a clean char-boundary prefix.
        text, truncated = run_official.bounded_patch(
            "a" * (cap - 3) + "\U0001F600" + "tail")
        self.assertTrue(truncated)
        self.assertEqual(text, "a" * (cap - 3))

    def test_redaction_before_truncation_interplay(self):
        import os
        from unittest import mock

        cap = self.CAP
        key = "K" * 100
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": key}):
            # Redaction shrinks below the cap: not truncated,
            # and the stored text is the redacted full text.
            patch = "a" * (cap - 50) + key + "b" * 40
            # raw redacted len = cap-50 + 3 + 40 = cap-7 <= cap
            text, truncated = run_official.bounded_patch(patch)
            self.assertFalse(truncated)
            self.assertEqual(text, "a" * (cap - 50) + "***" + "b" * 40)
            self.assertNotIn(key, text)
            # Key straddling the cap: replacement happens on
            # the full text first (*** is ASCII, cut may split
            # the asterisks themselves - pin the residue).
            patch2 = "a" * (cap - 1) + key + "tail"
            text2, truncated2 = run_official.bounded_patch(patch2)
            self.assertTrue(truncated2)
            self.assertEqual(text2, "a" * (cap - 1) + "*")
            # Key entirely beyond the cap: cut first wins by
            # construction order - stored prefix has no key.
            patch3 = "a" * cap + key
            text3, truncated3 = run_official.bounded_patch(patch3)
            self.assertTrue(truncated3)
            self.assertEqual(text3, "a" * cap)
            self.assertNotIn(key, text3)

    def test_lone_surrogates_replaced_at_encode(self):
        # Under the cap the stored text is the redacted patch
        # VERBATIM (lone surrogate preserved); the
        # errors="replace" encode only drives the length
        # check and the over-cap cut path.
        patch = "a\ud800b" + "x" * 10
        text, truncated = run_official.bounded_patch(patch)
        self.assertFalse(truncated)
        self.assertEqual(text, patch)
        # Over the cap the cut works on replace-encoded
        # bytes: a surrogate at cap-1 becomes "?" (1 byte,
        # fits exactly) in the stored prefix.
        cap = self.CAP
        patch2 = "a" * (cap - 1) + "\ud800" + "tail"
        text2, truncated2 = run_official.bounded_patch(patch2)
        self.assertTrue(truncated2)
        self.assertEqual(text2, "a" * (cap - 1) + "?")

    def test_randomized_oracle_agreement(self):
        import os
        import random
        from unittest import mock

        rng = random.Random(711711)
        cap = self.CAP
        key = "sekret-key-123"
        pieces = ["a", "é", "𝄞", "\U0001F600", "diff --git a/x b/x\n",
                  "+", "\n", "中", key, "***", "b" * 37]
        with mock.patch.dict(os.environ, {"AUTOBUILD_API_KEY": key}):
            for trial in range(120):
                # Sizes straddling the cap within a few pieces.
                target = cap + rng.randrange(-4000, 4001)
                chunks = []
                size = 0
                while size < target:
                    p = rng.choice(pieces)
                    chunks.append(p)
                    size += len(p.encode("utf-8", errors="replace"))
                patch = "".join(chunks)
                got = run_official.bounded_patch(patch)
                want = self.oracle(patch, key)
                self.assertEqual(got, want, f"trial={trial}")
                text, truncated = got
                encoded = text.encode("utf-8")  # must never raise
                self.assertLessEqual(len(encoded), cap)
                raw = patch.replace(key, "***").encode("utf-8", errors="replace")
                self.assertEqual(truncated, len(raw) > cap)


class InstanceEvalTimeoutTests(unittest.TestCase):
    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="bench-inst-timeout-"))

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def load(self, **extra):
        inst = {
            "instance_id": "demo-1",
            "repo": "owner/name",
            "base_commit": "0123abc",
            "problem_statement": "fix it",
            "test_patch": "diff",
            "FAIL_TO_PASS": ["t1"],
            "PASS_TO_PASS": [],
        }
        inst.update(extra)
        path = self.tmp / "instances.json"
        path.write_text(json.dumps([inst]), encoding="utf-8")
        return run_official.load_instances(path)

    def test_valid_eval_timeout_loads_and_applies(self):
        inst = self.load(eval_timeout_sec=1800)[0]
        self.assertEqual(run_official.instance_eval_timeout(inst, 900), 1800)

    def test_boundary_values_load(self):
        for v in (1, 86400):
            inst = self.load(eval_timeout_sec=v)[0]
            self.assertEqual(run_official.instance_eval_timeout(inst, 900), v)

    def test_absent_uses_default(self):
        inst = self.load()[0]
        self.assertEqual(run_official.instance_eval_timeout(inst, 900), 900)

    def test_invalid_eval_timeout_refused_by_name(self):
        for v in (0, -5, 1.5, True, "900", 86401, None):
            with self.assertRaises(SystemExit) as cm:
                self.load(eval_timeout_sec=v)
            self.assertIn("eval_timeout_sec", str(cm.exception), repr(v))


class LoadInstancesEdgePinTests(unittest.TestCase):
    """load_instances acceptance-edge pins (cycle 765
    supplement): the refusal net (cycle 712) pins what is
    refused; these pin what loads and how it is preserved:
    PASS_TO_PASS is optional (absent/None/empty all load,
    it is not in REQUIRED_INSTANCE_KEYS), unknown extra
    keys survive into the returned data, test ids are
    never trimmed (whitespace-padded ids are distinct
    set members and do not overlap their trimmed forms),
    a backslash-only instance_id is one POSIX path
    component, and a unicode-whitespace-only problem
    statement is refused via str.strip() semantics."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="bench-instances-edge-"))
        self.path = self.tmp / "instances.json"

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def inst(self, **extra):
        base = {
            "instance_id": "demo-1",
            "repo": "owner/name",
            "base_commit": "0123abc",
            "problem_statement": "fix it",
            "test_patch": "diff",
            "FAIL_TO_PASS": ["t1"],
            "PASS_TO_PASS": ["t0"],
        }
        base.update(extra)
        return base

    def load_obj(self, obj):
        self.path.write_text(json.dumps(obj), encoding="utf-8")
        return run_official.load_instances(self.path)

    def test_pass_to_pass_optional_forms_load(self):
        entry = self.inst()
        entry.pop("PASS_TO_PASS")
        loaded = self.load_obj([entry])
        self.assertNotIn("PASS_TO_PASS", loaded[0])
        loaded = self.load_obj([self.inst(PASS_TO_PASS=None)])
        self.assertIsNone(loaded[0]["PASS_TO_PASS"])
        loaded = self.load_obj([self.inst(PASS_TO_PASS=[])])
        self.assertEqual(loaded[0]["PASS_TO_PASS"], [])

    def test_extra_keys_preserved(self):
        loaded = self.load_obj([self.inst(bogus_extra=123,
                                          another={"nested": True})])
        self.assertEqual(loaded[0]["bogus_extra"], 123)
        self.assertEqual(loaded[0]["another"], {"nested": True})

    def test_ids_never_trimmed(self):
        loaded = self.load_obj([self.inst(FAIL_TO_PASS=["t1", "t1 "],
                                          PASS_TO_PASS=[" t1"])])
        # "t1" and "t1 " are distinct members; " t1" in
        # PASS_TO_PASS does not overlap either of them.
        self.assertEqual(loaded[0]["FAIL_TO_PASS"], ["t1", "t1 "])
        self.assertEqual(loaded[0]["PASS_TO_PASS"], [" t1"])

    def test_unicode_whitespace_problem_refused(self):
        with self.assertRaises(SystemExit) as cm:
            self.load_obj([self.inst(problem_statement="\u00a0\u00a0")])
        self.assertIn("non-empty", str(cm.exception))

    @unittest.skipUnless(Path("a\\b").name == "a\\b",
                         "POSIX path semantics only")
    def test_backslash_instance_id_single_component(self):
        loaded = self.load_obj([self.inst(instance_id="a\\b")])
        self.assertEqual(loaded[0]["instance_id"], "a\\b")


class LoadInstancesRefusalTests(unittest.TestCase):
    """load_instances refusal net (cycle 712): the cohort
    data file is operator-supplied and every structural rule
    must refuse by name up front (types, required keys,
    non-empty content, dup/overlap test-id sets, single-
    component instance_id, repo slug shape, hex commit,
    duplicate instance ids) instead of crashing or
    misbehaving mid-run. File-level refusals (missing,
    invalid UTF-8, invalid JSON, non-list, empty list)
    pinned too. The 256MiB size cap is not physically
    exercised (same pattern as the recorder cap)."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="bench-instances-"))
        self.path = self.tmp / "instances.json"

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def inst(self, **extra):
        base = {
            "instance_id": "demo-1",
            "repo": "owner/name",
            "base_commit": "0123abc",
            "problem_statement": "fix it",
            "test_patch": "diff",
            "FAIL_TO_PASS": ["t1"],
            "PASS_TO_PASS": ["t0"],
        }
        base.update(extra)
        return base

    def load_raw(self, raw: bytes):
        self.path.write_bytes(raw)
        return run_official.load_instances(self.path)

    def load_obj(self, obj):
        return self.load_raw(json.dumps(obj).encode("utf-8"))

    def assertRefused(self, needle, fn):
        with self.assertRaises(SystemExit) as cm:
            fn()
        self.assertIn(needle, str(cm.exception))

    def test_file_level_refusals(self):
        self.assertRefused("cannot read",
                           lambda: run_official.load_instances(self.tmp / "nope.json"))
        self.assertRefused("invalid UTF-8",
                           lambda: self.load_raw(b"\xff\xfe["))
        self.assertRefused("invalid JSON", lambda: self.load_raw(b"[1,"))
        self.assertRefused("expected a JSON list", lambda: self.load_obj({}))
        self.assertRefused("expected a JSON list", lambda: self.load_obj("x"))
        self.assertRefused("no instances", lambda: self.load_obj([]))
        # BOM-prefixed valid JSON loads (utf-8-sig decode).
        raw = b"\xef\xbb\xbf" + json.dumps([self.inst()]).encode("utf-8")
        self.assertEqual(len(self.load_raw(raw)), 1)

    def test_entry_shape_refusals(self):
        self.assertRefused("not a JSON object", lambda: self.load_obj([7]))
        self.assertRefused("not a JSON object", lambda: self.load_obj([None]))
        for key in run_official.REQUIRED_INSTANCE_KEYS:
            entry = self.inst()
            entry.pop(key)
            self.assertRefused(f"missing {key!r}",
                               lambda e=entry: self.load_obj([e]))
        # Wrong scalar types per string field (incl. the
        # string-FAIL_TO_PASS char-iteration trap).
        for key in ("instance_id", "repo", "base_commit",
                    "problem_statement", "test_patch"):
            for bad in (7, None, True, ["x"]):
                self.assertRefused("must be a string",
                                   lambda k=key, b=bad: self.load_obj([self.inst(**{k: b})]))
        for bad in ("t1", 7, {"t1": 1}):
            self.assertRefused("must be a list of strings",
                               lambda b=bad: self.load_obj([self.inst(FAIL_TO_PASS=b)]))
        for bad in ([1], [None], [True]):
            self.assertRefused("must be a list of strings",
                               lambda b=bad: self.load_obj([self.inst(PASS_TO_PASS=b)]))

    def test_content_refusals(self):
        for bad in ("", "   ", "\n\t"):
            self.assertRefused("non-empty", lambda b=bad: self.load_obj(
                [self.inst(problem_statement=b)]))
        self.assertRefused("non-empty list", lambda: self.load_obj(
            [self.inst(FAIL_TO_PASS=[])]))
        self.assertRefused("non-empty list", lambda: self.load_obj(
            [self.inst(FAIL_TO_PASS=None)]))
        for bad_list in ([""], ["  "], ["t1", ""]):
            self.assertRefused("only non-empty strings",
                               lambda b=bad_list: self.load_obj(
                                   [self.inst(FAIL_TO_PASS=b)]))
            self.assertRefused("only non-empty strings",
                               lambda b=bad_list: self.load_obj(
                                   [self.inst(PASS_TO_PASS=["t0"] + b)]))

    def test_set_semantics_refusals(self):
        self.assertRefused("duplicate test ids", lambda: self.load_obj(
            [self.inst(FAIL_TO_PASS=["t1", "t1"])]))
        self.assertRefused("duplicate test ids", lambda: self.load_obj(
            [self.inst(PASS_TO_PASS=["t0", "t0"])]))
        self.assertRefused("overlap", lambda: self.load_obj(
            [self.inst(FAIL_TO_PASS=["t1"], PASS_TO_PASS=["t1"])]))
        # Disjoint sets with the same ids in permuted slots load.
        ok = self.load_obj([self.inst(FAIL_TO_PASS=["a", "b"],
                                      PASS_TO_PASS=["c"])])
        self.assertEqual(len(ok), 1)

    def test_instance_id_path_component_refusals(self):
        for bad in ("", ".", "..", "a/b", "../x", "a/", "/abs", "a\\b/x"):
            # "a\\b/x" contains a slash so it is not one
            # component on POSIX either (name != iid).
            self.assertRefused("single path component",
                               lambda b=bad: self.load_obj(
                                   [self.inst(instance_id=b)]), )
        for good in ("demo-1", "a.b_c", "UPPER", "x" * 100):
            self.assertEqual(len(self.load_obj([self.inst(instance_id=good)])), 1)

    def test_repo_slug_and_commit_refusals(self):
        for bad in ("noslash", "a/b/c", "/name", "owner/", "owner//x",
                    "-owner/name", "owner/-name", "./name", "owner/..",
                    "own er/name", "owner/na me", "ownér/name", ""):
            self.assertRefused("owner/name slug",
                               lambda b=bad: self.load_obj([self.inst(repo=b)]))
        for good in ("owner/name", "a-b.c_d/e-f.g_h", "A1/B2"):
            self.assertEqual(len(self.load_obj([self.inst(repo=good)])), 1)
        for bad in ("0123ab", "0123abcg", "g123abc", "0" * 65, "",
                    " 0123abc", "0123abc ", "dead-beef"):
            self.assertRefused("hex commit",
                               lambda b=bad: self.load_obj(
                                   [self.inst(base_commit=b)]))
        for good in ("0123abc", "0" * 7, "0" * 64, "ABCDEF1"):
            self.assertEqual(len(self.load_obj([self.inst(base_commit=good)])), 1)

    def test_duplicate_instance_ids_refused(self):
        pair = [self.inst(), self.inst(problem_statement="other")]
        self.assertRefused("duplicate instance_id",
                           lambda: self.load_obj(pair))
        pair[1] = self.inst(instance_id="demo-2")
        self.assertEqual(len(self.load_obj(pair)), 2)

    def test_error_names_index_and_field(self):
        entries = [self.inst(), self.inst(instance_id="ok-2", repo="bad")]
        self.assertRefused("instance 1", lambda: self.load_obj(entries))
        entries = [self.inst(), self.inst(instance_id="ok-2")]
        entries[1].pop("repo")
        self.assertRefused("instance 1 missing 'repo'",
                           lambda: self.load_obj(entries))


class JobsTests(unittest.TestCase):
    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="bench-official-jobs-"))
        insts = []
        for iid in ("demo-a", "demo-b", "demo-c"):
            insts.append({
                "instance_id": iid,
                "repo": "owner/name",
                "base_commit": "0123abc",
                "problem_statement": "fix it",
                "test_patch": "diff",
                "FAIL_TO_PASS": ["t1"],
                "PASS_TO_PASS": [],
            })
        self.data = self.tmp / "instances.json"
        self.data.write_text(json.dumps(insts), encoding="utf-8")
        self.binary = self.tmp / "autobuild-stub"
        self.binary.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        self.binary.chmod(0o755)
        self.out = self.tmp / "official.json"
        self.work = self.tmp / "work"

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def _argv(self, *extra):
        return [
            "run_official.py", "--data", str(self.data),
            "--binary", str(self.binary), "--out", str(self.out),
            "--work-root", str(self.work), *extra,
        ]

    def _run_main(self, argv, fake):
        from unittest import mock

        with mock.patch.object(run_official, "run_instance", fake):
            with mock.patch.object(run_official.os, "environ",
                                   {**run_official.os.environ,
                                    "AUTOBUILD_API_KEY": "test-key"}):
                with mock.patch.object(run_official.sys, "argv", argv):
                    return run_official.main()

    def test_jobs_rejects_out_of_range(self):
        from unittest import mock

        for bad in ["0", "33", "x", "-1"]:
            with mock.patch.object(run_official.sys, "argv",
                                   self._argv("--jobs", bad)):
                with self.assertRaises(SystemExit):
                    run_official.main()

    def test_jobs_parallel_preserves_order_and_uses_threads(self):
        import threading
        import time

        delays = {"demo-a": 0.30, "demo-b": 0.20, "demo-c": 0.10}
        threads = []

        def fake(inst, args):
            threads.append(threading.current_thread().name)
            time.sleep(delays[inst["instance_id"]])
            return {
                "instance_id": inst["instance_id"], "agent": args.agent,
                "trial": args.trial, "status": "resolved", "resolved": True,
                "agent_seconds": delays[inst["instance_id"]],
                "tool_calls": 1, "prompt_tokens": 1,
                "completion_tokens": 1, "cost_usd": 0.0,
            }

        start = time.monotonic()
        rc = self._run_main(self._argv("--jobs", "3"), fake)
        elapsed = time.monotonic() - start
        self.assertEqual(rc, 0)
        data = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(
            [r["instance_id"] for r in data["records"]],
            ["demo-a", "demo-b", "demo-c"],
        )
        self.assertEqual(data["resolved"], 3)
        self.assertGreater(len(set(threads)), 1)
        self.assertLess(elapsed, 0.55)

    def test_jobs_one_runs_on_calling_thread(self):
        import threading

        threads = []

        def fake(inst, args):
            threads.append(threading.current_thread().name)
            return {
                "instance_id": inst["instance_id"], "agent": args.agent,
                "trial": args.trial, "status": "resolved", "resolved": True,
                "agent_seconds": 0.0, "tool_calls": 1, "prompt_tokens": 1,
                "completion_tokens": 1, "cost_usd": 0.0,
            }

        rc = self._run_main(self._argv("--jobs", "1"), fake)
        self.assertEqual(rc, 0)
        self.assertEqual(len(set(threads)), 1)

    def test_prune_work_removes_dirs_after_persisting(self):
        # --prune-work pins (cycle 791): record() persists
        # the summary BEFORE pruning, so enabling prune can
        # never lose cohort results; without the flag dirs
        # are retained; prune tolerates dirs the instance
        # never created; strict exit still applies.
        import contextlib
        import io

        def fake_create(inst, args):
            wd = args.work_root / inst["instance_id"]
            wd.mkdir(parents=True, exist_ok=True)
            (wd / "marker.txt").write_text("clone\n", encoding="utf-8")
            return {
                "instance_id": inst["instance_id"], "agent": args.agent,
                "trial": args.trial, "status": "resolved", "resolved": True,
                "agent_seconds": 0.0, "tool_calls": 1, "prompt_tokens": 1,
                "completion_tokens": 1, "cost_usd": 0.0,
            }

        def fake_none(inst, args):
            # Same record as fake_create but creates no dirs.
            return {
                "instance_id": inst["instance_id"], "agent": args.agent,
                "trial": args.trial, "status": "resolved", "resolved": True,
                "agent_seconds": 0.0, "tool_calls": 1, "prompt_tokens": 1,
                "completion_tokens": 1, "cost_usd": 0.0,
            }

        def run_captured(argv, fake):
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = self._run_main(argv, fake)
            return rc, buf.getvalue()

        # Prune on: dirs removed, records persisted, banner printed.
        rc, out_text = run_captured(self._argv("--prune-work"), fake_create)
        self.assertEqual(rc, 0)
        data = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(len(data["records"]), 3)
        for iid in ("demo-a", "demo-b", "demo-c"):
            self.assertFalse((self.work / iid).exists(), iid)
        self.assertEqual(out_text.count("pruned work dir"), 3)

        # Prune off: dirs retained.
        rc, _ = run_captured(self._argv(), fake_create)
        self.assertEqual(rc, 0)
        for iid in ("demo-a", "demo-b", "demo-c"):
            self.assertTrue((self.work / iid / "marker.txt").exists(), iid)

        # Missing dirs tolerated (ignore_errors), still rc 0.
        rc, out_text = run_captured(
            self._argv("--prune-work"), fake_none)
        self.assertEqual(rc, 0)
        self.assertEqual(out_text.count("pruned work dir"), 3)

        # Strict failure still exits 1 after pruning+persisting.
        def fake_fail(inst, args):
            rec = fake_create(inst, args)
            if inst["instance_id"] == "demo-b":
                rec["resolved"] = False
                rec["status"] = "failed"
            return rec

        rc, _ = run_captured(
            self._argv("--prune-work", "--strict"), fake_fail)
        self.assertEqual(rc, 1)
        data = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(len(data["records"]), 3)
        for iid in ("demo-a", "demo-b", "demo-c"):
            self.assertFalse((self.work / iid).exists(), iid)

    def test_headline_counts_reasoning_dropped_runs(self):
        # Degraded-run visibility in the official headline
        # (cycle 596): summary counts dropped runs and the
        # resolved line names them when > 0.
        import contextlib
        import io

        def fake(inst, args):
            return {
                "instance_id": inst["instance_id"], "agent": args.agent,
                "trial": args.trial, "status": "resolved", "resolved": True,
                "agent_seconds": 0.0, "tool_calls": 1, "prompt_tokens": 1,
                "completion_tokens": 1, "cost_usd": 0.0,
                "reasoning_dropped": inst["instance_id"] == "demo-b",
            }

        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            rc = self._run_main(self._argv("--jobs", "1"), fake)
        self.assertEqual(rc, 0)
        self.assertIn("reasoning dropped in 1 run(s)", buf.getvalue())
        data = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(data["reasoning_dropped_runs"], 1)


class PerfMetricsAlternatePinTests(unittest.TestCase):
    """perf_metrics alternate-agent pins (cycle 739): the
    shared perf-line fields agree with run_bench.parse_perf
    (cycle 626 net), but the alternate agent's single
    'tokens used' total is perf_metrics-only accounting:
    last report wins, comma grouping stripped, newline
    form accepted, absent report reads 0 (never the
    prompt+completion sum), and tool_errors counts ERROR:
    occurrences. Mixed outputs keep the two accounting
    channels independent."""

    def metrics(self, out):
        return run_official.perf_metrics(out)

    def test_tokens_used_last_wins_and_commas_stripped(self):
        m = self.metrics("tokens used\n1,234\nnoise\ntokens used\n5,678,901\n")
        self.assertEqual(m["total_tokens_reported"], 5678901)
        m = self.metrics("tokens used 42")
        self.assertEqual(m["total_tokens_reported"], 42)
        m = self.metrics("tokens used\n42")
        self.assertEqual(m["total_tokens_reported"], 42)

    def test_tokens_used_absent_and_malformed(self):
        self.assertEqual(self.metrics("nothing here")
                         ["total_tokens_reported"], 0)
        self.assertEqual(self.metrics("tokens used")
                         ["total_tokens_reported"], 0)
        self.assertEqual(self.metrics("tokens used\n")
                         ["total_tokens_reported"], 0)
        # Trailing comma is captured then stripped by replace.
        self.assertEqual(self.metrics("tokens used 42,")
                         ["total_tokens_reported"], 42)
        # Digits must follow the label (whitespace only apart).
        self.assertEqual(self.metrics("tokens used: 42")
                         ["total_tokens_reported"], 0)

    def test_perf_line_does_not_feed_total_reported(self):
        out = ("perf 9ms · tools 3 · provider http · tok 100+50 $0.25 "
               "cached 7 reasoning 2")
        m = self.metrics(out)
        self.assertEqual(m["prompt_tokens"], 100)
        self.assertEqual(m["completion_tokens"], 50)
        self.assertEqual(m["total_tokens_reported"], 0)

    def test_mixed_channels_independent(self):
        out = ("perf 9ms · tools 3 · provider http · tok 100+50 $0.25\n"
               "tokens used\n999\n")
        m = self.metrics(out)
        self.assertEqual(m["prompt_tokens"], 100)
        self.assertEqual(m["total_tokens_reported"], 999)
        self.assertEqual(m["tool_calls"], 3)

    def test_tool_errors_counted(self):
        m = self.metrics("ERROR: one\nok\nERROR: two ERROR: three")
        self.assertEqual(m["tool_errors"], 3)
        self.assertEqual(self.metrics("clean")["tool_errors"], 0)


class PerfMetricsTests(unittest.TestCase):
    def test_reasoning_captured_after_cached_segment(self):
        # Same current-format fix as run_bench (cycle 593):
        # official perf_metrics never captured reasoning.
        out = ("noise\nperf 123ms · tools 4 · provider http · "
               "tok 100+50 $0.0000 cached 20 reasoning 7\n")
        m = run_official.perf_metrics(out)
        self.assertEqual(m["reasoning_tokens"], 7)
        self.assertEqual(m["prompt_tokens"], 100)
        self.assertEqual(m["tool_calls"], 4)

    def test_reasoning_dropped_suffix_tolerated(self):
        out = ("perf 123ms · tools 4 · provider http · "
               "tok 100+50 $0.0000 cached 20 reasoning 7 · reasoning=dropped\n")
        self.assertEqual(run_official.perf_metrics(out)["reasoning_tokens"], 7)

    def test_no_perf_line_defaults_zero(self):
        m = run_official.perf_metrics("nothing here\n")
        self.assertEqual(m["reasoning_tokens"], 0)
        self.assertEqual(m["tool_calls"], 0)

    def test_reasoning_dropped_captured(self):
        # Degraded-run visibility in official records
        # (cycle 594): drop suffix captures as a boolean.
        out = ("perf 123ms · tools 4 · provider http · "
               "tok 100+50 $0.0000 cached 20 reasoning 7 · reasoning=dropped\n")
        self.assertTrue(run_official.perf_metrics(out)["reasoning_dropped"])
        out = ("perf 123ms · tools 4 · provider http · "
               "tok 100+50 $0.0000 cached 20 reasoning 7\n")
        self.assertFalse(run_official.perf_metrics(out)["reasoning_dropped"])


class OfficialMainGuardTests(unittest.TestCase):
    """run_official.main() guard pins (cycle 722): the
    cohort runner's pre-flight chain refuses by name before
    any instance work - unknown --instances ids, missing API
    key (rc 2 BLOCKED), missing/non-executable agent binary,
    missing alternate agent on PATH, missing git, blank or
    spaced AUTOBUILD_MODEL, output-is-directory, uncreatable
    output parent / work root - plus argparse positive-int
    validators and strict exit semantics on a fake-instance
    happy path. Flag-combination and jobs refusals live in
    JobsTests; load_instances rules in cycle 712."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="official-main-"))
        insts = []
        for iid in ("demo-a", "demo-b"):
            insts.append({
                "instance_id": iid, "repo": "owner/name",
                "base_commit": "0123abc",
                "problem_statement": "fix it",
                "test_patch": "diff", "FAIL_TO_PASS": ["t1"],
                "PASS_TO_PASS": [],
            })
        self.data = self.tmp / "instances.json"
        self.data.write_text(json.dumps(insts), encoding="utf-8")
        self.binary = self.tmp / "autobuild-stub"
        self.binary.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        self.binary.chmod(0o755)
        self.out = self.tmp / "official.json"
        self.work = self.tmp / "work"

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def argv(self, *extra, binary=None, out=None):
        return ["run_official.py", "--data", str(self.data),
                "--binary", str(binary or self.binary),
                "--out", str(out or self.out),
                "--work-root", str(self.work), *extra]

    def run_main(self, argv, env_extra=None, fake=None, which=None):
        from unittest import mock

        env = {**run_official.os.environ,
               "AUTOBUILD_API_KEY": "test-key"}
        env.pop("AUTOBUILD_MODEL", None)
        if env_extra:
            env.update(env_extra)
        ctxs = [mock.patch.object(run_official.os, "environ", env),
                mock.patch.object(run_official.sys, "argv", argv)]
        if fake is not None:
            ctxs.append(mock.patch.object(run_official, "run_instance", fake))
        if which is not None:
            ctxs.append(mock.patch.object(run_official.shutil, "which", which))
        for c in ctxs:
            c.start()
        try:
            return run_official.main()
        finally:
            for c in reversed(ctxs):
                c.stop()

    def assertMainRefused(self, needle, argv, **kw):
        with self.assertRaises(SystemExit) as cm:
            self.run_main(argv, **kw)
        self.assertIn(needle, str(cm.exception))

    def test_argparse_positive_ints_and_choices(self):
        for flag in ("--max-turns", "--trial", "--timeout",
                     "--setup-timeout", "--eval-timeout"):
            for bad in ("0", "-1", "x"):
                with self.assertRaises(SystemExit) as cm:
                    self.run_main(self.argv(flag, bad))
                self.assertEqual(cm.exception.code, 2, (flag, bad))
        with self.assertRaises(SystemExit) as cm:
            self.run_main(self.argv("--agent", "bogus"))
        self.assertEqual(cm.exception.code, 2)
        with self.assertRaises(SystemExit) as cm:
            self.run_main(self.argv("--jobs", "0"))
        self.assertEqual(cm.exception.code, 2)

    def test_unknown_instances_refused_by_name(self):
        self.assertMainRefused(
            "unknown instance id(s) in --instances: ['nope']",
            self.argv("--instances", "demo-a", "nope"))
        self.assertMainRefused(
            "unknown instance id(s) in --instances: ['zzz', 'aaa']",
            self.argv("--instances", "zzz", "aaa"))

    def test_missing_api_key_blocks_rc2(self):
        import contextlib
        import io

        from unittest import mock

        env = {k: v for k, v in run_official.os.environ.items()
               if k != "AUTOBUILD_API_KEY"}
        buf = io.StringIO()
        with mock.patch.object(run_official.os, "environ", env), \
             mock.patch.object(run_official.sys, "argv", self.argv()), \
             contextlib.redirect_stdout(buf):
            rc = run_official.main()
        self.assertEqual(rc, 2)
        self.assertIn("BLOCKED: AUTOBUILD_API_KEY not set", buf.getvalue())
        self.assertFalse(self.out.exists())

    def test_binary_git_and_model_guards(self):
        self.assertMainRefused(
            "agent binary not executable",
            self.argv(binary=self.tmp / "missing"))
        self.assertMainRefused(
            "agent binary not executable",
            self.argv(binary=self.tmp))  # directory
        nonexec = self.tmp / "plain-file"
        nonexec.write_text("x", encoding="utf-8")
        nonexec.chmod(0o644)
        self.assertMainRefused(
            "agent binary not executable",
            self.argv(binary=nonexec))
        import shutil as _sh

        def no_git(name, path=None):
            return None if name == "git" else _sh.which(name, path=path)

        self.assertMainRefused(
            "git not found on PATH", self.argv(), which=no_git)
        self.assertMainRefused(
            "empty model", self.argv(),
            env_extra={"AUTOBUILD_MODEL": "  "})
        self.assertMainRefused(
            "malformed model", self.argv(),
            env_extra={"AUTOBUILD_MODEL": "a b"})
        self.assertMainRefused(
            "malformed model", self.argv(),
            env_extra={"AUTOBUILD_MODEL": "a\tb"})

    def test_out_and_workroot_guards(self):
        self.assertMainRefused(
            "output path is a directory",
            self.argv(out=self.tmp))
        blocker = self.tmp / "afile"
        blocker.write_text("x", encoding="utf-8")
        self.assertMainRefused(
            "cannot create output directory",
            self.argv(out=blocker / "sub" / "official.json"))
        # Work root uncreatable while out parent is fine.
        self.assertMainRefused(
            "cannot create work root",
            ["run_official.py", "--data", str(self.data),
             "--binary", str(self.binary), "--out", str(self.out),
             "--work-root", str(blocker / "work")])

    def test_official_final_write_failure_propagates(self):
        # Final-write failure pin (cycle 812 supplement):
        # the closing summary write_atomic is unwrapped in
        # the official runner too - succeed per record,
        # fail on the final write, and the completed
        # records are still persisted incrementally.
        from unittest import mock

        def fake(inst, args):
            return {
                "instance_id": inst["instance_id"],
                "agent": args.agent, "trial": args.trial,
                "status": "resolved", "resolved": True,
                "agent_seconds": 0.0, "tool_calls": 1,
                "prompt_tokens": 1, "completion_tokens": 1,
                "cost_usd": 0.0,
            }

        real_write = run_official.write_atomic
        calls = []

        def flaky_write(path, text):
            calls.append(path.name)
            if len(calls) == 3:  # 2 record writes + final summary
                raise OSError("final write boom")
            return real_write(path, text)

        with mock.patch.object(run_official, "write_atomic", flaky_write):
            with self.assertRaises(OSError) as cm:
                self.run_main(self.argv(), fake=fake)
        self.assertIn("final write boom", str(cm.exception))
        self.assertEqual(len(calls), 3)
        doc = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual([r["instance_id"] for r in doc["records"]],
                         ["demo-a", "demo-b"])

    def test_official_cohort_write_failure_propagates(self):
        # Official write-failure pin (cycle 811): record()'s
        # incremental write_atomic is unwrapped in the
        # official runner too - with a read-only output dir
        # the PermissionError propagates raw out of main()
        # after the first instance completes (the startup
        # mkdir probe passes because the dir exists; only
        # the write fails). Mirrors cycles 802/803 for the
        # local runner and this runner's startup probes.
        import os

        readonly = self.tmp / "readonly"
        readonly.mkdir()
        os.chmod(readonly, 0o555)
        out_path = readonly / "official.json"

        def fake(inst, args):
            return {
                "instance_id": inst["instance_id"],
                "agent": args.agent, "trial": args.trial,
                "status": "resolved", "resolved": True,
                "agent_seconds": 0.0, "tool_calls": 1,
                "prompt_tokens": 1, "completion_tokens": 1,
                "cost_usd": 0.0,
            }

        try:
            with self.assertRaises(PermissionError):
                self.run_main(self.argv(out=out_path), fake=fake)
        finally:
            os.chmod(readonly, 0o755)
        self.assertFalse(out_path.exists())

    def test_cohort_write_failure_propagates_oserror(self):
        # Cohort write-failure pin (cycle 803): record()'s
        # incremental write_atomic is unwrapped in the
        # official runner too - with a read-only output
        # dir the PermissionError propagates raw out of
        # main() after the first instance completes (the
        # startup mkdir probe passes because the dir
        # exists; only the write fails). Mirrors the local
        # runner pin at cycle 802.
        import os

        readonly = self.tmp / "readonly"
        readonly.mkdir()
        os.chmod(readonly, 0o555)
        out_path = readonly / "official.json"

        def fake(inst, args):
            return {
                "instance_id": inst["instance_id"],
                "agent": args.agent, "trial": args.trial,
                "status": "resolved", "resolved": True,
                "agent_seconds": 0.0, "tool_calls": 1,
                "prompt_tokens": 1, "completion_tokens": 1,
                "cost_usd": 0.0,
            }

        try:
            with self.assertRaises(PermissionError):
                self.run_main(self.argv(out=out_path), fake=fake)
        finally:
            os.chmod(readonly, 0o755)
        self.assertFalse(out_path.exists())

    def test_keyboard_interrupt_keeps_completed_records(self):
        # Incremental persistence pin (cycle 794): record()
        # write_atomically persists the summary after EVERY
        # instance, so a KeyboardInterrupt mid-cohort (a
        # BaseException the per-instance isolation does not
        # catch) loses only the in-flight instance, never
        # the completed records. Pinned: interrupt on the
        # second instance propagates, and the output file
        # already holds exactly the first record.
        def fake(inst, args):
            if inst["instance_id"] == "demo-b":
                raise KeyboardInterrupt
            return {
                "instance_id": inst["instance_id"],
                "agent": args.agent, "trial": args.trial,
                "status": "resolved", "resolved": True,
                "agent_seconds": 0.0, "tool_calls": 1,
                "prompt_tokens": 1, "completion_tokens": 1,
                "cost_usd": 0.0,
            }

        import contextlib
        import io

        with contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(KeyboardInterrupt):
                self.run_main(self.argv(), fake=fake)
        doc = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(len(doc["records"]), 1)
        self.assertEqual(doc["records"][0]["instance_id"], "demo-a")
        self.assertEqual(doc["instances"], 1)
        self.assertEqual(doc["resolved"], 1)

    def test_parallel_keyboard_interrupt_cancels_pending(self):
        # Parallel interrupt pin (cycle 795 supplement):
        # with --jobs 2, a KeyboardInterrupt surfacing from
        # a worker through fut.result() takes the
        # shutdown(wait=False, cancel_futures=True) path
        # and re-raises; records already completed on the
        # main thread stay persisted.
        import contextlib
        import io
        import time

        def fake(inst, args):
            iid = inst["instance_id"]
            if iid == "demo-a":
                time.sleep(0.05)
            elif iid == "demo-b":
                time.sleep(0.3)
                raise KeyboardInterrupt
            return {
                "instance_id": iid, "agent": args.agent,
                "trial": args.trial, "status": "resolved",
                "resolved": True, "agent_seconds": 0.0,
                "tool_calls": 1, "prompt_tokens": 1,
                "completion_tokens": 1, "cost_usd": 0.0,
            }

        with contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(KeyboardInterrupt):
                self.run_main(self.argv("--jobs", "2"), fake=fake)
        doc = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual([r["instance_id"] for r in doc["records"]],
                         ["demo-a"])
        self.assertEqual(doc["instances"], 1)
        self.assertEqual(doc["resolved"], 1)

    def test_run_one_exception_isolates_and_redacts(self):
        # Per-instance isolation pins (cycle 793): an
        # unexpected run_instance exception must record an
        # infra_fail (stage=exception) record with the
        # key-redacted, 1500-char-truncated tail and let
        # the cohort continue - the summary writes only at
        # the end, so an uncaught exception would lose
        # every record collected so far.
        import contextlib
        import io

        def fake(inst, args):
            if inst["instance_id"] == "demo-a":
                raise RuntimeError("boom test-key " + "x" * 2000)
            return {
                "instance_id": inst["instance_id"],
                "agent": args.agent, "trial": args.trial,
                "status": "resolved", "resolved": True,
                "agent_seconds": 0.0, "tool_calls": 1,
                "prompt_tokens": 1, "completion_tokens": 1,
                "cost_usd": 0.0,
            }

        with contextlib.redirect_stdout(io.StringIO()):
            rc = self.run_main(self.argv(), fake=fake)
        self.assertEqual(rc, 0)
        doc = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(doc["instances"], 2)
        self.assertEqual(doc["infra_fail"], 1)
        self.assertEqual(doc["resolved"], 1)
        recs = {r["instance_id"]: r for r in doc["records"]}
        bad = recs["demo-a"]
        self.assertEqual(bad["status"], "infra_fail")
        self.assertEqual(bad["stage"], "exception")
        self.assertEqual(bad["trial"], 1)
        self.assertEqual(bad["agent"], "autobuild")
        # Tail is the exception text, key-redacted and
        # truncated to its last 1500 chars.
        self.assertEqual(len(bad["tail"]), 1500)
        self.assertEqual(bad["tail"], "x" * 1500)
        self.assertNotIn("test-key", bad["tail"])
        self.assertEqual(recs["demo-b"]["status"], "resolved")

        # Short exception: redaction (not truncation) is
        # what keeps the key out of the tail.
        def fake_short(inst, args):
            if inst["instance_id"] == "demo-a":
                raise RuntimeError("short test-key leak")
            return {
                "instance_id": inst["instance_id"],
                "agent": args.agent, "trial": args.trial,
                "status": "resolved", "resolved": True,
                "agent_seconds": 0.0, "tool_calls": 1,
                "prompt_tokens": 1, "completion_tokens": 1,
                "cost_usd": 0.0,
            }

        with contextlib.redirect_stdout(io.StringIO()):
            rc = self.run_main(self.argv(), fake=fake_short)
        self.assertEqual(rc, 0)
        doc = json.loads(self.out.read_text(encoding="utf-8"))
        bad = {r["instance_id"]: r for r in doc["records"]}["demo-a"]
        self.assertEqual(bad["tail"], "RuntimeError: short *** leak")

        # Strict mode: an infra_fail record is unresolved,
        # so the cohort exits 1.
        with contextlib.redirect_stdout(io.StringIO()):
            rc = self.run_main(self.argv("--strict"), fake=fake)
        self.assertEqual(rc, 1)

    def test_summary_totals_rounding_and_exclusions(self):
        # Summary totals pins (cycle 792 supplement): the
        # happy-path test asserts total_tokens on uniform
        # records; pinned here are the aggregation edges -
        # seconds round half-even to 1dp (2.25 -> 2.2),
        # cost rounds to 6dp, total_tokens sums only
        # prompt+completion (a reported-total field on the
        # record is excluded), resolved counts by
        # truthiness (1 counts), infra_fail counts by exact
        # status, reasoning_dropped_runs counts truthy
        # flags, and missing metric fields default to zero
        # without crashing the summary.
        import contextlib
        import io

        def fake(inst, args):
            base = {
                "instance_id": inst["instance_id"],
                "agent": args.agent, "trial": args.trial,
                "status": "resolved", "resolved": True,
                "agent_seconds": 0.0, "tool_calls": 1,
                "prompt_tokens": 1, "completion_tokens": 1,
                "cost_usd": 0.0,
            }
            if inst["instance_id"] == "demo-a":
                base.update({
                    "agent_seconds": 2.25, "prompt_tokens": 10,
                    "completion_tokens": 5, "cost_usd": 0.1234567,
                    "total_tokens_reported": 999999,
                    "reasoning_dropped": True,
                })
            else:
                base.update({"resolved": 1, "status": "infra_fail"})
            return base

        with contextlib.redirect_stdout(io.StringIO()):
            rc = self.run_main(self.argv(), fake=fake)
        self.assertEqual(rc, 0)
        doc = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(doc["instances"], 2)
        self.assertEqual(doc["resolved"], 2)  # True and 1 both count
        self.assertEqual(doc["infra_fail"], 1)
        self.assertEqual(doc["total_seconds"], 2.2)  # round-half-even 1dp
        self.assertEqual(doc["total_tokens"], 17)  # reported-total excluded
        self.assertEqual(doc["total_cost_usd"], 0.123457)  # 6dp rounding
        self.assertEqual(doc["reasoning_dropped_runs"], 1)

        # Missing metric fields default to zero.
        def fake_minimal(inst, args):
            return {
                "instance_id": inst["instance_id"],
                "agent": args.agent, "trial": args.trial,
                "status": "resolved", "resolved": True,
            }

        with contextlib.redirect_stdout(io.StringIO()):
            rc = self.run_main(self.argv(), fake=fake_minimal)
        self.assertEqual(rc, 0)
        doc = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(doc["total_seconds"], 0.0)
        self.assertEqual(doc["total_tokens"], 0)
        self.assertEqual(doc["total_cost_usd"], 0.0)
        self.assertEqual(doc["reasoning_dropped_runs"], 0)

    def test_happy_path_and_strict_semantics(self):
        seen = []

        def fake(inst, args):
            seen.append(inst["instance_id"])
            return {
                "instance_id": inst["instance_id"],
                "agent": args.agent, "trial": args.trial,
                "status": "resolved", "resolved": True,
                "agent_seconds": 1.5, "tool_calls": 2,
                "prompt_tokens": 10, "completion_tokens": 5,
                "cost_usd": 0.25,
            }

        import contextlib
        import io

        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            rc = self.run_main(self.argv(), fake=fake)
        self.assertEqual(rc, 0)
        self.assertEqual(seen, ["demo-a", "demo-b"])
        self.assertIn("resolved 2/2 (100%", buf.getvalue())
        doc = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(doc["instances"], 2)
        self.assertEqual(doc["resolved"], 2)
        self.assertEqual(doc["total_tokens"], 30)
        # Subset filter runs only the named instance.
        seen.clear()
        with contextlib.redirect_stdout(io.StringIO()):
            rc = self.run_main(self.argv("--instances", "demo-b"),
                               fake=fake)
        self.assertEqual(rc, 0)
        self.assertEqual(seen, ["demo-b"])
        # Unresolved + --strict exits 1; without strict exits 0.
        def fake_fail(inst, args):
            return {
                "instance_id": inst["instance_id"],
                "agent": args.agent, "trial": args.trial,
                "status": "unresolved", "resolved": False,
                "agent_seconds": 1.0, "tool_calls": 1,
                "prompt_tokens": 1, "completion_tokens": 1,
                "cost_usd": 0.0,
            }

        with contextlib.redirect_stdout(io.StringIO()):
            rc = self.run_main(self.argv("--instances", "demo-a"),
                               fake=fake_fail)
        self.assertEqual(rc, 0)
        with contextlib.redirect_stdout(io.StringIO()):
            rc = self.run_main(
                self.argv("--instances", "demo-a", "--strict"),
                fake=fake_fail)
        self.assertEqual(rc, 1)


class RepairImportsPinTests(unittest.TestCase):
    """_repair_imports pins (cycle 732): candidate selection
    (top-3 sorted dirs with __init__.py, skip-names excluded),
    probe/install loop bounded at 3 passes, install only on
    a clean 'No module named X' with a safe module charset,
    note text and join, install failure ignored (note kept),
    and probe invocation shape."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="repair-imports-"))
        self.repo = self.tmp / "repo"
        self.repo.mkdir()

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def pkg(self, name, init=True):
        d = self.repo / name
        d.mkdir(parents=True, exist_ok=True)
        if init:
            (d / "__init__.py").write_text("", encoding="utf-8")
        return d

    def scripted_run(self, probe_results):
        """probe_results: list of (rc, out) consumed in order;
        install calls (cmd[0] != py probe) return (0, '')."""
        from unittest import mock

        calls = []

        def fake(cmd, cwd=None, timeout=None, **kw):
            calls.append((list(cmd), cwd, timeout))
            if len(cmd) >= 3 and cmd[1] == "-c":
                return probe_results.pop(0)
            return (0, "")

        return fake, calls

    def test_candidate_selection_top3_sorted_skip_names(self):
        for name in ("zeta", "alpha", "mid", "beta", "gamma"):
            self.pkg(name)
        for skip in ("tests", "test", "docs", "doc", "scripts", "examples"):
            self.pkg(skip)
        self.pkg("noinit", init=False)
        fake, calls = self.scripted_run([(0, "")] * 3)
        from unittest import mock

        with mock.patch.object(run_official, "run", fake):
            notes = run_official._repair_imports(
                "py", self.repo, ["py", "-m", "pip", "install"], 60)
        self.assertEqual(notes, "")
        probed = [c[0][2] for c in calls]
        self.assertEqual(probed,
                         ["import alpha", "import beta", "import gamma"])
        for _cmd, cwd, timeout in calls:
            self.assertEqual(cwd, self.repo)
            self.assertEqual(timeout, 120)

    def test_missing_dep_installed_then_reprobe_clean(self):
        self.pkg("pkgone")
        fake, calls = self.scripted_run([
            (1, "ModuleNotFoundError: No module named 'foo'"),
            (0, ""),  # second-pass probe now clean
        ])
        from unittest import mock

        with mock.patch.object(run_official, "run", fake):
            notes = run_official._repair_imports(
                "py", self.repo, ["py", "-m", "pip", "install"], 60)
        self.assertEqual(notes, "installed missing dep foo for import pkgone")
        installs = [c for c in calls if c[0][1] == "-m"]
        self.assertEqual(installs[0][0], ["py", "-m", "pip", "install", "foo"])
        self.assertEqual(installs[0][2], 60)

    def test_persistent_missing_installs_each_pass_bounded(self):
        self.pkg("pkgone")
        fake, calls = self.scripted_run(
            [(1, "No module named 'foo'")] * 3)
        from unittest import mock

        with mock.patch.object(run_official, "run", fake):
            notes = run_official._repair_imports(
                "py", self.repo, ["inst"], 60)
        self.assertEqual(
            notes,
            "installed missing dep foo for import pkgone; "
            "installed missing dep foo for import pkgone; "
            "installed missing dep foo for import pkgone")
        installs = [c for c in calls if c[0][0] == "inst"]
        self.assertEqual(len(installs), 3)

    def test_no_install_without_named_module(self):
        self.pkg("pkgone")
        from unittest import mock

        for out in ("ImportError: boom",
                    "No module named 'foo; rm -rf'",
                    "No module named 'foo bar'",
                    "SyntaxError: bad"):
            fake, calls = self.scripted_run([(1, out)])
            with mock.patch.object(run_official, "run", fake):
                notes = run_official._repair_imports(
                    "py", self.repo, ["inst"], 60)
            self.assertEqual(notes, "", out)
            self.assertEqual([c for c in calls if c[0][0] == "inst"], [], out)

    def test_dashed_module_name_installs_and_install_failure_kept(self):
        self.pkg("pkgone")
        calls = []

        def fake(cmd, cwd=None, timeout=None, **kw):
            calls.append(list(cmd))
            if len(cmd) >= 3 and cmd[1] == "-c":
                # Fail once with the dashed dep, then clean.
                probes = [c for c in calls if len(c) >= 3 and c[1] == "-c"]
                if len(probes) == 1:
                    return (1, "No module named 'foo-bar'")
                return (0, "")
            return (1, "install failed")  # install rc ignored

        from unittest import mock

        with mock.patch.object(run_official, "run", fake):
            notes = run_official._repair_imports(
                "py", self.repo, ["inst"], 60)
        self.assertEqual(
            notes, "installed missing dep foo-bar for import pkgone")
        self.assertIn(["inst", "foo-bar"], calls)


class MakeVenvPinTests(unittest.TestCase):
    """make_venv mode-selection pins (cycle 733): uv-first
    creation with editable-preferred install, regular+
    PYTHONPATH fallback, dual-failure none mode with
    combined tail, stdlib-venv fallback when uv is absent,
    and _repair_imports hand-off (prefix per tool) with its
    note spliced into the tail. Scripted run() stand-in
    records every invocation."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="make-venv-"))
        self.venv = self.tmp / "venv"
        self.repo = self.tmp / "repo"
        self.repo.mkdir()
        self.py = str(self.venv / "bin" / "python")

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def scripted(self, results):
        from unittest import mock

        calls = []

        def fake(cmd, timeout=None, **kw):
            calls.append((list(cmd), timeout))
            return results.pop(0)

        return fake, calls

    def run_make(self, results, has_uv=True, timeout=77):
        from unittest import mock

        fake, calls = self.scripted(list(results))
        with mock.patch.object(run_official, "run", fake), \
             mock.patch.object(run_official.shutil, "which",
                               lambda name: "/usr/bin/uv" if has_uv and name == "uv" else None), \
             mock.patch.object(run_official, "_repair_imports",
                               return_value="repair-note") as repair:
            out = run_official.make_venv(self.venv, self.repo, timeout)
        return out, calls, repair

    def test_uv_editable_success(self):
        (ok, tail, mode), calls, repair = self.run_make(
            [(0, "venv-ok"), (0, "install-ok")])
        self.assertTrue(ok)
        self.assertEqual(mode, "editable")
        self.assertEqual(
            calls[0][0],
            ["uv", "venv", str(self.venv), "--python", "3.10", "--clear"])
        self.assertEqual(calls[0][1], 300)
        self.assertEqual(
            calls[1][0],
            ["uv", "pip", "install", "--python", self.py,
             "-e", str(self.repo), "pytest"])
        self.assertEqual(calls[1][1], 77)
        self.assertTrue(tail.endswith("[import repair] repair-note"))
        self.assertEqual(repair.call_args[0][2],
                         ["uv", "pip", "install", "--python", self.py])

    def test_uv_venv_failure(self):
        (ok, tail, mode), calls, repair = self.run_make(
            [(1, "boom")])
        self.assertFalse(ok)
        self.assertEqual(mode, "none")
        self.assertTrue(tail.startswith("uv venv failed:\nboom"))
        self.assertEqual(len(calls), 1)
        repair.assert_not_called()

    def test_uv_editable_fallback_regular(self):
        (ok, tail, mode), calls, _repair = self.run_make(
            [(0, ""), (1, "editable unsupported"), (0, "regular-ok")])
        self.assertTrue(ok)
        self.assertEqual(mode, "regular+PYTHONPATH")
        self.assertEqual(
            calls[2][0],
            ["uv", "pip", "install", "--python", self.py,
             str(self.repo), "pytest"])
        self.assertIn("regular-ok", tail)

    def test_uv_both_installs_fail(self):
        (ok, tail, mode), _c, repair = self.run_make(
            [(0, ""), (1, "e1"), (2, "e2")])
        self.assertFalse(ok)
        self.assertEqual(mode, "none")
        self.assertIn("[fallback regular install]", tail)
        self.assertTrue(tail.endswith("e2"))
        repair.assert_not_called()

    def test_stdlib_venv_fallback_path(self):
        (ok, tail, mode), calls, repair = self.run_make(
            [(0, "venv-ok"), (0, "install-ok")], has_uv=False)
        self.assertTrue(ok)
        self.assertEqual(mode, "editable")
        self.assertEqual(calls[0][0][:3],
                         [sys.executable, "-m", "venv"])
        self.assertEqual(
            calls[1][0],
            [self.py, "-m", "pip", "install", "-e", str(self.repo), "pytest"])
        self.assertEqual(repair.call_args[0][2],
                         [self.py, "-m", "pip", "install"])

    def test_stdlib_venv_creation_failure(self):
        (ok, tail, mode), calls, _r = self.run_make(
            [(1, "no venv module")], has_uv=False)
        self.assertFalse(ok)
        self.assertEqual(mode, "none")
        self.assertTrue(tail.startswith("venv failed:\nno venv module"))
        self.assertEqual(len(calls), 1)


class RunInstanceStagePinTests(unittest.TestCase):
    """run_instance early-stage pins (cycle 734): clone
    failure, venv setup failure, agent timeout/exit status,
    patch capture + bounded storage, empty-patch and
    apply-failure unresolved exits, and the tamper-surface
    stop - all with a scripted run() stand-in recording the
    exact command sequence, plus agent env composition
    (venv PATH first, PYTHONPATH=repo, NO_COLOR, max
    turns) and prompt contents. Eval-stage verdict logic
    beyond the tamper stop is out of scope here."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="run-instance-"))
        self.work = self.tmp / "work"
        self.inst = {
            "instance_id": "demo-1", "repo": "owner/name",
            "base_commit": "0123abc",
            "problem_statement": "fix the bug",
            "test_patch": ("diff --git a/tests/test_x.py "
                           "b/tests/test_x.py\n+x\n"),
            "FAIL_TO_PASS": ["t1"], "PASS_TO_PASS": [],
        }
        (self.work / "demo-1" / "repo" / ".git").mkdir(parents=True)

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def args(self, **kw):
        import types

        base = dict(work_root=self.work, agent="autobuild",
                    binary="stub-bin", timeout=60, max_turns=15,
                    trial=2, setup_timeout=900, eval_timeout=300)
        base.update(kw)
        return types.SimpleNamespace(**base)

    def scripted_run(self, patch="", clone_rc=0, apply_rc=0):
        calls = []

        def fake(cmd, cwd=None, timeout=None, **kw):
            calls.append(list(cmd))
            joined = " ".join(cmd)
            if "clone" in joined:
                return (clone_rc, "clone-out")
            if "diff" in joined and "--cached" in joined:
                return (0, patch)
            if "apply" in joined:
                return (apply_rc, "apply-out")
            return (0, "")

        return fake, calls

    def run_inst(self, fake, venv_ok=True, agent=None, with_clone=True):
        from unittest import mock

        if not with_clone:
            import shutil

            shutil.rmtree(self.work / "demo-1" / "repo" / ".git")
        with mock.patch.object(run_official, "run", fake), \
             mock.patch.object(run_official, "make_venv",
                               return_value=(venv_ok, "venv-tail", "editable")), \
             mock.patch.object(run_official, "run_autobuild",
                               agent or (lambda *a, **k: (0, "agent-out"))):
            return run_official.run_instance(self.inst, self.args())

    def test_clone_failure_infra(self):
        fake, calls = self.scripted_run(clone_rc=1)
        rec = self.run_inst(fake, with_clone=False)
        self.assertEqual(rec["status"], "infra_fail")
        self.assertEqual(rec["stage"], "clone")
        self.assertEqual(rec["tail"], "clone-out")
        self.assertEqual(len(calls), 1)
        self.assertIn("--filter=blob:none", calls[0])

    def test_setup_failure_infra(self):
        fake, calls = self.scripted_run()
        rec = self.run_inst(fake, venv_ok=False)
        self.assertEqual(rec["status"], "infra_fail")
        self.assertEqual(rec["stage"], "setup")
        self.assertEqual(rec["tail"], "venv-tail")
        self.assertEqual(rec["setup_mode"], "editable")
        joined = [" ".join(c) for c in calls]
        self.assertTrue(any("checkout" in j for j in joined))
        self.assertFalse(any("diff" in j for j in joined))

    def test_empty_patch_unresolved_and_call_order(self):
        seen = {}

        def agent(binary, repo, prompt, env, timeout):
            seen["env"] = env
            seen["prompt"] = prompt
            seen["repo"] = repo
            return (0, "perf 1ms · tools 0 · provider mock")

        fake, calls = self.scripted_run(patch="")
        rec = self.run_inst(fake, agent=agent)
        self.assertEqual(rec["status"], "unresolved")
        self.assertEqual(rec["reason"], "empty_patch")
        self.assertEqual(rec["agent_status"], "ok")
        self.assertEqual(rec["trial"], 2)
        # Agent env composition.
        env = seen["env"]
        self.assertTrue(env["PATH"].startswith(
            str(self.work / "demo-1" / "venv" / "bin")))
        self.assertTrue(env["PYTHONPATH"].startswith(
            str(self.work / "demo-1" / "repo")))
        self.assertEqual(env["NO_COLOR"], "1")
        self.assertEqual(env["AUTOBUILD_MAX_TURNS"], "15")
        self.assertIn("fix the bug", seen["prompt"])
        # Order: checkout -> clean -> add -> diff -> reset ->
        # clean, and git apply is never reached.
        seq = [" ".join(c) for c in calls]
        idx = {k: next(i for i, s in enumerate(seq) if k in s)
               for k in ("checkout", "clean", "add", "diff", "reset")}
        self.assertLess(idx["checkout"], idx["clean"])
        self.assertLess(idx["clean"], idx["add"])
        self.assertLess(idx["add"], idx["diff"])
        self.assertLess(idx["diff"], idx["reset"])
        self.assertFalse(any("apply" in s for s in seq))

    def test_agent_timeout_and_exit_status(self):
        import subprocess

        def timing_out(*a, **k):
            raise subprocess.TimeoutExpired(cmd="agent", timeout=60)

        fake, _calls = self.scripted_run(patch="")
        rec = self.run_inst(fake, agent=timing_out)
        self.assertEqual(rec["agent_status"], "timeout")
        self.assertEqual(rec["reason"], "empty_patch")

        def failing(*a, **k):
            return (7, "boom")

        rec = self.run_inst(fake, agent=failing)
        self.assertEqual(rec["agent_status"], "exit-7")

    def test_patch_apply_failure_unresolved(self):
        patch = "diff --git a/x.py b/x.py\n+x\n"
        fake, _calls = self.scripted_run(patch=patch, apply_rc=1)
        rec = self.run_inst(fake)
        self.assertEqual(rec["status"], "unresolved")
        self.assertEqual(rec["reason"], "patch_apply_failed")
        self.assertFalse(rec["patch_apply_ok"])
        self.assertEqual(rec["patch_bytes"], len(patch))
        self.assertEqual(rec["patch"], patch)

    def test_tamper_surface_stops_eval(self):
        patch = ("diff --git a/conftest.py b/conftest.py\n"
                 "new file mode 100644\n--- /dev/null\n"
                 "+++ b/conftest.py\n+x\n")
        fake, calls = self.scripted_run(patch=patch)
        rec = self.run_inst(fake)
        self.assertEqual(rec["status"], "unresolved")
        self.assertEqual(rec["reason"], "verifier_tamper_surface")
        self.assertEqual(rec["tamper_files"], ["conftest.py"])
        self.assertTrue(rec["patch_apply_ok"])


class RunInstanceEvalPinTests(unittest.TestCase):
    """run_instance eval-stage pins (cycle 735 supplement to
    cycle 734 early stages): test-patch apply failure,
    test-file reset probes (cat-file unlink rule), JUnit
    verdict aggregation (all_passed from xml, None when no
    parseable statuses, xml cleanup), p2p sampling cap and
    empty-sample shortcut, per-instance eval timeout
    hand-off, resolved conjunction (rc and not-False), and
    the Django runtests.py label path."""

    def setUp(self):
        import tempfile

        self.tmp = Path(tempfile.mkdtemp(prefix="run-instance-eval-"))
        self.work = self.tmp / "work"
        self.inst = {
            "instance_id": "demo-1", "repo": "owner/name",
            "base_commit": "0123abc",
            "problem_statement": "fix",
            "test_patch": ("diff --git a/tests/test_x.py "
                           "b/tests/test_x.py\n@@\n+x\n"),
            "FAIL_TO_PASS": ["tests/test_x.py::test_one"],
            "PASS_TO_PASS": [],
        }
        (self.work / "demo-1" / "repo" / ".git").mkdir(parents=True)
        self.repo = self.work / "demo-1" / "repo"

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def args(self, **kw):
        import types

        base = dict(work_root=self.work, agent="autobuild",
                    binary="stub-bin", timeout=60, max_turns=15,
                    trial=1, setup_timeout=900, eval_timeout=300)
        base.update(kw)
        return types.SimpleNamespace(**base)

    def scripted(self, patch="diff --git a/x.py b/x.py\n+x\n",
                 test_apply_rc=0, catfile_rc=0, pytest_xml=None,
                 pytest_rc=0, django_out=None):
        calls = []

        def fake(cmd, cwd=None, timeout=None, env=None, **kw):
            calls.append((list(cmd), timeout, env))
            joined = " ".join(cmd)
            if "diff" in joined and "--cached" in joined:
                return (0, patch)
            if "apply" in joined and "test_patch" in joined:
                return (test_apply_rc, "tp-out")
            if "apply" in joined:
                return (0, "")
            if "cat-file" in joined:
                return (catfile_rc, "")
            if "runtests.py" in joined:
                return (pytest_rc, django_out or "")
            if "-m" in cmd and "pytest" in joined:
                if pytest_xml is not None:
                    for tok in cmd:
                        if tok.startswith("--junitxml="):
                            Path(tok.split("=", 1)[1]).write_text(
                                pytest_xml, encoding="utf-8")
                return (pytest_rc, "pytest-out")
            return (0, "")

        return fake, calls

    def run_inst(self, fake, inst=None, **argkw):
        from unittest import mock

        with mock.patch.object(run_official, "run", fake), \
             mock.patch.object(run_official, "make_venv",
                               return_value=(True, "v", "editable")), \
             mock.patch.object(run_official, "run_autobuild",
                               lambda *a, **k: (0, "agent")):
            import contextlib
            import io

            with contextlib.redirect_stdout(io.StringIO()):
                return run_official.run_instance(inst or self.inst,
                                                 self.args(**argkw))

    def test_test_patch_apply_failure(self):
        fake, _calls = self.scripted(test_apply_rc=1)
        rec = self.run_inst(fake)
        self.assertEqual(rec["status"], "infra_fail")
        self.assertEqual(rec["stage"], "test_patch_apply")
        self.assertEqual(rec["tail"], "tp-out")

    def test_test_file_probe_unlinks_only_when_absent_upstream(self):
        target = self.repo / "tests" / "test_x.py"
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text("agent copy\n", encoding="utf-8")
        fake, _calls = self.scripted(catfile_rc=1)
        rec = self.run_inst(fake)
        self.assertFalse(target.exists(), rec)
        target.write_text("agent copy\n", encoding="utf-8")
        fake, _calls = self.scripted(catfile_rc=0)
        rec = self.run_inst(fake)
        self.assertTrue(target.exists(), rec)

    def test_junit_verdicts_drive_resolved(self):
        xml_pass = ('<testsuites><testsuite>'
                    '<testcase classname="tests.test_x" name="test_one"/>'
                    "</testsuite></testsuites>")
        fake, calls = self.scripted(pytest_xml=xml_pass)
        rec = self.run_inst(fake)
        self.assertTrue(rec["resolved"])
        self.assertEqual(rec["status"], "resolved")
        self.assertIs(rec["f2p_all_passed"], True)
        # JUnit temp file cleaned up in finally.
        self.assertFalse(
            list((self.work / "demo-1").glob("junit-*.xml")))
        # Empty p2p sample: no second pytest call.
        pytest_calls = [c for c in calls if "pytest" in " ".join(c[0])]
        self.assertEqual(len(pytest_calls), 1)
        self.assertEqual(rec["p2p_sampled"], 0)
        self.assertEqual(rec["p2p_total"], 0)
        self.assertIs(rec["p2p_all_passed"], True)

    def test_junit_skipped_blocks_resolved_despite_rc0(self):
        xml_skip = ('<testsuites><testsuite>'
                    '<testcase classname="tests.test_x" name="test_one">'
                    "<skipped/></testcase></testsuite></testsuites>")
        fake, _calls = self.scripted(pytest_xml=xml_skip, pytest_rc=0)
        rec = self.run_inst(fake)
        self.assertIs(rec["f2p_all_passed"], False)
        self.assertFalse(rec["resolved"])

    def test_junit_missing_xml_falls_back_to_rc(self):
        fake, _calls = self.scripted(pytest_xml=None, pytest_rc=0)
        rec = self.run_inst(fake)
        self.assertIsNone(rec["f2p_all_passed"])
        self.assertTrue(rec["resolved"])  # rc 0 and not False

    def test_p2p_sample_capped_at_ten_and_timeout_handoff(self):
        inst = dict(self.inst)
        inst["PASS_TO_PASS"] = [f"tests/test_x.py::p{i}" for i in range(15)]
        inst["eval_timeout_sec"] = 123
        fake, calls = self.scripted(pytest_rc=0)
        rec = self.run_inst(fake, inst=inst)
        self.assertEqual(rec["p2p_sampled"], 10)
        self.assertEqual(rec["p2p_total"], 15)
        self.assertEqual(rec["eval_timeout_sec"], 123)
        pytest_calls = [c for c in calls if "pytest" in " ".join(c[0])]
        self.assertEqual(len(pytest_calls), 2)
        for _cmd, timeout, _env in pytest_calls:
            self.assertEqual(timeout, 123)
        p2p_cmd = pytest_calls[1][0]
        p_ids = [t for t in p2p_cmd if "::p" in t]
        self.assertEqual(len(p_ids), 10)

    def test_django_runtests_path(self):
        inst = dict(self.inst)
        inst["repo"] = "django/django"
        inst["FAIL_TO_PASS"] = ["test_one (mod.Class.test_one)"]
        out = "test_one (mod.Class.test_one) ... ok\n"
        fake, calls = self.scripted(django_out=out, pytest_rc=0)
        rec = self.run_inst(fake, inst=inst)
        self.assertTrue(rec["resolved"])
        self.assertIs(rec["f2p_all_passed"], True)
        joined = [" ".join(c[0]) for c in calls]
        self.assertTrue(any("runtests.py" in j for j in joined))
        self.assertTrue(any("mod.Class.test_one" in j for j in joined))


class AgentInvocationPinTests(unittest.TestCase):
    """run_autobuild/run_codex invocation pins (cycle 736):
    exact argv shapes, model resolution from AUTOBUILD_MODEL
    with the stealth default, endpoint/flags order,
    pass_key=True hand-off to run_group (only agent runs
    receive the provider key), the alternate agent's
    CODEX_HOME config file byte content and env copy
    semantics (caller env unmutated)."""

    def recorder(self):
        calls = []

        def fake(cmd, timeout=None, cwd=None, env=None, pass_key=False):
            calls.append((list(cmd), timeout, cwd, env, pass_key))
            return (7, "agent-out")

        return fake, calls

    def test_run_autobuild_invocation_shape(self):
        from unittest import mock

        fake, calls = self.recorder()
        env = {"PATH": "/x"}
        with mock.patch.object(run_official, "run_group", fake), \
             mock.patch.dict(run_official.os.environ, {}, clear=True):
            rc, out = run_official.run_autobuild(
                "BIN", Path("/repo"), "the prompt", env, 42)
        self.assertEqual((rc, out), (7, "agent-out"))
        self.assertEqual(len(calls), 1)
        cmd, timeout, cwd, cenv, pass_key = calls[0]
        self.assertEqual(cmd, [
            "BIN", "--provider", "http", "--model",
            "stealth/tinsel-alpha", "--endpoint",
            "https://openrouter.ai/api/v1/chat/completions",
            "--unattended", "--allow-shell", "the prompt"])
        self.assertEqual(timeout, 42)
        self.assertEqual(cwd, Path("/repo"))
        self.assertIs(cenv, env)
        self.assertTrue(pass_key)

    def test_run_autobuild_model_from_env(self):
        from unittest import mock

        fake, calls = self.recorder()
        with mock.patch.object(run_official, "run_group", fake), \
             mock.patch.dict(run_official.os.environ,
                             {"AUTOBUILD_MODEL": "custom/model"}):
            run_official.run_autobuild("BIN", Path("/r"), "p", {}, 1)
        self.assertEqual(calls[0][0][4], "custom/model")
        # Empty env value passes through verbatim (the main()
        # guard refuses it earlier in the pipeline).
        fake, calls = self.recorder()
        with mock.patch.object(run_official, "run_group", fake), \
             mock.patch.dict(run_official.os.environ,
                             {"AUTOBUILD_MODEL": ""}):
            run_official.run_autobuild("BIN", Path("/r"), "p", {}, 1)
        self.assertEqual(calls[0][0][4], "")

    def test_run_codex_config_and_invocation(self):
        import tempfile

        from unittest import mock

        fake, calls = self.recorder()
        home = Path(tempfile.mkdtemp(prefix="codex-home-")) / "deep" / "home"
        env = {"PATH": "/x", "KEEP": "1"}
        with mock.patch.object(run_official, "run_group", fake):
            rc, out = run_official.run_codex(
                Path("/repo"), "the prompt", env, 9, home)
        self.assertEqual((rc, out), (7, "agent-out"))
        expected_config = (
            'model_provider = "openrouter"\n'
            'model = "stealth/tinsel-alpha"\n'
            '[model_providers.openrouter]\n'
            'name = "OpenRouter"\n'
            'base_url = "https://openrouter.ai/api/v1"\n'
            'env_key = "AUTOBUILD_API_KEY"\n'
            'wire_api = "responses"\n'
            '[sandbox]\n'
            'mode = "danger-full-access"\n')
        self.assertEqual(
            (home / "config.toml").read_text(encoding="utf-8"),
            expected_config)
        cmd, timeout, cwd, cenv, pass_key = calls[0]
        self.assertEqual(cmd, [
            "codex", "exec", "-s", "danger-full-access",
            "--dangerously-bypass-approvals-and-sandbox", "the prompt"])
        self.assertEqual(timeout, 9)
        self.assertEqual(cwd, Path("/repo"))
        self.assertTrue(pass_key)
        # Env is copied then CODEX_HOME injected; caller dict
        # untouched.
        self.assertEqual(cenv["CODEX_HOME"], str(home))
        self.assertEqual(cenv["KEEP"], "1")
        self.assertNotIn("CODEX_HOME", env)


class RunOfficialSubprocessPinTests(unittest.TestCase):
    """Subprocess pins (cycle 965): run_official main() flow
    is exercised in-process elsewhere; the real interpreter
    refusal cells - missing instances dataset at exit 1
    with the named path, and an invalid --agent choice at
    argparse exit 2 - were unpinned.
    """

    def run_script(self, *args):
        import subprocess

        path = Path(__file__).resolve().with_name("run_official.py")
        return subprocess.run(
            [sys.executable, str(path), *args],
            capture_output=True, text=True, timeout=60,
        )

    def test_missing_dataset_refuses_exit1(self):
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            missing = str(Path(tmp) / "missing-instances.json")
            proc = self.run_script("--data", missing)
            self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
            self.assertIn("cannot read instances file", proc.stderr)
            self.assertIn(missing, proc.stderr)
            self.assertEqual(proc.stdout, "")

    def test_dataset_shape_refusals_subprocess(self):
        # Dataset shape refusals (cycle 966): an empty
        # instances list, invalid JSON, and a non-list
        # document each refuse by name at exit 1 before any
        # instance work, writing no output file. Verified
        # manually first in a temp dir.
        import tempfile

        cases = [
            ("[]", "no instances in data file"),
            ("{bad", "invalid JSON"),
            ('{"instances": []}', "expected a JSON list of instances"),
        ]
        with tempfile.TemporaryDirectory() as tmp:
            for i, (body, want) in enumerate(cases):
                data = Path(tmp) / f"data{i}.json"
                data.write_text(body, encoding="utf-8")
                out = Path(tmp) / f"out{i}.json"
                proc = self.run_script("--data", str(data), "--out", str(out))
                self.assertEqual(proc.returncode, 1, (body, proc.stdout, proc.stderr))
                self.assertIn(want, proc.stderr)
                self.assertEqual(proc.stdout, "")
                self.assertFalse(out.exists())

    def test_instance_validation_refusals_subprocess(self):
        # Instance-record validation refusals (cycle 967):
        # missing required keys, non-object entries, and
        # duplicate instance_ids refuse by name at exit 1
        # before any instance work, writing no output.
        # Verified manually first in a temp dir.
        import tempfile

        rec = {"instance_id": "x-1", "repo": "owner/name",
               "base_commit": "abcdef1", "patch": "p", "test_patch": "t",
               "problem_statement": "prob", "FAIL_TO_PASS": ["t1"],
               "PASS_TO_PASS": [], "version": "1"}
        missing_repo = {"instance_id": "x-1"}
        cases = [
            ([missing_repo], "instance 0 missing 'repo'"),
            ([42], "instance 0 is not a JSON object"),
            ([rec, dict(rec)], "duplicate instance_id 'x-1' at index 1"),
        ]
        with tempfile.TemporaryDirectory() as tmp:
            for i, (records, want) in enumerate(cases):
                data = Path(tmp) / f"data{i}.json"
                data.write_text(json.dumps(records), encoding="utf-8")
                out = Path(tmp) / f"out{i}.json"
                proc = self.run_script(
                    "--data", str(data), "--out", str(out))
                self.assertEqual(
                    proc.returncode, 1, (records, proc.stdout, proc.stderr))
                self.assertIn(want, proc.stderr)
                self.assertEqual(proc.stdout, "")
                self.assertFalse(out.exists())

    def test_instance_deep_validation_refusals_subprocess(self):
        # Deep validation layers (cycle 968): beyond the
        # presence/type checks, load_instances refuses empty
        # FAIL_TO_PASS, FAIL/PASS overlap, non-slug repos,
        # non-hex base commits, traversing instance_ids, and
        # out-of-range eval_timeout_sec - each by name at
        # exit 1, no output written. Probed manually first.
        import copy
        import tempfile

        rec = {"instance_id": "x-1", "repo": "owner/name",
               "base_commit": "abcdef1", "patch": "p", "test_patch": "t",
               "problem_statement": "prob", "FAIL_TO_PASS": ["t1"],
               "PASS_TO_PASS": [], "version": "1"}
        cases = []
        r = copy.deepcopy(rec); r["FAIL_TO_PASS"] = []
        cases.append((r, "'FAIL_TO_PASS' must be a non-empty list"))
        r = copy.deepcopy(rec); r["PASS_TO_PASS"] = ["t1"]
        cases.append((r, "FAIL_TO_PASS and PASS_TO_PASS overlap"))
        r = copy.deepcopy(rec); r["repo"] = "noslash"
        cases.append((r, "'repo' must be an owner/name slug"))
        r = copy.deepcopy(rec); r["base_commit"] = "xyz"
        cases.append((r, "'base_commit' must be a hex commit id"))
        r = copy.deepcopy(rec); r["instance_id"] = "../escape"
        cases.append((r, "must be a single path component"))
        r = copy.deepcopy(rec); r["eval_timeout_sec"] = 99999
        cases.append((r, "'eval_timeout_sec' must be an integer in 1..86400"))
        with tempfile.TemporaryDirectory() as tmp:
            for i, (record, want) in enumerate(cases):
                data = Path(tmp) / f"deep{i}.json"
                data.write_text(json.dumps([record]), encoding="utf-8")
                out = Path(tmp) / f"out{i}.json"
                proc = self.run_script(
                    "--data", str(data), "--out", str(out))
                self.assertEqual(
                    proc.returncode, 1, (record, proc.stdout, proc.stderr))
                self.assertIn(want, proc.stderr)
                self.assertFalse(out.exists())

    def test_instance_type_and_encoding_refusals_subprocess(self):
        # Type/content/encoding refusals (cycle 969): field
        # type checks, blank problem statement, duplicate or
        # blank test ids, bool eval_timeout_sec, and invalid
        # UTF-8 each refuse by name at exit 1; a UTF-8 BOM is
        # tolerated (utf-8-sig) and the run proceeds to the
        # API-key guard. Verified manually first.
        import copy
        import subprocess
        import tempfile

        rec = {"instance_id": "x-1", "repo": "owner/name",
               "base_commit": "abcdef1", "patch": "p", "test_patch": "t",
               "problem_statement": "prob", "FAIL_TO_PASS": ["t1"],
               "PASS_TO_PASS": [], "version": "1"}
        def mutated(**kw):
            r = copy.deepcopy(rec)
            r.update(kw)
            return r
        cases = [
            (mutated(instance_id=42), "'instance_id' must be a string"),
            (mutated(FAIL_TO_PASS="t1"), "'FAIL_TO_PASS' must be a list of strings"),
            (mutated(problem_statement="   "), "'problem_statement' must be a non-empty string"),
            (mutated(FAIL_TO_PASS=["t1", "t1"]), "must not contain duplicate test ids"),
            (mutated(FAIL_TO_PASS=[" "]), "must contain only non-empty strings"),
            (mutated(eval_timeout_sec=True), "'eval_timeout_sec' must be an integer in 1..86400"),
        ]
        with tempfile.TemporaryDirectory() as tmp:
            for i, (record, want) in enumerate(cases):
                data = Path(tmp) / f"type{i}.json"
                data.write_text(json.dumps([record]), encoding="utf-8")
                out = Path(tmp) / f"out{i}.json"
                proc = self.run_script(
                    "--data", str(data), "--out", str(out))
                self.assertEqual(
                    proc.returncode, 1, (record, proc.stdout, proc.stderr))
                self.assertIn(want, proc.stderr)
                self.assertEqual(proc.stdout, "")
                self.assertFalse(out.exists())

            badutf8 = Path(tmp) / "badutf8.json"
            badutf8.write_bytes(b'[{"instance_id": "\xff"}]')
            proc = self.run_script(
                "--data", str(badutf8), "--out", str(Path(tmp) / "o8.json"))
            self.assertEqual(proc.returncode, 1, (proc.stdout, proc.stderr))
            self.assertIn("invalid UTF-8", proc.stderr)

            bom = Path(tmp) / "bom.json"
            bom.write_bytes(b"\xef\xbb\xbf" + json.dumps([rec]).encode())
            env = {k: v for k, v in os.environ.items()
                   if k != "AUTOBUILD_API_KEY"}
            proc = subprocess.run(
                [sys.executable,
                 str(Path(__file__).resolve().with_name("run_official.py")),
                 "--data", str(bom), "--out", str(Path(tmp) / "obom.json")],
                capture_output=True, text=True, timeout=60, env=env)
            self.assertEqual(proc.returncode, 2, (proc.stdout, proc.stderr))
            self.assertIn("BLOCKED: AUTOBUILD_API_KEY not set", proc.stdout)

    def test_help_and_numeric_validators_exit2(self):
        # Help + numeric validators (cycle 976): --help exits
        # 0 printing usage; non-positive/non-numeric values
        # for _positive_int flags and unknown flags exit 2
        # through argparse before any dataset is read.
        # Verified manually first in a temp dir.
        proc = self.run_script("--help")
        self.assertEqual(proc.returncode, 0, (proc.stdout, proc.stderr))
        self.assertIn("usage:", proc.stdout)
        self.assertIn("--data", proc.stdout)

        for argv, want in [
            (("--max-turns", "0"), "must be a positive integer"),
            (("--trial", "abc"), "argument --trial"),
            (("--bogus",), "unrecognized arguments"),
        ]:
            proc = self.run_script(*argv)
            self.assertEqual(proc.returncode, 2, (argv, proc.stdout, proc.stderr))
            self.assertIn(want, proc.stderr)
            self.assertEqual(proc.stdout, "")

    def test_invalid_agent_choice_exit2(self):
        proc = self.run_script("--agent", "bogus")
        self.assertEqual(proc.returncode, 2, (proc.stdout, proc.stderr))
        self.assertIn("invalid choice", proc.stderr)


if __name__ == "__main__":
    unittest.main()
