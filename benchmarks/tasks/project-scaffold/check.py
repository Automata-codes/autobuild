from pathlib import Path

ignore = Path(".gitignore").read_text()
for needle in ("/target", "*.log", ".env"):
    assert needle in ignore, f".gitignore missing {needle}"
ci = Path(".github/workflows/ci.yml").read_text()
assert "cargo test" in ci, "CI does not run cargo test"
assert "push" in ci, "CI not triggered on push"
print("PASS")
