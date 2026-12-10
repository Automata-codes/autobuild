"""Reference solution for fix-average (run by --verify-oracles)."""

from pathlib import Path

Path("stats.py").write_text(
    "def average(xs):\n"
    "    if len(xs) == 0:\n"
    "        raise ValueError('empty list')\n"
    "    return sum(xs) / len(xs)\n",
    encoding="utf-8",
)
