def clamp(value, low, high):
    """Constrain value to the inclusive range [low, high]."""
    # BUG: ignores the high bound.
    return max(low, value)
