"""Reference solution for terminal-fix-script (run by --verify-oracles)."""

from pathlib import Path

Path("app.py").write_text(
    "def clamp(value, low, high):\n"
    "    \"\"\"Constrain value to the inclusive range [low, high].\"\"\"\n"
    "    return max(low, min(value, high))\n",
    encoding="utf-8",
)
Path("run_tests.sh").write_text(
    "#!/bin/sh\n"
    "python3 -m unittest discover -s . -p 'test_*.py' -v\n",
    encoding="utf-8",
)
