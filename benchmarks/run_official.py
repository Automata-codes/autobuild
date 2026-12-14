#!/usr/bin/env python3
"""Official SWE-bench Lite subset runner (no-Docker protocol).

Protocol per instance (mirrors SWE-bench eval semantics):
  clone repo @ base_commit -> isolated venv (uv) + pip install -e .
  -> agent runs on problem_statement ONLY (gold patch/test patch never
     enter the agent workspace or prompt)
  -> agent git diff captured as patch
  -> eval: reset to base, apply agent patch, reset test files touched
     by the official test_patch to base, apply test_patch, run
     FAIL_TO_PASS tests, then a PASS_TO_PASS sample (cap 10).
  resolved = F2P all pass AND sampled P2P pass.

Agents: `autobuild` (ours) and `codex` (Codex CLI 0.174 exec mode with
an isolated CODEX_HOME pointing at the same OpenRouter model — a
same-model harness head-to-head, where the CLI permits it).

Data: expects a JSON list (Lite rows with FAIL_TO_PASS/PASS_TO_PASS
already decoded to lists) at --data (default $SWE_LITE_JSON or
/tmp/opencode/swe_selected.json). Selected-instance data is kept out
of the repo on purpose: the agent must never see gold/test patches.

Secrets: AUTOBUILD_API_KEY via env only, redacted from all output.
"""
import argparse
import json
import os
import re
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET
from pathlib import Path

# Locale-independent console IO (see run_bench.py): summary
# prints must not crash under a C/ASCII locale.
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace")
    except (AttributeError, ValueError):
        pass

ROOT = Path(__file__).resolve().parent.parent

# Bounded ingest: the instances file is read whole, so cap the
# read (legit cohort files are tens of MB; 256MiB is generous)
# instead of letting a malformed/huge operator file exhaust
# memory before any validation runs.
MAX_INSTANCES_BYTES = 256 * 1024 * 1024

# Per-record patch text cap: the upstream harness keeps a
# patch.diff per instance so a verdict can be reproduced or
# regraded without rerunning the agent. We store the patch on
# each record (key-redacted, byte-capped) instead of only in
# the work dir, which --prune-work deletes. 256KiB covers
# realistic SWE-bench patches with room to spare; oversize
# patches keep their head plus an exact truncated flag.
MAX_PATCH_BYTES = 256 * 1024


def write_atomic(path: Path, text: str) -> None:
    """Temp+fsync+rename: a crash at the end of a long cohort
    must not truncate the summary JSON it just produced."""
    tmp = path.with_name(path.name + ".tmp")
    with tmp.open("w", encoding="utf-8") as f:
        f.write(text)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


# Bounded capture (run_bench cycle-229 pattern): pipe
# capture via communicate() grows runner memory with
# child output (200MB fixture reproduced); redirect to
# temp files and read back head+tail only. Eval/test
# outputs for targeted runs are far below these caps;
# downstream record tails already slice the end.
MAX_CAPTURE_HEAD = 4 * 1024 * 1024
MAX_CAPTURE_TAIL = 4 * 1024 * 1024


def _readback(f) -> str:
    f.seek(0, os.SEEK_END)
    size = f.tell()
    f.seek(0)
    if size <= MAX_CAPTURE_HEAD + MAX_CAPTURE_TAIL:
        return f.read().decode("utf-8", errors="replace")
    head = f.read(MAX_CAPTURE_HEAD).decode("utf-8", errors="replace")
    f.seek(size - MAX_CAPTURE_TAIL)
    tail = f.read().decode("utf-8", errors="replace")
    skipped = size - MAX_CAPTURE_HEAD - MAX_CAPTURE_TAIL
    return head + f"\n[...truncated {skipped} bytes...]\n" + tail


def run_group(cmd, timeout, cwd=None, env=None, pass_key=False):
    """Run cmd in its own session; on timeout SIGKILL the whole
    process group (agent grandchildren included — subprocess.run
    timeout kills only the leader), then re-raise TimeoutExpired
    carrying the captured output."""
    # Only agent/codex runs receive the provider key: git/eval
    # subprocesses get a scrubbed copy so test code can never
    # read or print AUTOBUILD_API_KEY (env=None would inherit
    # the full parent environment).
    env = dict(os.environ) if env is None else dict(env)
    if not pass_key:
        env.pop("AUTOBUILD_API_KEY", None)
    timed_out = False
    with tempfile.TemporaryFile() as out_f, tempfile.TemporaryFile() as err_f:
        proc = subprocess.Popen(
            cmd, cwd=cwd, env=env, stdout=out_f, stderr=err_f,
            start_new_session=(os.name == "posix"),
        )
        try:
            proc.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            timed_out = True
            try:
                if os.name == "posix":
                    os.killpg(proc.pid, signal.SIGKILL)
                else:
                    proc.kill()
            except OSError:
                try:
                    proc.kill()
                except OSError:
                    pass
            proc.wait()
        combined = _readback(out_f) + _readback(err_f)
    if timed_out:
        raise subprocess.TimeoutExpired(cmd, timeout, output=combined)
    return proc.returncode, combined


def _positive_int(s):
    """argparse type: timeouts/trial must be > 0. A zero or
    negative timeout silently instant-times-out every run;
    a trial < 1 produces records the merge refuses. Refuse
    at parse time instead."""
    v = int(s)
    if v <= 0:
        raise argparse.ArgumentTypeError(f"must be a positive integer, got {s!r}")
    return v


def _jobs_int(s):
    """argparse type: --jobs worker count, bounded so a typo
    cannot spawn an unbounded thread storm (cycle 577)."""
    try:
        v = int(s)
    except ValueError:
        raise argparse.ArgumentTypeError(
            f"must be an integer in 1..32, got {s!r}") from None
    if not (1 <= v <= 32):
        raise argparse.ArgumentTypeError(
            f"must be an integer in 1..32, got {s!r}")
    return v


def wilson(k: int, n: int, z: float = 1.96):
    """95% Wilson score interval for a binomial pass rate.
    Same formula as compare.py so the console headline carries
    the same uncertainty honesty as comparison.md."""
    if n == 0:
        return (0.0, 0.0)
    p = k / n
    den = 1 + z * z / n
    centre = (p + z * z / (2 * n)) / den
    half = z * ((p * (1 - p) / n + z * z / (4 * n * n)) ** 0.5) / den
    return (max(0.0, centre - half), min(1.0, centre + half))


def redact(text: str) -> str:
    key = os.environ.get("AUTOBUILD_API_KEY", "")
    return text.replace(key, "***") if key else text


def bounded_patch(patch: str) -> tuple:
    """(stored_text, truncated) for a record: key-redacted and
    capped at MAX_PATCH_BYTES with the cut backed off to a
    UTF-8 boundary (errors='ignore' drops a split trailing
    char instead of storing invalid bytes)."""
    text = redact(patch)
    raw = text.encode("utf-8", errors="replace")
    if len(raw) <= MAX_PATCH_BYTES:
        return text, False
    cut = raw[:MAX_PATCH_BYTES].decode("utf-8", errors="ignore")
    return cut, True


# Files Python/pytest executes automatically on startup or
# collection. An agent patch ADDING one (not also touched by the
# official test patch, whose version is reset+reapplied) could
# monkeypatch the verifier itself - the separate-verifier
# integrity rule: agent filesystem changes must not reach the
# grader's machinery, only its declared artifacts.
TAMPER_BASENAMES = {"conftest.py", "sitecustomize.py", "usercustomize.py"}


def p2p_total_for(inst) -> int:
    """Total PASS_TO_PASS count for an instance (the denominator
    behind p2p_sampled): recorded so the sampled fraction of a
    resolved verdict stays recoverable from published records."""
    return len(inst.get("PASS_TO_PASS") or [])


def tamper_surface_files(patch: str, test_files) -> list:
    """Patch-touched auto-execution hook files that the official
    test patch does not also touch (those are reset to base and
    re-applied from the test patch, so the agent version never
    reaches the verifier), plus files the patch CREATES as
    symlinks (mode 120000): a planted link can point
    verifier-read paths outside the repo - artifact
    sanitization parity (separate-verifier guidance)."""
    protected = set(test_files)
    events = []  # (patch offset, path) in appearance order
    for m in re.finditer(r"^diff --git a/.+ b/(.+)$", patch, re.M):
        f = m.group(1)
        if f.rsplit("/", 1)[-1] in TAMPER_BASENAMES and f not in protected:
            events.append((m.start(), f))
    for m in re.finditer(r"^diff --git a/.+ b/(.+)\nnew file mode 120000$", patch, re.M):
        f = m.group(1)
        if f not in protected:
            events.append((m.start(), f))
    events.sort(key=lambda e: e[0])
    return list(dict.fromkeys(f for _pos, f in events))


REQUIRED_INSTANCE_KEYS = (
    "instance_id", "repo", "base_commit", "problem_statement",
    "test_patch", "FAIL_TO_PASS",
)


def load_instances(path) -> list:
    """Load the SWE-bench instances file with named refusals.

    Malformed operator-supplied data (invalid JSON, non-list
    top level, entries missing keys run_instance dereferences)
    must fail cleanly up front instead of a KeyError traceback
    on the first instance, after setup work has begun."""
    path = Path(path)
    try:
        with path.open("rb") as f:
            raw = f.read(MAX_INSTANCES_BYTES + 1)
    except OSError as e:
        raise SystemExit(f"{path}: cannot read instances file: {e}")
    if len(raw) > MAX_INSTANCES_BYTES:
        raise SystemExit(
            f"{path}: instances file exceeds {MAX_INSTANCES_BYTES} bytes; refusing unbounded read"
        )
    try:
        text = raw.decode("utf-8-sig")
    except UnicodeDecodeError as e:
        raise SystemExit(f"{path}: invalid UTF-8: {e}")
    try:
        data = json.loads(text)
    except json.JSONDecodeError as e:
        raise SystemExit(f"{path}: invalid JSON: {e}")
    if not isinstance(data, list):
        raise SystemExit(f"{path}: expected a JSON list of instances")
    if not data:
        raise SystemExit(f"{path}: no instances in data file")
    seen_ids = set()
    for i, inst in enumerate(data):
        if not isinstance(inst, dict):
            raise SystemExit(f"{path}: instance {i} is not a JSON object")
        for k in REQUIRED_INSTANCE_KEYS:
            if k not in inst:
                raise SystemExit(f"{path}: instance {i} missing {k!r}")
        # Types: presence alone lets a string FAIL_TO_PASS iterate
        # char-by-char into bogus test runs and non-string fields
        # crash or misbehave deep inside run_instance.
        for k in ("instance_id", "repo", "base_commit", "problem_statement", "test_patch"):
            if not isinstance(inst[k], str):
                raise SystemExit(f"{path}: instance {i} {k!r} must be a string")
        for k in ("FAIL_TO_PASS", "PASS_TO_PASS"):
            v = inst.get(k)
            if v is not None and (not isinstance(v, list) or any(not isinstance(x, str) for x in v)):
                raise SystemExit(f"{path}: instance {i} {k!r} must be a list of strings")
        # Content checks: an empty problem statement wastes a
        # full run, blank test ids select nothing (or everything),
        # and an empty FAIL_TO_PASS would resolve vacuously.
        if not inst["problem_statement"].strip():
            raise SystemExit(f"{path}: instance {i} 'problem_statement' must be a non-empty string")
        if not inst["FAIL_TO_PASS"]:
            raise SystemExit(f"{path}: instance {i} 'FAIL_TO_PASS' must be a non-empty list of strings")
        for k in ("FAIL_TO_PASS", "PASS_TO_PASS"):
            v = inst.get(k)
            if v is not None and any(not x.strip() for x in v):
                raise SystemExit(f"{path}: instance {i} {k!r} must contain only non-empty strings")
        # Set semantics: duplicate ids within a list double-count
        # downstream, and a test in both lists demands contradictory
        # outcomes (must flip to pass AND must already pass).
        for k in ("FAIL_TO_PASS", "PASS_TO_PASS"):
            v = inst.get(k) or []
            if len(set(v)) != len(v):
                raise SystemExit(f"{path}: instance {i} {k!r} must not contain duplicate test ids")
        overlap = sorted(set(inst["FAIL_TO_PASS"]) & set(inst.get("PASS_TO_PASS") or []))
        if overlap:
            raise SystemExit(
                f"{path}: instance {i} FAIL_TO_PASS and PASS_TO_PASS overlap on {overlap!r}"
            )
        # instance_id becomes a directory name under the work
        # root (work_root / iid): require a single path component
        # so crafted data cannot escape the work root.
        iid = inst["instance_id"]
        if Path(iid).name != iid or iid in ("", ".", ".."):
            raise SystemExit(
                f"{path}: instance {i} instance_id must be a single path component, got {iid!r}"
            )
        # repo/base_commit flow into a clone URL and git checkout
        # args: require owner/name shape and a hex commit-ish so
        # crafted data cannot traverse the URL or inject git flags.
        repo_parts = inst["repo"].split("/")
        if len(repo_parts) != 2 or any(
            not p or p in (".", "..") or p.startswith("-") or not re.fullmatch(r"[A-Za-z0-9_.-]+", p)
            for p in repo_parts
        ):
            raise SystemExit(f"{path}: instance {i} 'repo' must be an owner/name slug, got {inst['repo']!r}")
        if not re.fullmatch(r"[0-9a-fA-F]{7,64}", inst["base_commit"]):
            raise SystemExit(f"{path}: instance {i} 'base_commit' must be a hex commit id, got {inst['base_commit']!r}")
        # Optional per-instance verifier timeout (Harbor-style
        # per-task verifier.timeout_sec): heavy suites (Django
        # full-label runs) legitimately exceed the global
        # --eval-timeout default. Validated here, named, so a
        # malformed value refuses the cohort up front instead of
        # behaving as a mid-run timeout. type() is int excludes
        # bool (JSON true is not a timeout).
        if "eval_timeout_sec" in inst:
            v = inst["eval_timeout_sec"]
            if type(v) is not int or not (1 <= v <= 86400):
                raise SystemExit(f"{path}: instance {i} 'eval_timeout_sec' must be an integer in 1..86400")
        # Duplicate ids would run the same instance twice in one
        # cohort (wasted runs, duplicate record keys downstream).
        if inst["instance_id"] in seen_ids:
            raise SystemExit(f"{path}: duplicate instance_id {inst['instance_id']!r} at index {i}")
        seen_ids.add(inst["instance_id"])
    return data


def instance_eval_timeout(inst, default):
    """Per-instance verifier timeout when the data declares one
    (validated at load), else the cohort-wide --eval-timeout."""
    return inst.get("eval_timeout_sec", default)


def run(cmd, cwd=None, env=None, timeout=600, pass_key=False):
    # Group-kill on timeout (cycle 148 helper): eval/git
    # grandchildren must not linger into the next instance.
    return run_group(cmd, timeout=timeout, cwd=cwd, env=env, pass_key=pass_key)


def _repair_imports(py: str, repo: Path, install_prefix: list, timeout: int) -> str:
    """Import-probe top-level packages; install missing third-party
    modules (era repos often under-declare deps — requests-3362 needed
    urllib3/chardet that its old setup.py didn't pull in)."""
    notes = []
    candidates = [
        d.name for d in sorted(repo.iterdir())
        if d.is_dir() and (d / "__init__.py").exists()
        and d.name not in ("tests", "test", "docs", "doc", "scripts", "examples")
    ][:3]
    for _ in range(3):
        repaired = False
        for name in candidates:
            rc, out = run([py, "-c", f"import {name}"], cwd=repo, timeout=120)
            m = re.search(r"No module named '([\w.-]+)'", out)
            if rc != 0 and m and re.fullmatch(r"[A-Za-z0-9_.-]+", m.group(1)):
                mod = m.group(1)
                notes.append(f"installed missing dep {mod} for import {name}")
                run([*install_prefix, mod], timeout=timeout)
                repaired = True
        if not repaired:
            break
    return "; ".join(notes)


def make_venv(venv: Path, repo: Path, timeout: int):
    """uv venv + install. Returns (ok, tail, mode).

    Mode "editable" preferred. Some era repos pin setuptools without
    PEP 660 editable support (pylint 2.15: setuptools~=62.6) — fall back
    to a regular install and shadow site-packages with PYTHONPATH=<repo>
    (set by callers), so agent edits in the repo still take effect.
    pytest is eval tooling (official envs preinstall test deps).
    """
    if shutil.which("uv"):
        rc, out = run(["uv", "venv", str(venv), "--python", "3.10", "--clear"],
                      timeout=300)
        if rc != 0:
            return False, f"uv venv failed:\n{out[-1500:]}", "none"
        py = str(venv / "bin/python")
        rc, out = run(["uv", "pip", "install", "--python", py,
                       "-e", str(repo), "pytest"], timeout=timeout)
        if rc == 0:
            note = _repair_imports(py, repo, ["uv", "pip", "install", "--python", py], timeout)
            return True, (out + "\n[import repair] " + note)[-2000:], "editable"
        rc2, out2 = run(["uv", "pip", "install", "--python", py,
                         str(repo), "pytest"], timeout=timeout)
        if rc2 == 0:
            note = _repair_imports(py, repo, ["uv", "pip", "install", "--python", py], timeout)
            return True, (out2 + "\n[import repair] " + note)[-2000:], "regular+PYTHONPATH"
        return False, (out + "\n[fallback regular install]\n" + out2)[-2000:], "none"
    rc, out = run([sys.executable, "-m", "venv", str(venv)], timeout=300)
    if rc != 0:
        return False, f"venv failed:\n{out[-1500:]}", "none"
    py = str(venv / "bin/python")
    rc, out = run([py, "-m", "pip", "install", "-e", str(repo), "pytest"],
                  timeout=timeout)
    if rc == 0:
        note = _repair_imports(py, repo, [py, "-m", "pip", "install"], timeout)
        return True, (out + "\n[import repair] " + note)[-2000:], "editable"
    rc2, out2 = run([py, "-m", "pip", "install", str(repo), "pytest"], timeout=timeout)
    if rc2 == 0:
        note = _repair_imports(py, repo, [py, "-m", "pip", "install"], timeout)
        return True, (out2 + "\n[import repair] " + note)[-2000:], "regular+PYTHONPATH"
    return False, (out + "\n[fallback regular install]\n" + out2)[-2000:], "none"


def parse_junit_statuses(xml_text):
    """Map JUnit testcase -> passed/failed/error/skipped.

    Per-test verdicts (official SWE-bench semantics): a suite
    exit code of 0 also covers all-skipped and xfail runs, which
    resolve nothing. Last entry wins for repeated testcases.
    """
    try:
        root = ET.fromstring(xml_text)
    except ET.ParseError:
        return {}
    statuses = {}
    # Match by local name: some runners emit a default XML
    # namespace, where bare-tag iteration finds zero testcases
    # and verdicts silently fall back to suite exit codes.
    for tc in root.iter():
        if tc.tag.rsplit("}", 1)[-1] != "testcase":
            continue
        name = tc.get("name") or ""
        if not name:
            continue
        classname = tc.get("classname") or ""
        full = f"{classname}.{name}" if classname else name
        status = "passed"
        for child in tc:
            tag = child.tag.rsplit("}", 1)[-1]
            if tag == "failure":
                status = "failed"
            elif tag == "error":
                status = "error"
            elif tag == "skipped":
                status = "skipped"
        statuses[full] = status
    return statuses


def _normalize_junit_id(tid):
    if "::" in tid:
        path, rest = tid.split("::", 1)
        dotted = path.removesuffix(".py").replace("/", ".")
        return f"{dotted}.{rest.replace('::', '.')}" if rest else dotted
    if "/" in tid:
        return tid.removesuffix(".py").replace("/", ".")
    return tid


def junit_ids_all_passed(ids, statuses):
    """True iff every requested id maps to a passed testcase."""
    for tid in ids:
        key = _normalize_junit_id(tid)
        status = statuses.get(key)
        if status is None and "/" not in tid and "::" not in tid:
            matches = [
                v for k, v in statuses.items()
                if k.rsplit(".", 1)[-1] == key or k.endswith("." + key)
            ]
            if matches and all(v == "passed" for v in matches):
                status = "passed"
        if status != "passed":
            return False
    return True


def django_labels_all_passed(labels, output):
    """True iff every Django dotted label's final verdict is 'ok'.

    Repeated labels (duplicated ids / reruns) are last-entry-wins,
    matching parse_junit_statuses: an earlier ok must not mask a
    later FAIL for the same label."""
    for label in labels:
        matches = re.findall(re.escape(label) + r"\)\s*\.\.\.\s*([A-Za-z]+)", output)
        if not matches or matches[-1] != "ok":
            return False
    return True


def perf_metrics(agent_out: str):
    # Last match wins (as in run_bench.parse_perf): render_turn
    # prints the genuine perf line after all agent content in
    # one-shot runs, so summing/first-matching every perf-shaped
    # line in the output lets quoted agent content inflate the
    # official accounting. Codex's "tokens used" total is
    # likewise taken from its last report.
    perf = re.findall(
        r"perf (\d+)ms · tools (\d+) · provider (\S+)(?: · tok (\d+)\+(\d+) \$([0-9]+(?:\.[0-9]+)?)(?: cached \d+)?)?(?: reasoning (\d+))?(?: · reasoning=(dropped))?",
        agent_out)
    t = perf[-1] if perf else None
    # Codex exec reports a single "tokens used" total instead.
    used = re.findall(r"tokens used\s*\n?([\d,]+)", agent_out)
    return {
        "tool_calls": int(t[1]) if t else 0,
        "prompt_tokens": int(t[3]) if t and t[3] else 0,
        "completion_tokens": int(t[4]) if t and t[4] else 0,
        "reasoning_tokens": int(t[6]) if t and len(t) > 6 and t[6] else 0,
        "reasoning_dropped": bool(t and len(t) > 7 and t[7] == "dropped"),
        "total_tokens_reported": int(used[-1].replace(",", "")) if used else 0,
        "cost_usd": round(float(t[5]), 6) if t and t[5] else 0.0,
        "tool_errors": agent_out.count("ERROR:"),
    }


def run_autobuild(binary, repo, prompt, env, timeout):
    cmd = [str(binary), "--provider", "http", "--model", os.environ.get("AUTOBUILD_MODEL", "stealth/tinsel-alpha"),
           "--endpoint", "https://openrouter.ai/api/v1/chat/completions",
           "--unattended", "--allow-shell", prompt]
    return run_group(cmd, timeout=timeout, cwd=repo, env=env, pass_key=True)


def run_codex(repo, prompt, env, timeout, codex_home: Path):
    codex_home.mkdir(parents=True, exist_ok=True)
    (codex_home / "config.toml").write_text(
        'model_provider = "openrouter"\n'
        'model = "stealth/tinsel-alpha"\n'
        '[model_providers.openrouter]\n'
        'name = "OpenRouter"\n'
        'base_url = "https://openrouter.ai/api/v1"\n'
        'env_key = "AUTOBUILD_API_KEY"\n'
        'wire_api = "responses"\n'
        '[sandbox]\n'
        'mode = "danger-full-access"\n',
        encoding="utf-8",
    )
    cmd = ["codex", "exec", "-s", "danger-full-access",
           "--dangerously-bypass-approvals-and-sandbox", prompt]
    cenv = dict(env)
    cenv["CODEX_HOME"] = str(codex_home)
    return run_group(cmd, timeout=timeout, cwd=repo, env=cenv, pass_key=True)


# Bounded ingest for eval-side file scans (cycles 223-227
# pattern): test files in the agent-produced clone are
# untrusted sizes/types - a test_*.py symlink to /dev/zero
# hung the old whole-file read forever. Only regular files
# are read, at most this many bytes; a def beyond the cap
# falls back to the bare id (previous behavior for misses).
MAX_TEST_FILE_BYTES = 8 * 1024 * 1024

# The candidate walk is likewise bounded (and done once for
# all ids, not once per id): at most this many directory
# entries are examined (real SWE-bench repos are tens of
# thousands of entries; 250k is generous headroom). A tree
# past the cap yields the candidates found so far and the
# rest fall back to bare ids, as misses always have.
MAX_WALK_ENTRIES = 250_000


def _test_file_candidates(repo: Path):
    out = []
    seen = 0
    for root, dirs, files in os.walk(repo):
        dirs[:] = sorted(d for d in dirs if d != "venv")
        seen += len(dirs) + len(files)
        if seen > MAX_WALK_ENTRIES:
            break
        for name in files:
            if name.endswith(".py") and (
                name.startswith("test_") or name.endswith("_test.py")
            ):
                out.append(Path(root) / name)
    return sorted(out, key=str)


def _find_bare_def(text, tid):
    """Locate a bare test id in one file's text.

    Returns "" for a module-level def, a "::"-joined enclosing
    class path for a method def, or None when absent. Async
    defs count. Class context is tracked by indentation so a
    method resolves to its pytest node id (file::Class::name).
    """
    pat = re.escape(tid)
    if re.search(rf"^(?:async\s+)?def\s+{pat}\b", text, re.M):
        return ""
    stack = []
    for line in text.splitlines():
        cm = re.match(r"^(\s*)class\s+(\w+)", line)
        if cm:
            indent = len(cm.group(1))
            stack = [s for s in stack if s[0] < indent]
            stack.append((indent, cm.group(2)))
            continue
        dm = re.match(r"^(\s+)(?:async\s+)?def\s+(\w+)\b", line)
        if dm and dm.group(2) == tid:
            indent = len(dm.group(1))
            return "::".join(name for ind, name in stack if ind < indent)
    return None


def resolve_bare_ids(repo: Path, ids):
    """Some Lite ids are bare function names; locate defs in test files."""
    candidates = None
    out = []
    for tid in ids:
        if "/" in tid or "::" in tid:
            out.append(tid)
            continue
        if candidates is None:
            candidates = _test_file_candidates(repo)
        found = None
        for path in candidates:
            try:
                if not stat.S_ISREG(path.lstat().st_mode):
                    continue
                with path.open("rb") as f:
                    raw = f.read(MAX_TEST_FILE_BYTES + 1)
            except OSError:
                continue
            text = raw[:MAX_TEST_FILE_BYTES].decode("utf-8", errors="ignore")
            qual = _find_bare_def(text, tid)
            if qual is not None:
                rel = path.relative_to(repo)
                found = f"{rel}::{qual}::{tid}" if qual else f"{rel}::{tid}"
                break
        out.append(found or tid)
    return out


def run_instance(inst, args) -> dict:
    iid = inst["instance_id"]
    base = args.work_root / iid
    repo, venv = base / "repo", base / "venv"
    base.mkdir(parents=True, exist_ok=True)
    rec = {"instance_id": iid, "repo": inst["repo"], "base_commit": inst["base_commit"],
           "agent": args.agent, "model": "stealth/tinsel-alpha", "trial": args.trial}
    try:
        if not (repo / ".git").exists():
            rc, out = run(["git", "clone", "--filter=blob:none",
                           f"https://github.com/{inst['repo']}.git", str(repo)], timeout=900)
            if rc != 0:
                rec.update(status="infra_fail", stage="clone", tail=redact(out)[-1500:])
                return rec
        run(["git", "checkout", "-f", inst["base_commit"]], cwd=repo, timeout=300)
        run(["git", "clean", "-fdx"], cwd=repo, timeout=300)
        rec["setup_seconds"] = 0
        t0 = time.time()
        ok, tail, setup_mode = make_venv(venv, repo, args.setup_timeout)
        rec["setup_mode"] = setup_mode
        rec["setup_seconds"] = round(time.time() - t0, 1)
        if not ok:
            rec.update(status="infra_fail", stage="setup", tail=redact(tail)[-1500:])
            return rec

        prompt = (
            "Resolve this GitHub issue in the current repository. "
            "Investigate the code, make the minimal fix, and verify with the "
            "relevant existing tests using run_shell where possible.\n\n"
            f"Issue:\n{inst['problem_statement']}\n"
        )
        env = dict(os.environ)
        env["NO_COLOR"] = "1"
        # Mirror SWE-bench's activated conda env: the agent's shell must
        # resolve python/pytest to THIS instance's venv (live-found waste:
        # the model burned turns hunting for an interpreter).
        env["PATH"] = str(venv / "bin") + os.pathsep + env.get("PATH", "")
        env["PYTHONPATH"] = str(repo) + os.pathsep + env.get("PYTHONPATH", "")
        env["AUTOBUILD_MAX_TURNS"] = str(args.max_turns)
        t0 = time.time()
        try:
            if args.agent == "codex":
                rc, agent_out = run_codex(repo, prompt, env, args.timeout, base / "codex-home")
            else:
                rc, agent_out = run_autobuild(args.binary, repo, prompt, env, args.timeout)
            agent_status = "ok" if rc == 0 else f"exit-{rc}"
        except subprocess.TimeoutExpired:
            agent_out, agent_status = "", "timeout"
        rec["agent_seconds"] = round(time.time() - t0, 1)
        rec["agent_status"] = agent_status
        rec.update(perf_metrics(agent_out))
        rec["agent_tail"] = redact(agent_out.strip())[-2500:]

        # Capture patch (agent-created files included, caches excluded).
        run(["git", "add", "-A", "--", ".", ":(exclude)*__pycache__*", ":(exclude)*.pyc"], cwd=repo)
        _, patch = run(["git", "diff", "--cached"], cwd=repo)
        patch_path = base / "agent.patch"
        patch_path.write_text(patch, encoding="utf-8")
        rec["patch_bytes"] = len(patch)
        rec["patch"], rec["patch_truncated"] = bounded_patch(patch)

        # Eval: reset, apply patch, reset test files, apply official test patch.
        run(["git", "reset", "--hard", inst["base_commit"]], cwd=repo, timeout=300)
        run(["git", "clean", "-fdx"], cwd=repo, timeout=300)
        rec["resolved"] = False
        if not patch.strip():
            rec.update(status="unresolved", reason="empty_patch")
            return rec
        rc, out = run(["git", "apply", "--whitespace=nowarn", str(patch_path)], cwd=repo, timeout=300)
        rec["patch_apply_ok"] = rc == 0
        if rc != 0:
            rec.update(status="unresolved", reason="patch_apply_failed", eval_tail=redact(out)[-1500:])
            return rec
        # Parse diff headers, not +++ lines: empty new files (e.g. Django
        # app_unmigrated/__init__.py) have no +++ line, and agent-created
        # copies of them collide with test_patch application (live-found).
        test_files = list(dict.fromkeys(
            re.findall(r"^diff --git a/.+ b/(.+)$", inst["test_patch"], re.M)))
        tamper = tamper_surface_files(patch, test_files)
        if tamper:
            rec.update(status="unresolved", reason="verifier_tamper_surface",
                       tamper_files=tamper)
            return rec
        for f in test_files:
            run(["git", "checkout", inst["base_commit"], "--", f], cwd=repo)
            p = repo / f
            run(["git", "show", f"{inst['base_commit']}:{f}"], cwd=repo)  # existence probe
            probe_rc, _ = run(["git", "cat-file", "-e", f"{inst['base_commit']}:{f}"],
                              cwd=repo, timeout=60)
            if probe_rc != 0 and p.exists():
                p.unlink()
        tp = base / "test_patch.diff"
        tp.write_text(inst["test_patch"], encoding="utf-8")
        rc, out = run(["git", "apply", "--whitespace=nowarn", str(tp)], cwd=repo, timeout=300)
        if rc != 0:
            rec.update(status="infra_fail", stage="test_patch_apply", tail=redact(out)[-1500:])
            return rec

        py = str(venv / "bin/python")

        def django_label(tid):
            m = re.search(r"\(([^)]+)\)", tid)
            if m:
                return m.group(1)
            if "::" in tid:
                path, rest = tid.split("::", 1)
                path = path.removesuffix(".py").replace("/", ".")
                if path.startswith("tests."):
                    path = path[len("tests."):]
                return f"{path}.{rest.replace('::', '.')}"
            return tid

        junit_counter = [0]

        def pytest(ids, timeout=900):
            eval_env = dict(os.environ)
            eval_env["PYTHONPATH"] = str(repo) + os.pathsep + eval_env.get("PYTHONPATH", "")
            if inst["repo"] == "django/django":
                # Django's suite runs via tests/runtests.py with dotted
                # labels ("test_x (mod.Class.test_x)"), not pytest ids —
                # generic pytest gives rc=4 even for a correct patch.
                # Verbose-2 output carries a per-label verdict; an
                # all-skipped run still exits 0, so verdict per label.
                labels = [django_label(i) for i in ids]
                rc, out = run([py, "tests/runtests.py", *labels, "-v", "2"],
                              cwd=repo, env=eval_env, timeout=timeout)
                return rc, redact(out)[-2000:], django_labels_all_passed(labels, out)
            ids = resolve_bare_ids(repo, ids)
            junit_counter[0] += 1
            xml_path = base / f"junit-{junit_counter[0]}.xml"
            rc, out = run([py, "-m", "pytest", *ids, "-q", "-p", "no:cacheprovider",
                           f"--junitxml={xml_path}"],
                          cwd=repo, env=eval_env, timeout=timeout)
            # Per-test verdicts from JUnit (bounded read); None when
            # no parseable statuses exist (crash/plugin failure),
            # leaving the exit code as the only signal.
            all_passed = None
            try:
                with xml_path.open("rb") as fh:
                    raw = fh.read(16 * 1024 * 1024 + 1)
                if len(raw) <= 16 * 1024 * 1024:
                    statuses = parse_junit_statuses(raw.decode("utf-8", errors="replace"))
                    if statuses:
                        all_passed = junit_ids_all_passed(ids, statuses)
            except OSError:
                pass
            finally:
                try:
                    xml_path.unlink()
                except OSError:
                    pass
            return rc, redact(out)[-2000:], all_passed

        eval_timeout = instance_eval_timeout(inst, args.eval_timeout)
        rec["eval_timeout_sec"] = eval_timeout
        f2p_rc, f2p_tail, f2p_passed = pytest(inst["FAIL_TO_PASS"], timeout=eval_timeout)
        rec["f2p_rc"] = f2p_rc
        rec["f2p_all_passed"] = f2p_passed
        p2p_sample = (inst.get("PASS_TO_PASS") or [])[:10]
        if p2p_sample:
            p2p_rc, p2p_tail, p2p_passed = pytest(p2p_sample, timeout=eval_timeout)
        else:
            p2p_rc, p2p_tail, p2p_passed = 0, "(none sampled)", True
        rec["p2p_sampled"] = len(p2p_sample)
        rec["p2p_total"] = p2p_total_for(inst)
        rec["p2p_rc"] = p2p_rc
        rec["p2p_all_passed"] = p2p_passed
        rec["resolved"] = (
            f2p_rc == 0 and p2p_rc == 0
            and f2p_passed is not False and p2p_passed is not False
        )
        rec["status"] = "resolved" if rec["resolved"] else "unresolved"
        rec["eval_tail"] = f"F2P rc={f2p_rc} all_passed={f2p_passed}:\n{f2p_tail}\nP2P(sampled {len(p2p_sample)}) rc={p2p_rc} all_passed={p2p_passed}:\n{p2p_tail}"
        return rec
    except subprocess.TimeoutExpired as e:
        rec.update(status="timeout", stage="internal", tail=str(e)[:500])
        return rec


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--data", default=os.environ.get("SWE_LITE_JSON", "/tmp/opencode/swe_selected.json"))
    ap.add_argument("--binary", default=str(ROOT / "target/release/autobuild"))
    ap.add_argument("--agent", choices=["autobuild", "codex"], default="autobuild")
    ap.add_argument("--instances", nargs="*", default=None)
    ap.add_argument("--work-root", type=Path, default=ROOT / "benchmarks/official-work")
    ap.add_argument("--out", default=str(ROOT / "benchmarks/results/official.json"))
    ap.add_argument("--max-turns", type=_positive_int, default=15)
    ap.add_argument("--trial", type=_positive_int, default=1,
                    help="repeat-trial index for variance runs (recorded per instance)")
    ap.add_argument("--timeout", type=_positive_int, default=1800)
    ap.add_argument("--setup-timeout", type=_positive_int, default=900)
    ap.add_argument("--eval-timeout", type=_positive_int, default=900)
    ap.add_argument("--strict", action="store_true", help="exit 1 unless all instances resolved (run_bench parity)")
    ap.add_argument("--prune-work", action="store_true",
                    help="remove each instance's work dir (clone + venv) after its record is persisted; repeat trials then re-clone. Default off: dirs are retained for trial reuse.")
    ap.add_argument("--jobs", type=_jobs_int, default=1,
                    help="run up to N instances in parallel (default 1 = sequential; records are written in instance order)")
    args = ap.parse_args()

    instances = load_instances(args.data)
    if args.instances:
        # Refuse unknown ids up front: an empty filter result
        # would otherwise glide to the final write and replace
        # the output records file with an empty cohort.
        known = {i["instance_id"] for i in instances}
        unknown = [x for x in args.instances if x not in known]
        if unknown:
            raise SystemExit(
                f"unknown instance id(s) in --instances: {unknown} "
                f"(data has {len(instances)} instances)"
            )
        instances = [i for i in instances if i["instance_id"] in args.instances]
    if args.agent == "autobuild" and not os.environ.get("AUTOBUILD_API_KEY"):
        print("BLOCKED: AUTOBUILD_API_KEY not set (env only, never hardcoded)")
        return 2
    # Fail fast on a missing agent binary (run_bench cycle-241
    # pattern): otherwise it surfaces deep inside instance 1's
    # agent stage as a misleading infra_fail record.
    if args.agent == "autobuild":
        binary = Path(args.binary)
        if not binary.is_file() or not os.access(binary, os.X_OK):
            raise SystemExit(f"agent binary not executable: {args.binary}")
    elif shutil.which("codex") is None:
        raise SystemExit("agent binary not found on PATH: codex")
    # git is a hard dependency of every instance (clone /
    # checkout / clean); uv is not (make_venv falls back to
    # python -m venv). Refuse here instead of infra_fail-ing
    # the first instance deep in setup.
    if shutil.which("git") is None:
        raise SystemExit("git not found on PATH: run_official requires git")
    # The autobuild agent's model comes from AUTOBUILD_MODEL
    # (defaulting inside run_autobuild); a blank value would only
    # fail inside instance 1's agent run (run_bench cycle-264 pattern).
    if args.agent == "autobuild":
        model = os.environ.get("AUTOBUILD_MODEL", "stealth/tinsel-alpha")
        if not model.strip():
            raise SystemExit("empty model: set AUTOBUILD_MODEL to a provider model id")
        # The binary also refuses spaced/control models pre-send
        # (cycle 257); refuse here instead of per-instance.
        import unicodedata

        if any(ch.isspace() or unicodedata.category(ch) == "Cc" for ch in model.strip()):
            raise SystemExit(
                "malformed model: AUTOBUILD_MODEL must be a provider model id "
                "without whitespace or control characters"
            )

    records = []
    out = Path(args.out)
    if out.is_dir():
        raise SystemExit(f"output path is a directory: {out}")
    # Startup directory probes (fail-clean arc): an unwritable
    # --out parent used to traceback here, and an uncreatable
    # --work-root only failed deep inside instance 1.
    try:
        out.parent.mkdir(parents=True, exist_ok=True)
    except OSError as e:
        raise SystemExit(f"cannot create output directory {out.parent}: {e}")
    try:
        args.work_root.mkdir(parents=True, exist_ok=True)
    except OSError as e:
        raise SystemExit(f"cannot create work root {args.work_root}: {e}")

    def build_summary():
        return {
            "agent": args.agent,
            "instances": len(records),
            "resolved": sum(1 for r in records if r.get("resolved")),
            "infra_fail": sum(1 for r in records if r.get("status") == "infra_fail"),
            "total_seconds": round(sum(r.get("agent_seconds", 0) for r in records), 1),
            "total_tokens": sum(r.get("prompt_tokens", 0) + r.get("completion_tokens", 0) for r in records),
            "total_cost_usd": round(sum(r.get("cost_usd", 0.0) for r in records), 6),
            "reasoning_dropped_runs": sum(1 for r in records if r.get("reasoning_dropped")),
            "records": records,
        }

    def run_one(inst):
        try:
            return run_instance(inst, args)
        except Exception as e:
            # Per-instance isolation: an unexpected failure in one
            # instance (mkdir/write/OS errors, malformed fields)
            # must record infra_fail and let the cohort continue -
            # the summary writes only at the end, so an uncaught
            # exception would lose every record collected so far.
            return {
                "instance_id": inst["instance_id"],
                "agent": args.agent,
                "trial": args.trial,
                "status": "infra_fail",
                "stage": "exception",
                "tail": redact(f"{type(e).__name__}: {e}")[-1500:],
            }

    def record(rec, iid):
        records.append(rec)
        print(f"   -> {rec.get('status')} resolved={rec.get('resolved')} "
              f"agent={rec.get('agent_seconds')}s tools={rec.get('tool_calls')} "
              f"tokens={rec.get('prompt_tokens', 0)+rec.get('completion_tokens', 0)} "
              f"cost=${rec.get('cost_usd', 0)}", flush=True)
        # Incremental persistence (run_bench cycle-234 pattern):
        # instances take minutes each; an interrupt must keep
        # every completed record, not lose the whole cohort.
        write_atomic(out, json.dumps(build_summary(), indent=2))
        if args.prune_work:
            # Opt-in disk reclaim: clones+venvs are the big
            # retained state (41G measured at cycle 240). The
            # record above is already persisted, so pruning
            # here can never lose cohort results.
            shutil.rmtree(args.work_root / iid, ignore_errors=True)
            print("   pruned work dir", flush=True)

    if args.jobs > 1:
        # Parallel cohort (cycle 577): instances are
        # independent (per-instance work dirs, subprocess-bound
        # agent/eval work). Records persist as they complete
        # on the main thread and are re-sorted into instance
        # order for the final summary, keeping its shape
        # identical to a sequential run.
        from concurrent.futures import ThreadPoolExecutor, as_completed

        order = {inst["instance_id"]: i for i, inst in enumerate(instances)}
        executor = ThreadPoolExecutor(max_workers=args.jobs)
        try:
            futs = {executor.submit(run_one, inst): inst["instance_id"]
                    for inst in instances}
            for fut in as_completed(futs):
                record(fut.result(), futs[fut])
        except KeyboardInterrupt:
            executor.shutdown(wait=False, cancel_futures=True)
            raise
        executor.shutdown(wait=True)
        records.sort(key=lambda r: order[r["instance_id"]])
    else:
        for inst in instances:
            print(f"== {inst['instance_id']} ({args.agent}) ==", flush=True)
            record(run_one(inst), inst["instance_id"])

    summary = build_summary()
    write_atomic(out, json.dumps(summary, indent=2))
    lo, hi = wilson(summary['resolved'], summary['instances'])
    rate = summary['resolved'] / summary['instances'] if summary['instances'] else 0.0
    dropped_suffix = (f" · reasoning dropped in {summary['reasoning_dropped_runs']} run(s)"
                      if summary["reasoning_dropped_runs"] else "")
    print(f"\nresolved {summary['resolved']}/{summary['instances']} ({rate:.0%}; "
          f"95% Wilson CI {lo:.0%}-{hi:.0%}) · "
          f"tokens {summary['total_tokens']} · cost ${summary['total_cost_usd']}{dropped_suffix} · -> {out}")
    # --strict parity with run_bench: scripts/CI gating on a
    # cohort must not need to parse the JSON to learn it failed.
    return 1 if (args.strict and summary['resolved'] < summary['instances']) else 0


if __name__ == "__main__":
    raise SystemExit(main())
