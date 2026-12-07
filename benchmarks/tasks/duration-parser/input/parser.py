import re

_UNITS = {"h": 3600, "m": 60, "s": 1}


def parse_duration(text):
    # BUG: only a single unit is accepted.
    m = re.fullmatch(r"(\d+)([hms])", text or "")
    if not m:
        raise ValueError(f"invalid duration: {text!r}")
    return int(m.group(1)) * _UNITS[m.group(2)]
