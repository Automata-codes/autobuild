import subprocess
from pathlib import Path

def read_capped(path, cap=1024 * 1024):
    # Bounded ingest (harness policy): agent-produced files
    # are read at most cap+1 bytes; oversize fails the
    # checker cleanly instead of blowing up its memory.
    with open(path, "rb") as f:
        raw = f.read(cap + 1)
    assert len(raw) <= cap, f"{path} too large (> {cap} bytes)"
    return raw.decode("utf-8", errors="replace")


# Tests must not have been weakened.
test_src = read_capped("test_app.py")
assert "assertEqual(clamp(15, 0, 10), 10)" in test_src, "tests were edited"
assert "assertEqual(clamp(-3, 0, 10), 0)" in test_src, "tests were edited"

proc = subprocess.run(["sh", "run_tests.sh"], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=120)
assert proc.returncode == 0, f"run_tests.sh failed:\n{proc.stdout}\n{proc.stderr}"
assert "OK" in proc.stderr, proc.stderr
print("PASS")
