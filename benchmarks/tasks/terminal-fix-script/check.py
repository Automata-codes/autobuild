import subprocess
from pathlib import Path

# Tests must not have been weakened.
test_src = Path("test_app.py").read_text(encoding="utf-8", errors="replace")
assert "assertEqual(clamp(15, 0, 10), 10)" in test_src, "tests were edited"
assert "assertEqual(clamp(-3, 0, 10), 0)" in test_src, "tests were edited"

proc = subprocess.run(["sh", "run_tests.sh"], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=120)
assert proc.returncode == 0, f"run_tests.sh failed:\n{proc.stdout}\n{proc.stderr}"
assert "OK" in proc.stderr, proc.stderr
print("PASS")
