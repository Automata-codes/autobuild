import csv
import subprocess
import sys
from pathlib import Path

assert Path("totals.py").exists(), "totals.py missing"
subprocess.run([sys.executable, "totals.py"], check=True)
rows = list(csv.reader(open("totals.csv")))
assert rows == [["category", "total"], ["food", "20.00"], ["rent", "900.00"], ["travel", "45.25"]], rows
print("PASS")
