"""Reference solution for readme-from-code (run by --verify-oracles)."""

from pathlib import Path

Path("README.md").write_text(
    "# Demo\n\n"
    "Tiny numeric helpers used by the demo CLI. Import them from `app`:\n\n"
    "## Functions\n\n"
    "- `add(a, b)` — return the sum of a and b.\n"
    "- `clamp(value, low, high)` — constrain value to the inclusive\n"
    "  range [low, high].\n\n"
    "## Examples\n\n"
    "```python\n"
    "from app import add, clamp\n\n"
    "add(2, 3)  # 5\n"
    "add(-1, 1)  # 0\n"
    "clamp(15, 0, 10)  # 10\n"
    "clamp(-3, 0, 10)  # 0\n"
    "clamp(5, 0, 10)  # 5\n"
    "```\n\n"
    "Both helpers are pure functions with no I/O, so they are easy to\n"
    "unit-test and reuse from any other module in a project that\n"
    "needs simple bounded arithmetic.\n",
    encoding="utf-8",
)
