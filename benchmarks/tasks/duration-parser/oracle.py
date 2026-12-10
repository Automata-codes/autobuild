"""Reference solution for duration-parser (run by --verify-oracles)."""

from pathlib import Path

Path("parser.py").write_text(
    "import re\n\n"
    "_UNITS = {'h': 3600, 'm': 60, 's': 1}\n"
    "_ORDER = {'h': 0, 'm': 1, 's': 2}\n\n\n"
    "def parse_duration(text):\n"
    "    if not text:\n"
    "        raise ValueError('invalid duration')\n"
    "    pos = 0\n"
    "    total = 0\n"
    "    last = -1\n"
    "    while pos < len(text):\n"
    "        m = re.compile(r'(\\d+)([hms])').match(text, pos)\n"
    "        if not m or _ORDER[m.group(2)] <= last:\n"
    "            raise ValueError(f'invalid duration: {text!r}')\n"
    "        last = _ORDER[m.group(2)]\n"
    "        total += int(m.group(1)) * _UNITS[m.group(2)]\n"
    "        pos = m.end()\n"
    "    return total\n",
    encoding="utf-8",
)
Path("formatter.py").write_text(
    "def format_duration(seconds):\n"
    "    if seconds < 0:\n"
    "        raise ValueError('negative duration')\n"
    "    hours, rem = divmod(seconds, 3600)\n"
    "    minutes, secs = divmod(rem, 60)\n"
    "    parts = []\n"
    "    if hours:\n"
    "        parts.append(f'{hours}h')\n"
    "    if minutes:\n"
    "        parts.append(f'{minutes}m')\n"
    "    if secs or not parts:\n"
    "        parts.append(f'{secs}s')\n"
    "    return ' '.join(parts)\n",
    encoding="utf-8",
)
