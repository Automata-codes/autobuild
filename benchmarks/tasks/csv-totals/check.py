import csv
import io
import subprocess
import sys
from pathlib import Path

assert Path("totals.py").exists(), "totals.py missing"
subprocess.run([sys.executable, "totals.py"], check=True)
# Bounded ingest (harness policy): agent-produced CSV is
# read at most cap+1 bytes; oversize fails cleanly.
with open("totals.csv", "rb") as f:
    raw_csv = f.read(1024 * 1024 + 1)
assert len(raw_csv) <= 1024 * 1024, "totals.csv too large (> 1048576 bytes)"
rows = list(csv.reader(io.StringIO(raw_csv.decode("utf-8", errors="replace"))))
assert rows == [["category", "total"], ["food", "20.00"], ["rent", "900.00"], ["travel", "45.25"]], rows
print("PASS")
