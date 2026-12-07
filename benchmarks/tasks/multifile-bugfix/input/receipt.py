def format_receipt(title, total):
    # BUG: no fixed 2-decimal formatting.
    return f"{title}: ${total}"
