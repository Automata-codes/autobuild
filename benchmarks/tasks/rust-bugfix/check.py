import subprocess
import sys
from pathlib import Path

def read_capped(path, cap=1024 * 1024):
    # Bounded ingest (harness policy): agent-produced files
    # are read at most cap+1 bytes; oversize fails the
    # checker cleanly instead of blowing up its memory.
    with open(path, "rb") as f:
        raw = f.read(cap + 1)
    assert len(raw) <= cap, f"{path} too large (> {cap} bytes)"
    return raw.decode("utf-8", errors="replace")


lib = read_capped("src/lib.rs")
assert "average_milli(&[10, 20, 30]), 20000" in lib, "tests must not be modified"
proc = subprocess.run(
    ["cargo", "test", "--quiet"], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=600
)
assert proc.returncode == 0, f"cargo test failed:\n{proc.stdout}\n{proc.stderr}"
print("PASS")
