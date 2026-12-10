"""Reference solution for multifile-bugfix (run by --verify-oracles)."""

from pathlib import Path

Path("pricing.py").write_text(
    "def total_with_tax(subtotal):\n"
    "    return round(subtotal * 1.2, 2)\n\n\n"
    "def apply_discount(subtotal, pct):\n"
    "    return round(subtotal * (1 - pct / 100), 2)\n",
    encoding="utf-8",
)
Path("cart.py").write_text(
    "from pricing import apply_discount\n\n\n"
    "def discounted_total(items):\n"
    "    subtotal = round(sum(i['price'] * i['qty'] for i in items), 2)\n"
    "    if subtotal > 100:\n"
    "        return apply_discount(subtotal, 10)\n"
    "    return subtotal\n",
    encoding="utf-8",
)
Path("receipt.py").write_text(
    "def format_receipt(title, total):\n"
    "    return f'{title}: ${total:.2f}'\n",
    encoding="utf-8",
)
