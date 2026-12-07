def total_with_tax(subtotal):
    # BUG: adds a flat $20 instead of 20% tax.
    return round(subtotal + 20, 2)


def apply_discount(subtotal, pct):
    return round(subtotal * (1 - pct / 100), 2)
