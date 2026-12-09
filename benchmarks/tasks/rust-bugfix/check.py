import os
import subprocess
import sys
import tempfile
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
def run_capped(cmd, timeout, tail_bytes=64 * 1024):
    # Bounded capture (harness policy): subprocess output goes
    # to a temp file; only the tail is read back for the
    # failure message, so a chatty build/test run cannot
    # blow up checker memory.
    with tempfile.TemporaryFile() as f:
        proc = subprocess.run(cmd, stdout=f, stderr=f, timeout=timeout)
        f.seek(0, os.SEEK_END)
        size = f.tell()
        f.seek(max(0, size - tail_bytes))
        return proc.returncode, f.read().decode("utf-8", errors="replace")


rc, output = run_capped(["cargo", "test", "--quiet"], timeout=600)
assert rc == 0, f"cargo test failed:\n{output}"
print("PASS")
