from pricing import total_with_tax
from cart import discounted_total
from receipt import format_receipt

assert total_with_tax(100) == 120.0, total_with_tax(100)
assert total_with_tax(50) == 60.0, total_with_tax(50)
assert discounted_total([{"price": 60, "qty": 2}]) == 108.0
assert discounted_total([{"price": 25, "qty": 2}]) == 50.0
assert discounted_total([{"price": 10, "qty": 1}] * 5) == 50.0  # $50 subtotal: no discount despite 5 items
assert format_receipt("Order", 108.0) == "Order: $108.00", format_receipt("Order", 108.0)
print("PASS")
