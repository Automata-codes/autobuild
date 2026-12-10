"""Reference solution for project-scaffold (run by --verify-oracles)."""

from pathlib import Path

Path(".gitignore").write_text("/target\n*.log\n.env\n", encoding="utf-8")
wf = Path(".github/workflows/ci.yml")
wf.parent.mkdir(parents=True, exist_ok=True)
wf.write_text(
    "name: CI\n"
    "on: [push]\n"
    "jobs:\n"
    "  test:\n"
    "    runs-on: ubuntu-latest\n"
    "    steps:\n"
    "      - uses: actions/checkout@v4\n"
    "      - run: cargo test\n",
    encoding="utf-8",
)
