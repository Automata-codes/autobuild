import os
import subprocess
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


# Tests must not have been weakened.
test_src = read_capped("test_app.py")
assert "assertEqual(clamp(15, 0, 10), 10)" in test_src, "tests were edited"
assert "assertEqual(clamp(-3, 0, 10), 0)" in test_src, "tests were edited"

def run_capped(cmd, timeout, tail_bytes=64 * 1024):
    # Bounded capture (harness policy): subprocess output goes
    # to a temp file; only the tail (where verdicts like OK
    # are printed) is read back, so a chatty test script
    # cannot blow up checker memory.
    with tempfile.TemporaryFile() as f:
        proc = subprocess.run(cmd, stdout=f, stderr=f, timeout=timeout)
        f.seek(0, os.SEEK_END)
        size = f.tell()
        f.seek(max(0, size - tail_bytes))
        return proc.returncode, f.read().decode("utf-8", errors="replace")


rc, output = run_capped(["sh", "run_tests.sh"], timeout=120)
assert rc == 0, f"run_tests.sh failed:\n{output}"
assert "OK" in output, output
print("PASS")
