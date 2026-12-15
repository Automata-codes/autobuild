#!/usr/bin/env python3
"""Inventory (and, only with --execute, delete) benchmark scratch.

Default is a dry run: lists benchmarks/official-work/* with sizes
and a total. Nothing is deleted without an explicit --execute, so
an operator can archive checksums/summaries first. This tool never
touches tracked results under benchmarks/results/.
"""
import argparse
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRATCH = Path(__file__).resolve().parent / "official-work"


def dir_size(path: Path) -> int:
    total = 0
    for p in path.rglob("*"):
        try:
            if p.is_file() and not p.is_symlink():
                total += p.stat().st_size
        except OSError:
            continue
    return total


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--execute", action="store_true",
                    help="actually delete the scratch dirs (default: dry run)")
    args = ap.parse_args()
    if not SCRATCH.is_dir():
        print(f"no scratch to clean: {SCRATCH} does not exist")
        return 0
    total = 0
    dirs = sorted(d for d in SCRATCH.iterdir() if d.is_dir())
    for d in dirs:
        size = dir_size(d)
        total += size
        print(f"{size / 1e9:8.2f} GB  {d.name}")
    print(f"total: {total / 1e9:.2f} GB across {len(dirs)} dir(s) in {SCRATCH}")
    if not args.execute:
        print("dry run only; pass --execute to delete (archive summaries first)")
        return 0
    for d in dirs:
        shutil.rmtree(d, ignore_errors=True)
    print("deleted scratch dirs")
    return 0


if __name__ == "__main__":
    sys.exit(main())
