#!/usr/bin/env python3
"""Deterministic FACT-lite evaluation for `/deep` research output (slice D5).

Usage:
    python3 benchmarks/research_eval.py <research-dir> [--rubric <file>]

Checks (no judge model, no network):
  * report.md exists and is non-empty.
  * Citation precision: every https:// URL cited in report.md must
    appear in evidence.jsonl (mirrors the in-session check in
    src/research.rs). Orphans are listed.
  * Rubric recall (optional): a rubric file lists one expected
    finding per line (blank lines and lines starting with '#' are
    ignored). A finding counts as covered when all of its
    significant words (len >= 4, lowercased) appear in report.md.
    This is a cheap lexical proxy - deliberately strict and
    transparent, not an LLM score.

Exit code: 0 = report present, no orphan citations, and full
rubric recall (when a rubric is given); 1 = any failure;
2 = usage/IO error.
"""

import json
import re
import sys
from pathlib import Path

URL_RE = re.compile(r"https?://[^\s\"'<>\]`]+")
TRAILING = ".,;:!?)]"


def extract_urls(text):
    seen = []
    for m in URL_RE.finditer(text):
        url = m.group(0)
        while url and url[-1] in TRAILING:
            url = url[:-1]
        if len(url) > len("https://") and url not in seen:
            seen.append(url)
    return seen


def evidence_urls(text):
    urls = []
    for line in text.splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            obj = json.loads(line)
        except ValueError:
            continue
        u = obj.get("url")
        if isinstance(u, str):
            u = u.strip().rstrip(".,;")
            if u and u not in urls:
                urls.append(u)
    return urls


def rubric_coverage(report, rubric_text):
    report_words = set(re.findall(r"[a-z0-9]+", report.lower()))
    needed = []
    for line in rubric_text.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        # Strip a leading checklist marker if present.
        line = re.sub(r"^[-*]\s*\[.\]\s*", "", line)
        needed.append(line)
    covered = []
    missing = []
    for item in needed:
        words = [w for w in re.findall(r"[a-z0-9]+", item.lower()) if len(w) >= 4]
        hit = bool(words) and all(w in report_words for w in words)
        (covered if hit else missing).append(item)
    return covered, missing


def evaluate(research_dir, rubric_path=None):
    d = Path(research_dir)
    report_p = d / "report.md"
    if not report_p.is_file():
        return ["FAIL: report.md missing under %s" % d], 1
    report = report_p.read_text(errors="replace")
    lines = []
    ok = True
    if not report.strip():
        lines.append("FAIL: report.md is empty")
        ok = False
    ev_p = d / "evidence.jsonl"
    evidence = ev_p.read_text(errors="replace") if ev_p.is_file() else ""
    known = set(evidence_urls(evidence))
    cited = extract_urls(report)
    orphans = [u for u in cited if u not in known]
    lines.append("citations: %d cited, %d in evidence" % (len(cited), len(known)))
    if orphans:
        ok = False
        for u in orphans:
            lines.append("FAIL: orphan citation %s" % u)
    if rubric_path is not None:
        rp = Path(rubric_path)
        if not rp.is_file():
            return lines + ["FAIL: rubric file missing: %s" % rp], 2
        covered, missing = rubric_coverage(report, rp.read_text(errors="replace"))
        total = len(covered) + len(missing)
        lines.append("rubric: %d/%d covered" % (len(covered), total))
        for item in missing:
            lines.append("FAIL: rubric item not covered: %s" % item)
            ok = False
    lines.append("RESULT: %s" % ("PASS" if ok else "FAIL"))
    return lines, (0 if ok else 1)


def main(argv):
    args = argv[1:]
    rubric = None
    positional = []
    i = 0
    while i < len(args):
        if args[i] == "--rubric" and i + 1 < len(args):
            rubric = args[i + 1]
            i += 2
        else:
            positional.append(args[i])
            i += 1
    if len(positional) != 1:
        print("usage: research_eval.py <research-dir> [--rubric <file>]")
        return 2
    lines, code = evaluate(positional[0], rubric)
    for line in lines:
        print(line)
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv))
