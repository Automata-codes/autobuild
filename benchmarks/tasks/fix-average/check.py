from stats import average

assert average([2, 4, 6]) == 4.0, average([2, 4, 6])
assert average([5]) == 5.0
try:
    average([])
    raise AssertionError("average([]) did not raise")
except ValueError as e:
    assert "empty" in str(e), f"wrong message: {e}"
print("PASS")
