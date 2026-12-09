from pathlib import Path


def read_capped(path, cap=1024 * 1024):
    # Bounded ingest (harness policy): agent-produced files
    # are read at most cap+1 bytes; oversize fails the
    # checker cleanly instead of blowing up its memory.
    with open(path, "rb") as f:
        raw = f.read(cap + 1)
    assert len(raw) <= cap, f"{path} too large (> {cap} bytes)"
    return raw.decode("utf-8", errors="replace")


readme = read_capped("README.md")
assert "TODO:" not in readme, "README still a stub"
for name in ("add", "clamp"):
    assert name in readme, f"{name} not documented"
assert "add(" in readme and "clamp(" in readme, "no usage example calls"
assert len(readme) > 300, f"README too thin ({len(readme)} chars)"
print("PASS")
