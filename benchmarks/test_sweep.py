#!/usr/bin/env python3
"""End-to-end tests for scripts/sweep.py (cycle 713).

The sweep is the brand/originality guard for the product
surface: upstream names must never survive in shipped code,
copy or assets, and every scanning failure must fail closed
(SWEEP INCOMPLETE / FAILED exit 1) rather than print CLEAN
over unscanned entries. These tests run the real script as
a subprocess against planted temp trees.
"""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SWEEP = Path(__file__).resolve().parent.parent / "scripts" / "sweep.py"


class SweepRootAndTermsPinTests(unittest.TestCase):
    """Sweep root/term pins (cycle 785 supplement): the
    end-to-end nets always pass an explicit root. Pinned
    here: a missing root fails closed as INCOMPLETE naming
    '.' (the walk-error relative name of the root itself),
    the no-argument default root is the process cwd, a
    file with several banned terms reports one hit line
    per term in AVOID-list order (not text order) with the
    exact rel-path format, and a term embedded inside a
    larger word still hits (substring semantics)."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="sweep-root-"))
        self.root = self.tmp / "tree"
        self.root.mkdir()

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_sweep(self, *args, cwd=None):
        proc = subprocess.run(
            [sys.executable, str(SWEEP), *args],
            capture_output=True, text=True, timeout=120, cwd=cwd,
        )
        return proc.returncode, proc.stdout + proc.stderr

    def write(self, rel, data):
        p = self.root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(data, encoding="utf-8")
        return p

    def test_missing_root_fails_closed(self):
        rc, out = self.run_sweep(str(self.tmp / "nonexistent-xyz"))
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP INCOMPLETE", out)
        self.assertIn("\n.\n", out)

    def test_default_root_is_cwd(self):
        self.write("a.txt", "clean\n")
        rc, out = self.run_sweep(cwd=self.root)
        self.assertEqual(rc, 0, out)
        self.assertIn("SWEEP CLEAN", out)
        self.write("b.txt", "has codex term\n")
        rc, out = self.run_sweep(cwd=self.root)
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP FAILED", out)
        self.assertIn("b.txt: contains 'codex'", out)

    def test_multiple_terms_in_avoid_order(self):
        self.write("a.txt", "openai mentioned before codex here\n")
        rc, out = self.run_sweep(str(self.root))
        self.assertEqual(rc, 1, out)
        self.assertIn("a.txt: contains 'codex'", out)
        self.assertIn("a.txt: contains 'openai'", out)
        self.assertLess(out.index("contains 'codex'"),
                        out.index("contains 'openai'"))

    def test_substring_term_in_word_hits(self):
        self.write("a.txt", "codexfoo and unopenaied words\n")
        rc, out = self.run_sweep(str(self.root))
        self.assertEqual(rc, 1, out)
        self.assertIn("contains 'codex'", out)
        self.assertIn("contains 'openai'", out)


class SweepEndToEndTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="sweep-test-"))
        self.root = self.tmp / "tree"
        self.root.mkdir()

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_sweep(self):
        proc = subprocess.run(
            [sys.executable, str(SWEEP), str(self.root)],
            capture_output=True, text=True, timeout=120,
        )
        return proc.returncode, proc.stdout + proc.stderr

    def write(self, rel, data):
        p = self.root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(data, bytes):
            p.write_bytes(data)
        else:
            p.write_text(data, encoding="utf-8")
        return p

    def test_empty_and_clean_trees_pass(self):
        rc, out = self.run_sweep()
        self.assertEqual(rc, 0, out)
        self.assertIn("SWEEP CLEAN", out)
        self.write("src/main.rs", "fn main() { println!(\"hello\"); }\n")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 0, out)

    def test_banned_terms_fail_by_name_case_insensitive(self):
        self.write("src/a.rs", "powered by Codex\n")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP FAILED", out)
        self.assertIn("a.rs", out)
        self.assertIn("codex", out)
        self.write("src/a.rs", "OPENAI stuff\n")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("openai", out)
        self.write("src/a.rs", "see chatgpt.com/codex/cli\n")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("chatgpt.com/codex", out)

    def test_banned_term_split_by_invalid_bytes_still_hits(self):
        # decode(errors="ignore") drops the bad byte, joining
        # "cod" + "ex" into a hit rather than hiding it.
        self.write("bin.dat", b"xxcod\xffexyy")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("bin.dat", out)

    def test_skipped_dirs_and_files_never_flag(self):
        for rel in ("docs/notes.md", "benchmarks/eval.py",
                    "target/build/out.rs", "node_modules/pkg/index.js",
                    "official-work/x.txt", ".git/config",
                    "NOTICE", "sub/NOTICE", "sub/sweep.py",
                    "deep/target/nested.rs"):
            self.write(rel, "codex openai chatgpt.com/codex\n")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 0, out)

    def test_fifo_fails_closed_incomplete(self):
        self.write("ok.txt", "clean\n")
        fifo = self.root / "pipe"
        proc = subprocess.run(["mkfifo", str(fifo)],
                              capture_output=True, timeout=30)
        if proc.returncode != 0:
            self.skipTest("mkfifo unavailable")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP INCOMPLETE", out)
        self.assertIn("pipe", out)

    def test_dangling_symlink_fails_closed(self):
        (self.root / "dangling").symlink_to(self.root / "missing-target")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP INCOMPLETE", out)
        self.assertIn("dangling", out)

    def test_symlink_to_banned_file_is_scanned(self):
        self.write("real.rs", "codex inside\n")
        (self.root / "link.rs").symlink_to(self.root / "real.rs")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP FAILED", out)

    def test_symlinked_dir_not_descended(self):
        outside = self.tmp / "outside"
        outside.mkdir()
        (outside / "evil.rs").write_text("codex\n", encoding="utf-8")
        (self.root / "linkeddir").symlink_to(outside, target_is_directory=True)
        self.write("ok.rs", "clean\n")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 0, out)

    def test_oversize_file_fails_closed(self):
        p = self.root / "huge.bin"
        with open(p, "wb") as fh:
            fh.seek(32 * 1024 * 1024)  # sparse: size over cap, cheap
            fh.write(b"x")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP INCOMPLETE", out)
        self.assertIn("huge.bin", out)
        self.assertIn("too large to scan", out)

    def test_hostile_filename_cannot_inject_verdict_lines(self):
        # ESC + newline in a filename must be stripped from
        # printed verdicts (CWE-150) while detection still hits.
        evil = self.root / "bad\x1b[31mname\nforged.rs"
        evil.write_text("codex here\n", encoding="utf-8")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP FAILED", out)
        self.assertNotIn("\x1b", out)
        # The forged extra line must not appear as its own line.
        self.assertNotIn("\nforged.rs", out)


    def test_unreadable_subdir_fails_closed_via_walk_error(self):
        # A directory the sweep cannot list must fail closed
        # (INCOMPLETE naming it), never silently skip its
        # contents (on_walk_error path).
        import os

        locked = self.root / "locked"
        locked.mkdir()
        (locked / "inner.rs").write_text("codex\n", encoding="utf-8")
        os.chmod(locked, 0)
        try:
            rc, out = self.run_sweep()
        finally:
            os.chmod(locked, 0o700)
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP INCOMPLETE", out)
        self.assertIn("locked", out)

    def test_unreadable_file_fails_closed(self):
        import os

        secret = self.write("secret.rs", "clean text\n")
        os.chmod(secret, 0)
        try:
            rc, out = self.run_sweep()
        finally:
            os.chmod(secret, 0o600)
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP INCOMPLETE", out)
        self.assertIn("secret.rs", out)


    def test_unreadable_list_truncates_at_twenty(self):
        # More than 20 unreadable entries: verdict lists the
        # first 20 (walk order) and summarizes the rest.
        for i in range(25):
            fifo = self.root / f"f{i:02d}"
            proc = subprocess.run(["mkfifo", str(fifo)],
                                  capture_output=True, timeout=30)
            if proc.returncode != 0:
                self.skipTest("mkfifo unavailable")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP INCOMPLETE", out)
        self.assertIn("f00", out)
        self.assertIn("f19", out)
        self.assertIn("(+5 more)", out)
        self.assertNotIn("\nf24", out)

    def test_hits_take_precedence_over_incomplete(self):
        # Both failure classes present: FAILED (hits) wins -
        # the banned content is the headline, not the noise.
        self.write("banned.rs", "codex\n")
        proc = subprocess.run(["mkfifo", str(self.root / "pipe")],
                              capture_output=True, timeout=30)
        if proc.returncode != 0:
            self.skipTest("mkfifo unavailable")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP FAILED", out)
        self.assertIn("banned.rs", out)

    def test_file_exactly_at_scan_cap_is_scanned(self):
        # Size == MAX_SCAN_BYTES is scanned (bound is >cap);
        # a banned term near the end still fails the sweep.
        cap = 32 * 1024 * 1024
        p = self.root / "edge.bin"
        with open(p, "wb") as fh:
            fh.seek(cap - 16)
            fh.write(b"xxcodexxx" + b"y" * 7)
        self.assertEqual(p.stat().st_size, cap)
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP FAILED", out)
        self.assertIn("edge.bin", out)


class SweepSkipSemanticsPinTests(unittest.TestCase):
    """Sweep skip-semantics pins (cycle 789 supplement):
    skipped dirs are pruned before descent (a locked docs
    dir is never opened, so no walk error), skip matching
    for directories is by exact name at any depth, a
    regular FILE named like a skipped dir is still
    scanned, and a DIRECTORY named like a skipped file is
    still descended (skip-files matches basenames of
    files only)."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="sweep-skip-"))
        self.root = self.tmp / "tree"
        self.root.mkdir()

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_sweep(self):
        proc = subprocess.run(
            [sys.executable, str(SWEEP), str(self.root)],
            capture_output=True, text=True, timeout=120,
        )
        return proc.returncode, proc.stdout + proc.stderr

    def write(self, rel, data):
        p = self.root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(data, encoding="utf-8")
        return p

    def test_locked_skipped_dir_never_opened(self):
        import os

        locked = self.write("docs/evil.rs", "codex inside\n").parent
        os.chmod(locked, 0)
        try:
            rc, out = self.run_sweep()
        finally:
            os.chmod(locked, 0o700)
        self.assertEqual(rc, 0, out)
        self.assertIn("SWEEP CLEAN", out)

    def test_file_named_like_skipped_dir_is_scanned(self):
        self.write("target", "codex inside\n")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP FAILED", out)
        self.assertIn("target: contains", out)

    def test_dir_named_like_skipped_file_is_descended(self):
        self.write("NOTICE/inner.rs", "codex inside\n")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP FAILED", out)
        self.assertIn("inner.rs", out)


class SweepRootShapePinTests(unittest.TestCase):
    """Sweep root-shape pins (cycle 788 supplement):
    earlier nets use a readable directory root. Pinned
    here: a chmod-0 root and a regular-file root both
    fail closed as INCOMPLETE naming '.' (the walk-error
    relative name of the root itself, same shape as the
    missing-root net), and a trailing-slash root argument
    still reports clean relative paths with no './'
    prefix."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="sweep-rootshape-"))
        self.root = self.tmp / "tree"
        self.root.mkdir()

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_sweep(self, *args):
        proc = subprocess.run(
            [sys.executable, str(SWEEP), *args],
            capture_output=True, text=True, timeout=120,
        )
        return proc.returncode, proc.stdout + proc.stderr

    def test_locked_root_fails_closed(self):
        import os

        (self.root / "a.txt").write_text("clean\n", encoding="utf-8")
        os.chmod(self.root, 0)
        try:
            rc, out = self.run_sweep(str(self.root))
        finally:
            os.chmod(self.root, 0o700)
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP INCOMPLETE", out)
        self.assertIn("\n.\n", out)

    def test_file_root_fails_closed(self):
        f = self.root / "a.txt"
        f.write_text("clean\n", encoding="utf-8")
        rc, out = self.run_sweep(str(f))
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP INCOMPLETE", out)

    def test_trailing_slash_root_relative_paths(self):
        (self.root / "a.txt").write_text("codex inside\n", encoding="utf-8")
        rc, out = self.run_sweep(str(self.root) + "/")
        self.assertEqual(rc, 1, out)
        self.assertIn("a.txt: contains 'codex'", out)
        self.assertNotIn("./a.txt", out)


class SweepHitListPinTests(unittest.TestCase):
    """Sweep hit-list completeness pins (cycle 787
    supplement): the unreadable list truncates at 20 with
    an overflow suffix, but the hits list has no cap.
    Pinned: exactly 21 unreadable entries overflow by the
    singular '(+1 more)', 25 hit files all print their hit
    lines with no overflow suffix, and a unicode filename
    is reported verbatim (only Cc controls are stripped
    by _disp, per the cycle-713 hostile-name net)."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="sweep-hits-"))
        self.root = self.tmp / "tree"
        self.root.mkdir()

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_sweep(self):
        proc = subprocess.run(
            [sys.executable, str(SWEEP), str(self.root)],
            capture_output=True, text=True, timeout=120,
        )
        return proc.returncode, proc.stdout + proc.stderr

    def write(self, rel, data):
        p = self.root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(data, encoding="utf-8")
        return p

    def test_twentyone_unreadable_overflow_singular(self):
        for i in range(21):
            proc = subprocess.run(["mkfifo", str(self.root / f"f{i:02d}")],
                                  capture_output=True, timeout=30)
            if proc.returncode != 0:
                self.skipTest("mkfifo unavailable")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP INCOMPLETE", out)
        self.assertIn("f19", out)
        self.assertIn("(+1 more)", out)
        self.assertNotIn("\nf20", out)

    def test_hits_list_is_not_truncated(self):
        for i in range(25):
            self.write(f"hit{i:02d}.txt", "codex term inside\n")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP FAILED", out)
        for i in range(25):
            self.assertIn(f"hit{i:02d}.txt: contains", out)
        self.assertNotIn("more)", out)

    def test_unicode_filename_reported_verbatim(self):
        self.write("café.rs", "codex term inside\n")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("café.rs: contains", out)


class SweepMessageExactnessPinTests(unittest.TestCase):
    """Sweep message exactness pins (cycle 786 supplement):
    earlier nets assert substrings; pinned exactly here:
    the oversize entry carries the exact byte count and an
    oversize file's banned term never becomes a hit (no
    FAILED line), exactly 20 unreadable entries show no
    overflow suffix, the domain term double-reports (its
    text contains the short term too), and skip-file
    matching is exact-name case-sensitive (lowercase
    notice and NOTICE.txt are scanned)."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="sweep-exact-"))
        self.root = self.tmp / "tree"
        self.root.mkdir()

    def tearDown(self):
        import shutil

        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_sweep(self):
        proc = subprocess.run(
            [sys.executable, str(SWEEP), str(self.root)],
            capture_output=True, text=True, timeout=120,
        )
        return proc.returncode, proc.stdout + proc.stderr

    def write(self, rel, data):
        p = self.root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(data, bytes):
            p.write_bytes(data)
        else:
            p.write_text(data, encoding="utf-8")
        return p

    def test_oversize_exact_count_and_no_hit(self):
        cap = 32 * 1024 * 1024
        p = self.root / "huge.bin"
        with open(p, "wb") as fh:
            fh.write(b"codex at offset zero")
            fh.seek(cap)
            fh.write(b"x")
        self.assertEqual(p.stat().st_size, cap + 1)
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP INCOMPLETE", out)
        self.assertNotIn("SWEEP FAILED", out)
        self.assertIn(
            f"huge.bin (too large to scan: {cap + 1} bytes)", out)

    def test_exactly_twenty_unreadable_no_overflow_suffix(self):
        for i in range(20):
            proc = subprocess.run(["mkfifo", str(self.root / f"f{i:02d}")],
                                  capture_output=True, timeout=30)
            if proc.returncode != 0:
                self.skipTest("mkfifo unavailable")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("f19", out)
        self.assertNotIn("more)", out)

    def test_domain_term_double_reports(self):
        # The domain term contains the short term as a
        # substring, so both hit lines fire (avoid-list
        # order: short term first).
        self.write("a.txt", "see chatgpt.com/codex/cli\n")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("a.txt: contains 'codex'", out)
        self.assertIn("a.txt: contains 'chatgpt.com/codex'", out)
        self.assertNotIn("contains 'openai'", out)
        self.assertLess(out.index("contains 'codex'"),
                        out.index("contains 'chatgpt.com/codex'"))

    def test_skip_names_are_exact_and_case_sensitive(self):
        self.write("notice", "codex in lowercase notice\n")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP FAILED", out)
        (self.root / "notice").unlink()
        self.write("NOTICE.txt", "codex in suffixed notice\n")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP FAILED", out)
        self.assertIn("NOTICE.txt", out)


    def test_unreadable_subdir_fails_closed_with_relative_name(self):
        # on_walk_error pin (cycle 888): a locked non-skipped
        # subdirectory surfaces by its root-relative name in
        # the INCOMPLETE verdict, and content inside it is
        # never scanned/reported as a hit.
        import os

        sub = self.root / "lockeddir"
        sub.mkdir()
        (sub / "inner.txt").write_text("codex inside locked dir\n", encoding="utf-8")
        os.chmod(sub, 0o000)
        try:
            rc, out = self.run_sweep()
        finally:
            os.chmod(sub, 0o755)
        self.assertEqual(rc, 1, out)
        self.assertIn("SWEEP INCOMPLETE", out)
        self.assertIn("lockeddir", out)
        self.assertNotIn("inner.txt", out)
        self.assertNotIn("contains 'codex'", out)

    def test_hostile_filename_controls_stripped_in_verdict(self):
        # _disp pin (cycle 887): filenames are attacker-
        # controlled — ESC/newline/BEL/C1 bytes in a name must
        # never reach the verdict output (no escape injection,
        # no forged extra log lines), while the hit itself is
        # still reported once, on one line.
        nasty = "evil\x1b[31m\nname\x07\x85.txt"
        (self.root / nasty).write_text("codex inside\n", encoding="utf-8")
        rc, out = self.run_sweep()
        self.assertEqual(rc, 1, out)
        self.assertNotIn("\x1b", out)
        self.assertNotIn("\x07", out)
        self.assertNotIn("\x85", out)
        hit_lines = [ln for ln in out.splitlines() if "codex" in ln and "contains" in ln]
        self.assertEqual(len(hit_lines), 1, out)
        self.assertIn("evil[31mname", hit_lines[0])
        self.assertNotIn("evil\nname", out)


if __name__ == "__main__":
    unittest.main()
