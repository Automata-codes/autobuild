#!/usr/bin/env python3
"""Brand/originality sweep for autocodes.

Fails (exit 1) if upstream names, domains or colours survive in product
files. Research docs (docs/), eval code (benchmarks/) and NOTICE are
intentionally excluded — honest attribution lives there, never in
the product surface.
Usage: python3 scripts/sweep.py [root]
"""
import os
import pathlib
import stat
import sys
import unicodedata

# Locale-independent console IO (see benchmarks/run_bench.py):
# the verdict lines contain em-dashes, which a C/ASCII locale
# stream cannot encode - the sweep would crash at print time
# instead of reporting its verdict.
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace")
    except (AttributeError, ValueError):
        pass

ROOT = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
AVOID = ["codex", "openai", "chatgpt.com/codex"]
SKIP_DIRS = {".git", "target", "docs", "node_modules", "benchmarks", "official-work"}
SKIP_FILES = {"NOTICE", "sweep.py"}
MAX_SCAN_BYTES = 32 * 1024 * 1024

hits = []
unreadable = []


def _disp(s):
    # Filenames are attacker-controlled bytes (a tree can contain
    # ESC/newline in a name): strip control chars before printing
    # so a verdict line can never inject terminal escapes or
    # forge extra log lines (CWE-150). Detection is unaffected.
    return "".join(c for c in s if unicodedata.category(c) != "Cc")


def on_walk_error(err):
    # Fail closed on unreadable directories too: os.walk would
    # otherwise drop them (and everything inside) silently.
    name = getattr(err, "filename", None)
    if name:
        try:
            unreadable.append(f"{pathlib.Path(name).relative_to(ROOT)}")
            return
        except ValueError:
            pass
    unreadable.append(str(err))


# Prune skipped dirs during traversal (rglob enumerated all of
# target/ before per-file filtering, making whole-repo sweeps
# crawl). Symlinked dirs are listed but not descended
# (followlinks=False): their targets are outside the tree.
for dirpath, dirnames, filenames in os.walk(ROOT, onerror=on_walk_error):
    dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIRS)
    for name in sorted(filenames):
        if name in SKIP_FILES:
            continue
        path = pathlib.Path(dirpath) / name
        # Fail closed on anything that is not a regular file
        # (FIFO/device/socket/dangling link): silently skipping
        # it would let the sweep print CLEAN over unscanned
        # product-tree entries. stat() follows symlinks, so a
        # link to a regular file is still scanned as before.
        try:
            st = path.stat()
        except OSError:
            unreadable.append(f"{path.relative_to(ROOT)}")
            continue
        if not stat.S_ISREG(st.st_mode):
            unreadable.append(
                f"{path.relative_to(ROOT)} (not a regular file)"
            )
            continue
        # Bound the read: whole-file reads of oversized files
        # (generated blobs, vendored dumps) cost unbounded
        # memory/time. Oversized files fail closed as
        # INCOMPLETE rather than being scanned unbounded.
        if st.st_size > MAX_SCAN_BYTES:
            unreadable.append(
                f"{path.relative_to(ROOT)} (too large to scan: {st.st_size} bytes)"
            )
            continue
        try:
            with open(path, "rb") as fh:
                data = fh.read(MAX_SCAN_BYTES + 1)
        except OSError:
            # Fail closed: an unreadable product file must not let
            # the sweep pass blind (it may contain banned terms).
            unreadable.append(f"{path.relative_to(ROOT)}")
            continue
        if len(data) > MAX_SCAN_BYTES:
            # Grew past the cap between stat and read: the bound
            # is enforced by the read itself, not the prior stat.
            unreadable.append(
                f"{path.relative_to(ROOT)} (too large to scan: over {MAX_SCAN_BYTES} bytes)"
            )
            continue
        text = data.decode(errors="ignore")
        low = text.lower()
        for term in AVOID:
            if term in low:
                hits.append(f"{path.relative_to(ROOT)}: contains '{term}'")

if hits:
    print("SWEEP FAILED — upstream traces in product files:")
    print("\n".join(_disp(h) for h in hits))
    sys.exit(1)
if unreadable:
    shown = unreadable[:20]
    more = f"\n(+{len(unreadable) - len(shown)} more)" if len(unreadable) > len(shown) else ""
    print("SWEEP INCOMPLETE — could not read product file(s):")
    print("\n".join(_disp(s) for s in shown) + more)
    sys.exit(1)
print("SWEEP CLEAN — no upstream names in product code, copy or assets.")
print("Note: docs/RECON.md and NOTICE keep honest attribution by design.")
