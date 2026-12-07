def format_duration(seconds):
    # BUG: always seconds-only; must omit zero h/m units.
    if seconds < 0:
        raise ValueError("negative duration")
    return f"{seconds}s"
