import subprocess
import sys
from pathlib import Path

lib = Path("src/lib.rs").read_text(encoding="utf-8", errors="replace")
assert "average_milli(&[10, 20, 30]), 20000" in lib, "tests must not be modified"
proc = subprocess.run(
    ["cargo", "test", "--quiet"], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=600
)
assert proc.returncode == 0, f"cargo test failed:\n{proc.stdout}\n{proc.stderr}"
print("PASS")
