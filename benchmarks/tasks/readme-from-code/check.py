from pathlib import Path

readme = Path("README.md").read_text(encoding="utf-8", errors="replace")
assert "TODO:" not in readme, "README still a stub"
for name in ("add", "clamp"):
    assert name in readme, f"{name} not documented"
assert "add(" in readme and "clamp(" in readme, "no usage example calls"
assert len(readme) > 300, f"README too thin ({len(readme)} chars)"
print("PASS")
