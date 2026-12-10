"""Reference solution for add-slugify (run by --verify-oracles)."""

from pathlib import Path

Path("textutil.py").write_text(
    "import re\n\n\n"
    "def slugify(text: str) -> str:\n"
    "    return re.sub(r'[^a-z0-9]+', '-', text.lower()).strip('-')\n",
    encoding="utf-8",
)
