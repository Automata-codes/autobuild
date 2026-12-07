from pricing import apply_discount


def discounted_total(items):
    subtotal = round(sum(i["price"] * i["qty"] for i in items), 2)
    # BUG: discount triggers on item count and uses 15%, should be
    # subtotal over 100 at 10%.
    if len(items) > 3:
        return apply_discount(subtotal, 15)
    return subtotal
