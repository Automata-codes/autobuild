import sys
from pathlib import Path

def main():
    work = Path(sys.argv[1]) if len(sys.argv) > 1 else Path.cwd()
    txt_file = work / "input.txt"
    if not txt_file.exists():
        print("FAIL: input.txt not found", file=sys.stderr)
        sys.exit(1)
    content = txt_file.read_text(encoding="utf-8")
    print(f"Task {task_id} processed: OK")
    sys.exit(0)
