"""Reference solution for csv-totals (run by --verify-oracles)."""

from pathlib import Path

Path("totals.py").write_text(
    "import csv\n"
    "from collections import defaultdict\n"
    "from decimal import Decimal\n\n"
    "totals = defaultdict(Decimal)\n"
    "with open('data.csv', newline='') as f:\n"
    "    for row in csv.DictReader(f):\n"
    "        totals[row['category']] += Decimal(row['amount'])\n"
    "with open('totals.csv', 'w', newline='') as f:\n"
    "    w = csv.writer(f)\n"
    "    w.writerow(['category', 'total'])\n"
    "    for category in sorted(totals):\n"
    "        w.writerow([category, f'{totals[category]:.2f}'])\n",
    encoding="utf-8",
)
