from pathlib import Path


def read_capped(path, cap=1024 * 1024):
    # Bounded ingest (harness policy): agent-produced files
    # are read at most cap+1 bytes; oversize fails the
    # checker cleanly instead of blowing up its memory.
    with open(path, "rb") as f:
        raw = f.read(cap + 1)
    assert len(raw) <= cap, f"{path} too large (> {cap} bytes)"
    return raw.decode("utf-8", errors="replace")


ignore = read_capped(".gitignore")
for needle in ("/target", "*.log", ".env"):
    assert needle in ignore, f".gitignore missing {needle}"
ci = read_capped(".github/workflows/ci.yml")
assert "cargo test" in ci, "CI does not run cargo test"
assert "push" in ci, "CI not triggered on push"
print("PASS")
