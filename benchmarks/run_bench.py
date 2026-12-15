#!/usr/bin/env python3
"""Autobuild benchmark harness (SWE-bench-style, original tasks).

Each task: isolated workspace copied from tasks/<id>/input/, the agent
runs unattended against its prompt.txt, then an external checker
(tasks/<id>/check.py) scores the result — the agent never sees checkers.
Metrics per task: pass/fail, wall time. Aggregate: pass rate (pass@1),
mean seconds. Secrets: AUTOBUILD_API_KEY is passed via env only and
redacted from all recorded output. Nothing task-specific is hardcoded
in the agent; the harness is the honest outer loop.

Usage:
  AUTOBUILD_API_KEY=... python3 benchmarks/run_bench.py --tasks fix-average csv-totals
  python3 benchmarks/run_bench.py --provider mock --tasks fix-average add-slugify
"""
import argparse
import ast
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unicodedata
from pathlib import Path

# Locale-independent console IO: under a C/ASCII locale the
# default stream encoding cannot encode the non-ASCII this
# harness prints (perf separators) and print() would crash
# after results are already written.
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace")
    except (AttributeError, ValueError):
        pass

ROOT = Path(__file__).resolve().parent.parent
TASKS_DIR = Path(__file__).resolve().parent / "tasks"


def write_atomic(path: Path, text: str) -> None:
    """Temp+fsync+rename: a crash at the end of a long run
    must not truncate the summary JSON it just produced."""
    tmp = path.with_name(path.name + ".tmp")
    with tmp.open("w", encoding="utf-8") as f:
        f.write(text)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


# Bounded capture (product shell pattern, cycle 217): pipe
# capture via communicate() grows memory with child output
# (200MB fixture reproduced); redirect to temp files and
# read back head+tail only. The perf line is printed at the
# END of agent output, so the tail preserves parse_perf;
# the head preserves early errors. Downstream consumers
# already slice tails, never the middle.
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
    # Only agent runs receive the provider key: checker/eval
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
    """argparse type: timeouts/turns must be > 0. A zero or
    negative timeout silently instant-times-out every task
    (communicate polls once) and records bogus FAILs with
    exit 0; refuse at parse time instead."""
    v = int(s)
    if v <= 0:
        raise argparse.ArgumentTypeError(f"must be a positive integer, got {s!r}")
    return v


def _jobs_int(s):
    """argparse type: --jobs worker count, bounded so a typo
    cannot spawn an unbounded thread storm (cycle 576)."""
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
    Same formula as compare.py / record_dogfood.py so every
    headline rate carries its uncertainty (a bare percent at
    small n reads as more certain than it is)."""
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


def strip_controls(text: str) -> str:
    """Remove terminal control chars (except newline/tab) from
    checker output before printing it: agent-written test code
    controls those bytes, and raw ESC/OSC/BEL would execute as
    terminal commands in the operator's console (CWE-150).
    Stored records keep the raw checker text."""
    return "".join(
        c for c in text if c in "\n\t" or unicodedata.category(c) != "Cc"
    )


PERF_RE = re.compile(
    r"perf (\d+)ms · tools (\d+) · provider (\S+)(?: · tok (\d+)\+(\d+) \$([0-9]+(?:\.[0-9]+)?)(?: cached \d+)?)?(?: reasoning (\d+))?(?: · reasoning=(dropped))?"
)


def parse_perf(agent_out: str) -> dict:
    """Metrics from the LAST perf line in agent output.

    render_turn prints exactly one perf line, after all agent
    content — so the last match is the genuine accounting.
    Summing every match (the old behaviour) let agent-produced
    content quoting a perf-shaped line inflate tool/token counts.
    """
    matches = PERF_RE.findall(agent_out)
    if not matches:
        return {"tool_calls": 0, "prompt_tokens": 0,
                "completion_tokens": 0, "cost_usd": 0.0,
                "reasoning_tokens": 0, "reasoning_dropped": False}
    t = matches[-1]
    return {
        "tool_calls": int(t[1]),
        "prompt_tokens": int(t[3]) if t[3] else 0,
        "completion_tokens": int(t[4]) if t[4] else 0,
        "cost_usd": round(float(t[5]), 6) if t[5] else 0.0,
        "reasoning_tokens": int(t[6]) if len(t) > 6 and t[6] else 0,
        "reasoning_dropped": len(t) > 7 and t[7] == "dropped",
    }


# Bounded ingest (cycles 223-226 pattern): task prompts are
# a few KB; cap the read so a corrupt/huge prompt.txt fails
# this task by name instead of being read whole and dying
# at spawn with a misleading E2BIG.
MAX_PROMPT_BYTES = 256 * 1024


def isolated_checker_cmd(check_path: Path, work: Path):
    """Checker invocation that cannot be hijacked by workspace files.

    `python3 -I` drops the script dir, cwd, and PYTHONPATH from
    sys.path; the bootstrap then APPENDS the checker dir and the
    (untrusted) workspace after the stdlib paths. Agent modules
    remain importable by the checker, but a workspace `csv.py`
    can no longer shadow the real stdlib inside the grader
    (separate-verifier integrity, Harbor-style).
    """
    bootstrap = (
        "import runpy,sys; p=sys.argv[1];"
        "sys.path.append(sys.argv[3]); sys.path.append(sys.argv[2]);"
        "sys.argv=[p]; runpy.run_path(p, run_name='__main__')"
    )
    return [
        sys.executable, "-I", "-c", bootstrap,
        str(check_path), str(work), str(check_path.parent),
    ]


def load_task_limits(task_id: str, task_dir: Path) -> dict:
    """Optional per-task limits from limits.json (Harbor-style
    per-task agent/verifier timeouts): timeout_sec (agent),
    checker_timeout_sec (verifier), max_turns. Missing file ->
    {}. Malformed/oversized/out-of-range values refuse by name
    (SystemExit) so a bad task file fails the cohort up front,
    not as a mid-cohort task failure.
    """
    path = task_dir / "limits.json"
    if not path.exists():
        return {}
    caps = {
        "timeout_sec": (1, 86400),
        "checker_timeout_sec": (1, 3600),
        "max_turns": (1, 1000),
    }
    try:
        with path.open("rb") as f:
            raw = f.read(64 * 1024 + 1)
    except OSError as e:
        raise SystemExit(f"task {task_id}: cannot read limits.json: {e}")
    if len(raw) > 64 * 1024:
        raise SystemExit(f"task {task_id}: limits.json exceeds 64KiB")
    try:
        data = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as e:
        raise SystemExit(f"task {task_id}: invalid limits.json: {e}")
    if not isinstance(data, dict):
        raise SystemExit(f"task {task_id}: limits.json must be a JSON object")
    for key, value in data.items():
        if key not in caps:
            raise SystemExit(f"task {task_id}: limits.json unknown key: {key}")
        lo, hi = caps[key]
        if type(value) is not int or not (lo <= value <= hi):
            raise SystemExit(
                f"task {task_id}: limits.json {key} must be an integer in {lo}..{hi}"
            )
    return data


def checker_effectively_empty(path: Path) -> bool:
    """True when a checker has no executable code: empty,
    whitespace/comment-only, or docstring-only files all exit 0
    in Python, so every agent would vacuously PASS (the old
    size==0 startup check missed the latter two forms).
    Unparseable files return False: they fail noisily at the
    checker stage under the old behavior, not vacuously."""
    try:
        tree = ast.parse(path.read_text(encoding="utf-8"))
    except (OSError, SyntaxError, UnicodeDecodeError, ValueError):
        return False
    body = list(tree.body)
    if (
        body
        and isinstance(body[0], ast.Expr)
        and isinstance(body[0].value, ast.Constant)
        and isinstance(body[0].value.value, str)
    ):
        body = body[1:]
    return not body


def verify_oracle(task_id: str, task_dir: Path, timeout: int = 120) -> bool:
    """Run a task's oracle.py in a scratch copy of its input and
    require check.py to pass there (Terminal-Bench-style task
    integrity: a checker no reference solution passes would
    otherwise surface only as agent failures). Also requires the
    checker to FAIL on a pristine copy of the input (negative
    control): a verifier that passes untouched cannot tell a
    solution from doing nothing. Raises SystemExit naming the
    task on any failure; scratch dirs are removed.
    """
    oracle = task_dir / "oracle.py"
    if not oracle.is_file():
        raise SystemExit(
            f"task {task_id}: --verify-oracles requires oracle.py (reference solution)"
        )
    if checker_effectively_empty(oracle):
        raise SystemExit(
            f"task {task_id}: oracle.py is effectively empty (no executable code)"
        )
    work = Path(tempfile.mkdtemp(prefix=f"autobuild-oracle-{task_id}-"))
    try:
        src = task_dir / "input"
        if src.is_dir():
            shutil.copytree(src, work, dirs_exist_ok=True)
        env = dict(os.environ)
        env["PYTHONPATH"] = str(work) + os.pathsep + env.get("PYTHONPATH", "")
        # The reference solution gets the task's own declared
        # budget (limits.json timeout_sec), like the agent run;
        # the caller timeout is only the fallback when a task
        # declares none. A fixed 120s here false-refused
        # compile-heavy tasks at cohort startup.
        limits = load_task_limits(task_id, task_dir)
        oracle_timeout = limits.get("timeout_sec", timeout)
        checker_timeout = limits.get("checker_timeout_sec", 660)
        # Negative control (evaluator integrity): the checker must
        # REJECT the untouched input in a pristine scratch copy.
        # A verifier that passes with no solution applied cannot
        # distinguish agent work from doing nothing, and would
        # otherwise inflate every score for the task. A timeout on
        # the pristine copy counts as rejection here; the positive
        # oracle control below still refuses a checker that only
        # ever times out.
        neg = Path(tempfile.mkdtemp(prefix=f"autobuild-oracle-neg-{task_id}-"))
        try:
            nsrc = task_dir / "input"
            if nsrc.is_dir():
                shutil.copytree(nsrc, neg, dirs_exist_ok=True)
            neg_env = dict(os.environ)
            neg_env["PYTHONPATH"] = str(neg) + os.pathsep + neg_env.get("PYTHONPATH", "")
            try:
                nrc, _nout = run_group(
                    isolated_checker_cmd(task_dir / "check.py", neg),
                    timeout=checker_timeout, cwd=neg, env=neg_env,
                )
            except subprocess.TimeoutExpired:
                nrc = "timeout"
            if nrc == 0:
                raise SystemExit(
                    f"task {task_id}: checker passes on unmodified input "
                    f"(negative control failed): a verifier must reject "
                    f"the untouched input before the oracle run is meaningful"
                )
        finally:
            shutil.rmtree(neg, ignore_errors=True)
        try:
            rc, out = run_group(
                [sys.executable, str(oracle)], timeout=oracle_timeout, cwd=work, env=env
            )
        except subprocess.TimeoutExpired:
            raise SystemExit(f"task {task_id}: oracle timed out after {oracle_timeout}s")
        if rc != 0:
            raise SystemExit(
                f"task {task_id}: oracle failed (rc={rc}): {redact(out.strip())[-500:]}"
            )
        try:
            crc, cout = run_group(
                isolated_checker_cmd(task_dir / "check.py", work),
                timeout=checker_timeout, cwd=work, env=env,
            )
        except subprocess.TimeoutExpired:
            raise SystemExit(
                f"task {task_id}: oracle checker timed out after {checker_timeout}s"
            )
        if crc != 0:
            raise SystemExit(
                f"task {task_id}: oracle solution failed its checker "
                f"(rc={crc}): {redact(cout.strip())[-500:]}"
            )
        return True
    finally:
        shutil.rmtree(work, ignore_errors=True)


def regrade_results(path) -> list:
    """Rerun checkers against retained workspaces from a previous
    results file — no agent runs (Harbor-style regrading: the
    cheap verifier-iteration loop after a checker change).
    Records without an existing retained workspace are reported
    skipped by name, never silently re-passed. Returns one
    {task, was, now} dict per record, now in pass|fail|skipped.
    Malformed results files refuse by name before any checker
    runs (bounded read, shape-checked like compare.load)."""
    path = Path(path)
    try:
        with path.open("rb") as f:
            raw = f.read(256 * 1024 * 1024 + 1)
    except OSError as e:
        raise SystemExit(f"{path}: cannot read results file: {e}")
    if len(raw) > 256 * 1024 * 1024:
        raise SystemExit(f"{path}: results file exceeds 256MiB; refusing unbounded read")
    try:
        data = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as e:
        raise SystemExit(f"{path}: invalid results file: {e}")
    if not isinstance(data, dict) or not isinstance(data.get("results"), list):
        raise SystemExit(f"{path}: expected an object with a results list")
    out = []
    for rec in data["results"]:
        if not isinstance(rec, dict) or not isinstance(rec.get("task"), str) or not rec["task"]:
            raise SystemExit(f"{path}: result record missing/invalid task: {rec!r}")
        if "pass" in rec and not isinstance(rec["pass"], bool):
            raise SystemExit(f"{path}: result pass must be a bool, got {rec['pass']!r}")
        task = rec["task"]
        was = rec.get("pass")
        ws_raw = rec.get("workspace") or ""
        ws = Path(ws_raw) if isinstance(ws_raw, str) and ws_raw else None
        task_dir = TASKS_DIR / task
        if ws is None or not ws.is_dir():
            print(f"{task}: skipped (no retained workspace)")
            out.append({"task": task, "was": was, "now": "skipped",
                        "seconds": 0.0, "workspace": ws_raw})
            continue
        if not (task_dir / "check.py").is_file():
            print(f"{task}: skipped (no checker for task)")
            out.append({"task": task, "was": was, "now": "skipped",
                        "seconds": 0.0, "workspace": ws_raw})
            continue
        checker_timeout = load_task_limits(task, task_dir).get("checker_timeout_sec", 660)
        started = time.perf_counter()
        try:
            crc, _cout = run_group(
                isolated_checker_cmd(task_dir / "check.py", ws),
                timeout=checker_timeout, cwd=ws, env=dict(os.environ),
            )
            now = "pass" if crc == 0 else "fail"
        except subprocess.TimeoutExpired:
            now = "fail"
        elapsed = round(time.perf_counter() - started, 3)
        print(f"{task}: {now} (was {was})")
        out.append({"task": task, "was": was, "now": now,
                    "seconds": elapsed, "workspace": ws_raw})
    return out


def run_task(task_id: str, args) -> dict:
    task_dir = TASKS_DIR / task_id
    with (task_dir / "prompt.txt").open("rb") as f:
        raw_prompt = f.read(MAX_PROMPT_BYTES + 1)
    if len(raw_prompt) > MAX_PROMPT_BYTES:
        raise ValueError(
            f"task {task_id}: prompt.txt exceeds {MAX_PROMPT_BYTES} bytes; refusing unbounded read"
        )
    # utf-8-sig: a BOM'd prompt.txt must not hand the agent a
    # leading U+FEFF (measured cycle 284; same tolerance as the
    # JSON ingest paths, cycles 180-183).
    prompt = raw_prompt.decode("utf-8-sig").strip()
    work = Path(tempfile.mkdtemp(prefix=f"autobuild-bench-{task_id}-"))
    # Workspace lifecycle: per-task temp dirs used to leak
    # forever (854 accumulated before this fix). Remove after
    # the checker ran; AUTOBUILD_BENCH_KEEP_WORKSPACE=1 keeps
    # them for debugging.
    keep_workspace = bool(os.environ.get("AUTOBUILD_BENCH_KEEP_WORKSPACE"))
    try:
        return _run_task_body(task_id, args, task_dir, work, prompt, keep_workspace)
    finally:
        if not keep_workspace:
            shutil.rmtree(work, ignore_errors=True)


def _run_task_body(task_id, args, task_dir, work, prompt, keep_workspace):
    src = task_dir / "input"
    if src.is_dir():
        shutil.copytree(src, work, dirs_exist_ok=True)

    limits = load_task_limits(task_id, task_dir)
    agent_timeout = limits.get("timeout_sec", args.timeout)
    max_turns = limits.get("max_turns", args.max_turns)
    checker_timeout = limits.get("checker_timeout_sec", 660)
    env = dict(os.environ)
    env["NO_COLOR"] = "1"  # plain output: perf/tool metrics stay parseable
    env["AUTOBUILD_MAX_TURNS"] = str(max_turns)
    cmd = [
        str(args.binary), "--provider", args.provider, "--model", args.model,
        "--endpoint", args.endpoint, "--unattended", "--allow-shell", prompt,
    ]
    started = time.time()
    try:
        agent_rc, agent_out = run_group(cmd, timeout=agent_timeout, cwd=work, env=env, pass_key=True)
    except subprocess.TimeoutExpired as e:
        agent_out, agent_rc = (e.stdout or b"").decode(errors="ignore") if isinstance(e.stdout, bytes) else (e.stdout or ""), "timeout"
    elapsed = round(time.time() - started, 1)

    # Checker imports agent modules from the workspace (found in
    # loop cycle 1), but isolated_checker_cmd appends the workspace
    # AFTER the stdlib paths under `python3 -I`, so workspace files
    # cannot shadow stdlib modules inside the grader. PYTHONPATH is
    # still set for checker grandchildren (subprocesses the checker
    # spawns); the isolated parent process ignores it.
    check_env = dict(os.environ)
    check_env["PYTHONPATH"] = str(work) + os.pathsep + check_env.get("PYTHONPATH", "")
    # Checker timeout is a FAIL result for this task, not a crash
    # of the whole suite (previously TimeoutExpired escaped
    # run_task and no summary was ever written). Group-kill via
    # run_group so checker grandchildren cannot linger either.
    # The outer cap must exceed every inner checker timeout (the
    # rust checker's cargo test allows 600s; terminal's 120s):
    # at 120s a slow-but-legitimate 125s checker was killed and
    # recorded FAIL (measured cycle 268).
    try:
        check_rc, check_out = run_group(
            isolated_checker_cmd(task_dir / "check.py", work),
            timeout=checker_timeout, cwd=work, env=check_env,
        )
    except subprocess.TimeoutExpired as e:
        check_rc, check_out = "timeout", (e.stdout or "")
    passed = check_rc == 0
    perf = parse_perf(agent_out)
    result = {
        "task": task_id,
        "pass": passed,
        "seconds": elapsed,
        "tool_calls": perf["tool_calls"],
        "prompt_tokens": perf["prompt_tokens"],
        "completion_tokens": perf["completion_tokens"],
        "reasoning_tokens": perf["reasoning_tokens"],
        "reasoning_dropped": perf["reasoning_dropped"],
        "cost_usd": perf["cost_usd"],
        "tool_errors": agent_out.count("ERROR:"),
        "agent_exit": agent_rc,
        "agent_timeout_sec": agent_timeout,
        "max_turns": max_turns,
        "checker_timeout_sec": checker_timeout,
        "checker": redact(check_out.strip())[-1500:],
        "agent_tail": redact(agent_out.strip())[-3000:],
        "workspace": str(work) if keep_workspace else "",
    }
    return result


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--binary", default=str(ROOT / "target/release/autobuild"))
    ap.add_argument("--provider", default="http")
    ap.add_argument("--model", default="stealth/tinsel-alpha")
    ap.add_argument("--endpoint", default="https://openrouter.ai/api/v1/chat/completions")
    ap.add_argument("--tasks", nargs="*", default=None, help="task ids (default: all)")
    ap.add_argument("--timeout", type=_positive_int, default=600)
    ap.add_argument("--max-turns", type=_positive_int, default=10,
                    help="agent turn budget (1 = loop ablation baseline)")
    ap.add_argument("--out", default=str(ROOT / "benchmarks/results/latest.json"))
    ap.add_argument("--strict", action="store_true", help="exit 1 unless all pass")
    ap.add_argument("--jobs", type=_jobs_int, default=1,
                    help="run up to N tasks in parallel (default 1 = sequential; results are written in task order)")
    ap.add_argument("--verify-oracles", action="store_true",
                    help="run each task's oracle.py in a scratch workspace and require its checker to pass before any agent runs")
    ap.add_argument("--regrade", default=None, metavar="PATH",
                    help="rerun checkers against retained workspaces from a results file (no agent runs); exit 1 with --strict if any regraded task fails")
    ap.add_argument("--regrade-out", default=None, metavar="PATH",
                    help="with --regrade: write compare-consumable results (graded records only) to PATH")
    args = ap.parse_args()
    # Incoherent flag combinations refuse by name instead of
    # being silently ignored: --regrade-out only has meaning
    # with --regrade, and --verify-oracles only runs in the
    # normal cohort path (the regrade branch returns first).
    if args.regrade_out and not args.regrade:
        raise SystemExit("--regrade-out requires --regrade")
    if args.verify_oracles and args.regrade:
        raise SystemExit(
            "--verify-oracles cannot combine with --regrade "
            "(regrade reruns no agents; verify oracles in a normal run)"
        )
    if args.tasks and args.regrade:
        raise SystemExit(
            "--tasks cannot combine with --regrade "
            "(regrade covers every record in the results file; "
            "scope with --tasks in a normal run)"
        )
    if args.jobs != 1 and args.regrade:
        raise SystemExit(
            "--jobs cannot combine with --regrade "
            "(regrade reruns checkers sequentially in file order)"
        )
    if args.regrade:
        outcomes = regrade_results(args.regrade)
        passed = sum(1 for o in outcomes if o["now"] == "pass")
        failed = sum(1 for o in outcomes if o["now"] == "fail")
        skipped = sum(1 for o in outcomes if o["now"] == "skipped")
        print(f"regraded {len(outcomes)} record(s): {passed} pass, {failed} fail, {skipped} skipped")
        if args.regrade_out:
            # Only graded records are written: a skipped record
            # was never re-verified, and writing pass=False would
            # silently re-score it as a failure in compare.py.
            rows = [
                {"task": o["task"], "pass": o["now"] == "pass",
                 "seconds": o["seconds"], "workspace": o["workspace"],
                 "regraded": True}
                for o in outcomes if o["now"] in ("pass", "fail")
            ]
            try:
                write_atomic(Path(args.regrade_out), json.dumps({"results": rows}, indent=2) + "\n")
            except OSError as e:
                raise SystemExit(f"cannot write {args.regrade_out}: {e}")
            print(f"wrote {args.regrade_out} ({len(rows)} graded record(s))")
        return 1 if (args.strict and failed) else 0

    task_ids = args.tasks or sorted(p.name for p in TASKS_DIR.iterdir() if p.is_dir())
    # Refuse unknown task ids up front: a typo otherwise crashes
    # run_task on the missing prompt.txt mid-cohort, losing every
    # earlier task's in-memory results (summary writes at end).
    # Task ids must be single path components: ".." / "a/b" would
    # escape TASKS_DIR (prompt/check.py resolved outside it).
    unknown = [
        t for t in task_ids
        if Path(t).name != t or t in ("", ".", "..") or not (TASKS_DIR / t).is_dir()
    ]
    if unknown:
        available = sorted(p.name for p in TASKS_DIR.iterdir() if p.is_dir())
        raise SystemExit(f"unknown task id(s): {unknown} (available: {available})")
    # Duplicated ids would run (and count) the same task twice in
    # one cohort's pass rate; refuse by name like unknown ids.
    seen_tasks = set()
    dups = []
    for t in task_ids:
        if t in seen_tasks and t not in dups:
            dups.append(t)
        seen_tasks.add(t)
    if dups:
        raise SystemExit(f"duplicate task id(s): {dups}")
    # A task missing prompt.txt/check.py would otherwise burn a
    # full agent turn before failing as an ordinary task FAIL;
    # refuse incomplete tasks by name up front.
    incomplete = [
        f"{t}/{req}"
        for t in task_ids
        for req in ("prompt.txt", "check.py")
        if not (TASKS_DIR / t / req).is_file()
    ]
    if incomplete:
        raise SystemExit(f"task file(s) missing: {incomplete}")
    # Empty files are worse than missing ones: an empty check.py
    # exits 0 in Python (every agent vacuously PASSes) and a
    # whitespace-only prompt.txt gives the agent nothing to do.
    empty = []
    for t in task_ids:
        with open(TASKS_DIR / t / "prompt.txt", "rb") as f:
            if not f.read(MAX_PROMPT_BYTES + 1).strip():
                empty.append(f"{t}/prompt.txt")
        if checker_effectively_empty(TASKS_DIR / t / "check.py"):
            empty.append(f"{t}/check.py")
    if empty:
        raise SystemExit(f"task file(s) empty: {empty}")
    # Per-task limits (limits.json) are validated up front too:
    # a malformed file must refuse the cohort by name, not fail
    # one task mid-run after earlier tasks already burned time.
    for t in task_ids:
        load_task_limits(t, TASKS_DIR / t)
    # Fail fast on a missing/non-executable agent binary: without
    # this, every task records an identical runner-exception FAIL
    # and the cohort exits 0 with a bogus 0/N summary (measured).
    binary = Path(args.binary)
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise SystemExit(f"agent binary not executable: {args.binary}")
    # A typo'd provider otherwise fails every task individually
    # inside the agent (ErrorProvider) and exits 0 with a bogus
    # 0/N summary. The binary's factory normalizes case and
    # treats "" as http; mirror that here.
    if args.provider.strip().lower() not in ("", "http", "mock"):
        raise SystemExit(
            f"unknown provider: {args.provider} (expected 'http' or 'mock')"
        )
    # Empty endpoint/model would only fail inside task 1's agent
    # run (binary-side guards name them there); refuse up front.
    if args.provider.strip().lower() in ("", "http"):
        if not args.endpoint.strip():
            raise SystemExit(
                "empty endpoint: pass --endpoint <chat-completions URL> (or use --provider mock)"
            )
        import unicodedata

        # Mirror the binary's endpoint guards (cycles 252-261):
        # scheme/host/port shape and whitespace/control refusal,
        # instead of failing inside task 1's agent run.
        ep = args.endpoint.strip()
        ep_low = ep.lower()
        ep_ok = ep_low.startswith(("http://", "https://"))
        if ep_ok:
            rest = ep.split("://", 1)[1]
            hostpart = re.split(r"[/?#]", rest, maxsplit=1)[0]
            hostport = hostpart.rsplit("@", 1)[-1]
            if hostport.startswith("["):
                host = hostport[1:].split("]", 1)[0]
                port = hostport.split("]", 1)[1][1:] if "]:" in hostport else None
            else:
                host = hostport.split(":", 1)[0]
                port = hostport.rsplit(":", 1)[1] if ":" in hostport else None
            if not host:
                ep_ok = False
            elif port is not None and (not port.isdigit() or int(port) > 65535):
                ep_ok = False
            elif any(ch.isspace() or unicodedata.category(ch) == "Cc" for ch in ep):
                ep_ok = False
        if not ep_ok:
            raise SystemExit(
                "malformed endpoint: pass --endpoint <chat-completions URL> "
                "with http:// or https://, a host, and a numeric port if present"
            )
        if not args.model.strip():
            raise SystemExit("empty model: pass --model <provider model id>")
        # Mirror the binary's model guard (cycle 257): spaced or
        # control-char models refuse pre-send inside the agent.
        import unicodedata

        if any(ch.isspace() or unicodedata.category(ch) == "Cc" for ch in args.model.strip()):
            raise SystemExit(
                "malformed model: --model must be a provider model id "
                "without whitespace or control characters"
            )
    results = []
    out = Path(args.out)
    if out.is_dir():
        raise SystemExit(f"output path is a directory: {out}")
    try:
        out.parent.mkdir(parents=True, exist_ok=True)
    except OSError as e:
        raise SystemExit(f"cannot create output directory {out.parent}: {e}")

    # Fail fast on a missing provider key: a keyless/mocked-down
    # cohort otherwise records hundreds of identical infra
    # failures (the dogfood 401 loop) indistinguishable from
    # agent failures. Mock cohorts are exempt (offline by design).
    if args.provider != "mock" and not os.environ.get("AUTOBUILD_API_KEY", "").strip():
        raise SystemExit(
            "AUTOBUILD_API_KEY is not set: refusing to run a non-mock cohort "
            "(set a valid key, or pass --provider mock for offline runs)"
        )

    def build_summary():
        passed = sum(r["pass"] for r in results)
        return {
            "provider": args.provider,
            "model": args.model,
            "passed": passed,
            "total": len(results),
            "pass_rate": round(passed / len(results), 3) if results else 0,
            "mean_seconds": round(sum(r["seconds"] for r in results) / len(results), 1) if results else 0,
            "mean_tool_calls": round(sum(r.get("tool_calls", 0) for r in results) / len(results), 1) if results else 0,
            "total_tool_errors": sum(r.get("tool_errors", 0) for r in results),
            "total_tokens": sum(r.get("prompt_tokens", 0) + r.get("completion_tokens", 0) for r in results),
            "reasoning_dropped_runs": sum(1 for r in results if r.get("reasoning_dropped")),
            "total_cost_usd": round(sum(r.get("cost_usd", 0.0) for r in results), 6),
            "max_turns": args.max_turns,
            "results": results,
        }

    if args.verify_oracles:
        for tid in task_ids:
            verify_oracle(tid, TASKS_DIR / tid)
            print(f"oracle {tid} OK", flush=True)

    print(f"{'TASK':<22} {'RESULT':<8} {'SECS':>6}")

    def run_one(tid):
        try:
            return run_task(tid, args)
        except Exception as e:
            # Per-task isolation (cf. official runner): an
            # unexpected failure (missing binary, copytree or
            # spawn OSError) records a FAIL result and lets the
            # cohort continue - the summary writes only at the
            # end, so an uncaught exception would lose every
            # earlier task's result.
            return {
                "task": tid,
                "pass": False,
                "seconds": 0.0,
                "tool_calls": 0,
                "prompt_tokens": 0,
                "completion_tokens": 0,
                "cost_usd": 0.0,
                "tool_errors": 0,
                "agent_exit": None,
                "checker": redact(f"runner exception: {type(e).__name__}: {e}")[-1500:],
                "agent_tail": "",
                "workspace": "",
            }

    def record(r):
        results.append(r)
        print(f"{r['task']:<22} {'PASS' if r['pass'] else 'FAIL':<8} {r['seconds']:>6}", flush=True)
        # Incremental persistence: a hard kill/interrupt mid-cohort
        # keeps every completed task's result (the summary used
        # to exist only in memory until the final write).
        write_atomic(out, json.dumps(build_summary(), indent=2))

    if args.jobs > 1:
        # Parallel cohort (cycle 576): tasks are independent
        # (per-task temp workspaces, subprocess-bound work), so
        # a thread pool overlaps them safely. Results persist
        # as they complete and are re-sorted into task order
        # for the final summary, keeping the output file
        # identical in shape to a sequential run.
        from concurrent.futures import ThreadPoolExecutor, as_completed

        order = {tid: i for i, tid in enumerate(task_ids)}
        executor = ThreadPoolExecutor(max_workers=args.jobs)
        try:
            futs = {executor.submit(run_one, tid): tid for tid in task_ids}
            for fut in as_completed(futs):
                record(fut.result())
        except KeyboardInterrupt:
            executor.shutdown(wait=False, cancel_futures=True)
            raise
        executor.shutdown(wait=True)
        results.sort(key=lambda r: order[r["task"]])
    else:
        for tid in task_ids:
            record(run_one(tid))

    summary = build_summary()
    passed = summary["passed"]
    write_atomic(out, json.dumps(summary, indent=2))
    lo, hi = wilson(passed, len(results))
    dropped_suffix = (f" · reasoning dropped in {summary['reasoning_dropped_runs']} run(s)"
                      if summary["reasoning_dropped_runs"] else "")
    print(f"\npass@1 {passed}/{len(results)} ({summary['pass_rate']:.0%}; "
          f"95% Wilson CI {lo:.0%}-{hi:.0%}) · "
          f"mean {summary['mean_seconds']}s{dropped_suffix} · results: {out}")
    for r in results:
        if not r["pass"]:
            print(f"\n--- FAIL {r['task']} checker ---\n{strip_controls(r['checker'])}")
    return 1 if (args.strict and passed < len(results)) else 0


if __name__ == "__main__":
    raise SystemExit(main())
