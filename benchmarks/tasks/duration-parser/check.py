from parser import parse_duration
from formatter import format_duration

assert parse_duration("1h30m15s") == 5415
assert parse_duration("2m") == 120
assert parse_duration("45s") == 45
assert parse_duration("1h") == 3600
assert parse_duration("1h30m") == 5400
for bad in ("", "abc", "10x", "30m1h"):
    try:
        parse_duration(bad)
        raise AssertionError(f"{bad!r} should raise ValueError")
    except ValueError:
        pass

assert format_duration(5415) == "1h 30m 15s", format_duration(5415)
assert format_duration(3600) == "1h"
assert format_duration(120) == "2m"
assert format_duration(45) == "45s"
assert format_duration(0) == "0s"
try:
    format_duration(-1)
    raise AssertionError("negative should raise")
except ValueError:
    pass

for n in (0, 45, 120, 3600, 5415, 7325):
    assert parse_duration(format_duration(n).replace(" ", "")) == n, n
print("PASS")
