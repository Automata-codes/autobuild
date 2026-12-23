"""Reference solution for word-count (run by --verify-oracles)."""

from pathlib import Path

txt = Path("input.txt").read_text(encoding="utf-8")
words = txt.split()
count = len(words)
Path("out.txt").write_text(str(count), encoding="utf-8")