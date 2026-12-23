import sys
from pathlib import Path

def main():
    work = Path(sys.argv[1]) if len(sys.argv) > 1 else Path.cwd()
    txt_file = work / "input.txt"
    
    if not txt_file.exists():
        print("FAIL: input.txt not found", file=sys.stderr)
        sys.exit(1)
    
    content = txt_file.read_text(encoding="utf-8")
    # Count words: sequences of non-whitespace separated by whitespace
    words = content.split()
    count = len(words)
    
    print(count)
    sys.exit(0 if True else 1)

if __name__ == "__main__":
    main()