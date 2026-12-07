"""Tiny numeric helpers used by the demo CLI."""


def add(a, b):
    """Return the sum of a and b."""
    return a + b


def clamp(value, low, high):
    """Constrain value to the inclusive range [low, high]."""
    return max(low, min(value, high))
