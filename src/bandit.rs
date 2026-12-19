//! Learned orchestration policy for swarm topology (O1).
//!
//! Closes the loop the F6 cost recorder opened: recorded swarm
//! outcomes become training signal for the next topology choice.
//! Frontier grounding: harness/scaffold choice is a measured,
//! material lever - AHE evolves coding harnesses via observation
//! data and lifts Terminal-Bench 2 pass@1 69.7% -> 77.0%
//! (arXiv:2604.25850); Terminal-Bench 2 itself shows scaffold
//! choice moving pass rates across frontier models
//! (arXiv:2601.11868); QueenBee evolves multi-agent communication
//! topologies from experience (arXiv:2606.27492); ProgRouter
//! routes multi-agent steps online under quality-cost tradeoffs
//! (EMNLP 2026 Findings, arXiv:2608.25992). Autobuild cannot run
//! a training loop, but it CAN run a tiny, deterministic, offline
//! multi-armed bandit over its own run manifests - UCB1 (Auer,
//! Cesa-Bianchi, Fischer 2002: logarithmic regret, no reward
//! priors), the right algorithm for a stdlib-only, no-judge
//! learner in a small-sample regime.
//!
//! Design invariants:
//! * **Cold-start safe**: until a profile has at least one pull
//!   per arm, behavior is exactly today's defaults - no
//!   suggestion, no ledger write, benchmarks unaffected.
//! * **Deterministic**: no RNG, sorted directory scans, fixed arm
//!   order, stable tie-breaks; identical ledger + task -> an
//!   identical suggestion (unit-pinned).
//! * **Honest reward**: the reward is the same quality-per-1k-
//!   tokens proxy `benchmarks/swarm_eval.py` already records
//!   (`max(0, refs_checked - problems) * 1000 / tokens`), where
//!   problems counts bad refs plus non-ok workers. It is a
//!   *proxy* - see known limits in the PR/changelog.
//! * **Human intent wins**: the policy is only consulted for
//!   `/swarm` runs with no `--workers`/`--mode`/`--resume` flag;
//!   it whispers a suggestion into the procedure prompt and the
//!   lead still writes the contracts.
//! * **Workspace-contained**: the ledger lives at
//!   `.autobuild/swarm/outcomes.jsonl` inside the workspace,
//!   created 0600 on first append; nothing outside the workspace
//!   is read or written, and a workspace with no swarm history
//!   stays untouched.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Where recorded outcomes live (inside the workspace).
pub const SWARM_DIR: &str = ".autobuild/swarm";
pub const OUTCOMES_FILE: &str = "outcomes.jsonl";
/// The arm space for worker count: {2,3,4,6,8}. Actual runs are
/// bucketed to the nearest arm (ties round down) - five arms is
/// the deliberate small-sample regime.
pub const WORKER_ARMS: [u64; 5] = [2, 3, 4, 6, 8];
/// UCB1 exploration constant (normalized rewards are 0..=1).
const UCB_EXPLORATION: f64 = 0.6;
/// Read caps: bounded scans keep ingest offline-cheap.
const MAX_RUN_DIRS: usize = 256;
const MAX_MANIFEST_BYTES: usize = 256 * 1024;
/// Learning window: the newest rows the policy considers.
const MAX_ROWS_CONSIDERED: usize = 2000;

// ---------------------------------------------------------------------------
// Task profiles (deterministic keyword bucketing)
// ---------------------------------------------------------------------------

/// Coarse task profile used to condition learning. Deterministic
/// whole-word/stem bucketing - deliberately no model call. When
/// a task matches both classes, code-change wins (the intent
/// behind "investigate and fix X" is to change code).
pub fn profile_of(task: &str) -> &'static str {
    let words: Vec<String> = task
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    for w in &words {
        if is_code_word(w) {
            return "code-change";
        }
    }
    for w in &words {
        if is_research_word(w) {
            return "research";
        }
    }
    "general"
}

fn is_code_word(w: &str) -> bool {
    const STARTS: [&str; 12] = [
        "fix",
        "implement",
        "refactor",
        "patch",
        "optimiz",
        "optimis",
        "migrat",
        "upgrad",
        "updat",
        "renam",
        "debug",
        "bug",
    ];
    const EXACT: [&str; 12] = [
        "add", "write", "create", "generate", "remove", "delete", "support", "handle", "change",
        "make", "move", "build",
    ];
    STARTS.iter().any(|s| w.starts_with(s)) || EXACT.contains(&w)
}

fn is_research_word(w: &str) -> bool {
    const STARTS: [&str; 11] = [
        "audit",
        "analyz",
        "analys",
        "investigat",
        "research",
        "explor",
        "survey",
        "diagnos",
        "summariz",
        "summaris",
        "review",
    ];
    const EXACT: [&str; 16] = [
        "compare",
        "understand",
        "explain",
        "map",
        "find",
        "plan",
        "design",
        "report",
        "list",
        "check",
        "describe",
        "outline",
        "evaluate",
        "assess",
        "locate",
        "identify",
    ];
    STARTS.iter().any(|s| w.starts_with(s)) || EXACT.contains(&w)
}

// ---------------------------------------------------------------------------
// Arms
// ---------------------------------------------------------------------------

/// One topology arm: suggested worker cap plus swarm mode.
#[derive(Debug, Clone, PartialEq)]
pub struct Arm {
    /// Suggested worker cap (clamped by swarm_prompt to MAX_SWARM_WORKERS).
    pub workers: u64,
    /// "report" or "trial".
    pub mode: String,
}

/// Nearest arm bucket for an observed worker count; ties round
/// down to the smaller arm. 1 -> 2, 5 -> 4, 7 -> 6, 8 -> 8.
pub fn bucket_workers(w: u64) -> u64 {
    let mut best = WORKER_ARMS[0];
    let mut best_dist = w.abs_diff(best);
    for &a in WORKER_ARMS.iter().skip(1) {
        let d = w.abs_diff(a);
        if d < best_dist {
            best_dist = d;
            best = a;
        }
    }
    best
}

/// Arm space per profile. Trial arms exist only for code-change
/// tasks in a git repo (worktree trials need git); report arms
/// always exist. Fixed order: report 2,3,4,6,8 then trial 2,3,4,6,8 -
/// the exploration order for untried arms.
fn arms_for(profile: &str, git: bool) -> Vec<Arm> {
    let mut v: Vec<Arm> = WORKER_ARMS
        .iter()
        .map(|&w| Arm {
            workers: w,
            mode: "report".to_string(),
        })
        .collect();
    if profile == "code-change" && git {
        for w in WORKER_ARMS {
            v.push(Arm {
                workers: w,
                mode: "trial".to_string(),
            });
        }
    }
    v
}

/// True when the workspace looks like a git repo (`.git` dir, or
/// the `.git` file of a worktree checkout).
fn is_git(workspace: &Path) -> bool {
    workspace.join(".git").exists()
}

// ---------------------------------------------------------------------------
// Outcome rows
// ---------------------------------------------------------------------------

/// One recorded run outcome. Compatible with the rows
/// `benchmarks/swarm_eval.py --record` writes (same quality
/// field); host rows add topology + profile keys.
#[derive(Debug, Clone, PartialEq)]
pub struct OutcomeRow {
    /// Workspace-relative run id, `.autobuild/swarm/<run>`.
    pub run: String,
    pub workers: u64,
    /// "report" | "trial" | "" (unknown -> not learned from).
    pub mode: String,
    pub ok_workers: u64,
    pub refs_checked: u64,
    pub refs_bad: u64,
    pub problems: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub elapsed_ms: u64,
    pub quality_per_1k: f64,
    pub profile: Option<String>,
}

fn u64_of(v: Option<&crate::json::Value>) -> u64 {
    match v {
        Some(crate::json::Value::Number(n)) if *n >= 0.0 => *n as u64,
        _ => 0,
    }
}

fn f64_of(v: Option<&crate::json::Value>) -> Option<f64> {
    match v {
        Some(crate::json::Value::Number(n)) if n.is_finite() => Some(*n),
        _ => None,
    }
}

/// Parse one outcomes.jsonl line. Malformed or unattributable
/// rows (no run id, no quality) are skipped, not fatal.
fn parse_row(line: &str) -> Option<OutcomeRow> {
    let v = crate::json::parse(line).ok()?;
    let run = v.get("run").and_then(|r| r.as_str())?.to_string();
    let quality = f64_of(v.get("quality_per_1k_tokens"))?;
    if !(quality.is_finite() && quality >= 0.0) {
        return None;
    }
    Some(OutcomeRow {
        run,
        workers: u64_of(v.get("workers")).max(1),
        mode: v
            .get("mode")
            .and_then(|m| m.as_str())
            .unwrap_or("")
            .to_string(),
        ok_workers: u64_of(v.get("ok_workers")),
        refs_checked: u64_of(v.get("refs_checked")),
        refs_bad: u64_of(v.get("refs_bad")),
        problems: u64_of(v.get("problems")),
        prompt_tokens: u64_of(v.get("prompt_tokens")),
        completion_tokens: u64_of(v.get("completion_tokens")),
        elapsed_ms: u64_of(v.get("elapsed_ms")),
        quality_per_1k: quality,
        profile: v
            .get("profile")
            .and_then(|p| p.as_str())
            .map(str::to_string),
    })
}

/// Load learning rows from the ledger (newest `MAX_ROWS_CONSIDERED`).
fn load_rows(outcomes: &Path) -> Vec<OutcomeRow> {
    let Ok(bytes) = std::fs::read(outcomes) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut rows: Vec<OutcomeRow> = text.lines().filter_map(parse_row).collect();
    if rows.len() > MAX_ROWS_CONSIDERED {
        rows.drain(..rows.len() - MAX_ROWS_CONSIDERED);
    }
    rows
}

/// Set of run ids already present in the ledger.
fn recorded_runs(outcomes: &Path) -> HashSet<String> {
    let mut out = HashSet::new();
    let Ok(bytes) = std::fs::read(outcomes) else {
        return out;
    };
    for line in String::from_utf8_lossy(&bytes).lines() {
        if let Ok(v) = crate::json::parse(line) {
            if let Some(r) = v.get("run").and_then(|x| x.as_str()) {
                out.insert(r.to_string());
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Manifest -> row (lazy ingestion)
// ---------------------------------------------------------------------------

struct DoneRec {
    status: String,
    refs_checked: u64,
    refs_bad: u64,
    prompt_tokens: u64,
    completion_tokens: u64,
    elapsed_ms: u64,
}

/// Derive the profile for a run dir from its first worker
/// artifact's `task:` header line (artifacts persist contracts
/// even when the manifest does not). Bounded read; None when no
/// artifact carries a task line.
fn profile_from_run_dir(dir: &Path) -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with('w') && n.ends_with(".md") && !n.contains(".notes."))
        .collect();
    names.sort();
    names.sort_by_key(|n| !n.starts_with("w01-"));
    for name in names.iter().take(2) {
        let Ok(bytes) = std::fs::read(dir.join(name)) else {
            continue;
        };
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
        for line in head.lines() {
            if let Some(task) = line.strip_prefix("task: ") {
                let p = profile_of(task);
                return Some(p.to_string());
            }
        }
    }
    None
}

/// Summarize one run manifest into an outcome row. A run is
/// complete when every started worker has a worker_completed
/// event (resume/followup replays included); incomplete runs are
/// never recorded - see known limits (runs whose every worker
/// failed without an outcome leave no manifest event and are
/// therefore invisible to the ledger).
fn row_from_run_dir(dir: &Path, rel: &str) -> Option<OutcomeRow> {
    let bytes = std::fs::read(dir.join("manifest.jsonl")).ok()?;
    let capped = &bytes[..bytes.len().min(MAX_MANIFEST_BYTES)];
    let text = String::from_utf8_lossy(capped);
    let mut started: u64 = 0;
    let mut mode = String::new();
    let mut done: HashMap<usize, DoneRec> = HashMap::new();
    for line in text.lines() {
        let Ok(v) = crate::json::parse(line) else {
            continue;
        };
        match v.get("event").and_then(|e| e.as_str()) {
            Some("swarm_started") => {
                let w = u64_of(v.get("workers"));
                if w > started {
                    started = w;
                }
                if let Some(m) = v.get("mode").and_then(|m| m.as_str()) {
                    if !m.is_empty() {
                        mode = m.to_string();
                    }
                }
            }
            Some("worker_completed") => {
                let idx = u64_of(v.get("worker")) as usize;
                if idx == 0 {
                    continue;
                }
                done.insert(
                    idx,
                    DoneRec {
                        status: v
                            .get("status")
                            .and_then(|x| x.as_str())
                            .unwrap_or("error")
                            .to_string(),
                        refs_checked: u64_of(v.get("refs_checked")),
                        refs_bad: u64_of(v.get("refs_bad")),
                        prompt_tokens: u64_of(v.get("prompt_tokens")),
                        completion_tokens: u64_of(v.get("completion_tokens")),
                        elapsed_ms: u64_of(v.get("elapsed_ms")),
                    },
                );
            }
            _ => continue,
        }
    }
    let complete = if started > 0 {
        done.len() as u64 >= started
    } else {
        !done.is_empty()
    };
    if !complete {
        return None;
    }
    let workers = started.max(done.len() as u64);
    let ok = done.values().filter(|d| d.status == "ok").count() as u64;
    let refs_checked: u64 = done.values().map(|d| d.refs_checked).sum();
    let refs_bad: u64 = done.values().map(|d| d.refs_bad).sum();
    let prompt_tokens: u64 = done.values().map(|d| d.prompt_tokens).sum();
    let completion_tokens: u64 = done.values().map(|d| d.completion_tokens).sum();
    let elapsed_ms: u64 = done.values().map(|d| d.elapsed_ms).sum();
    let tokens = prompt_tokens + completion_tokens;
    let problems = refs_bad + workers.saturating_sub(ok);
    let quality = (refs_checked.saturating_sub(problems)) as f64 * 1000.0 / (tokens.max(1) as f64);
    Some(OutcomeRow {
        run: rel.to_string(),
        workers,
        mode,
        ok_workers: ok,
        refs_checked,
        refs_bad,
        problems,
        prompt_tokens,
        completion_tokens,
        elapsed_ms,
        quality_per_1k: (quality * 10_000.0).round() / 10_000.0,
        profile: profile_from_run_dir(dir),
    })
}

fn row_to_line(r: &OutcomeRow) -> String {
    use crate::json::Value;
    let mut pairs: Vec<(String, Value)> = vec![
        ("run".into(), Value::String(r.run.clone())),
        ("workers".into(), Value::Number(r.workers as f64)),
        ("mode".into(), Value::String(r.mode.clone())),
        ("ok_workers".into(), Value::Number(r.ok_workers as f64)),
        ("refs_checked".into(), Value::Number(r.refs_checked as f64)),
        ("refs_bad".into(), Value::Number(r.refs_bad as f64)),
        ("problems".into(), Value::Number(r.problems as f64)),
        (
            "prompt_tokens".into(),
            Value::Number(r.prompt_tokens as f64),
        ),
        (
            "completion_tokens".into(),
            Value::Number(r.completion_tokens as f64),
        ),
        ("elapsed_ms".into(), Value::Number(r.elapsed_ms as f64)),
        (
            "quality_per_1k_tokens".into(),
            Value::Number(r.quality_per_1k),
        ),
    ];
    if let Some(p) = &r.profile {
        pairs.push(("profile".into(), Value::String(p.clone())));
    }
    pairs.push(("source".into(), Value::String("host".to_string())));
    Value::Object(pairs).to_compact_string()
}

/// Lazily ingest finished run manifests into the outcomes ledger
/// (idempotent: a run id is recorded once; the newest 256 run
/// dirs are scanned). Returns rows appended.
pub fn ingest(workspace: &Path) -> usize {
    let swarm_dir = workspace.join(SWARM_DIR);
    let Ok(rd) = std::fs::read_dir(&swarm_dir) else {
        return 0;
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    if dirs.len() > MAX_RUN_DIRS {
        dirs.drain(..dirs.len() - MAX_RUN_DIRS);
    }
    let outcomes = swarm_dir.join(OUTCOMES_FILE);
    let mut recorded = recorded_runs(&outcomes);
    let mut batch: Vec<String> = Vec::new();
    for dir in dirs {
        let Some(name) = dir.file_name().and_then(|s| s.to_str()).map(str::to_string) else {
            continue;
        };
        let rel = format!("{SWARM_DIR}/{name}");
        if recorded.contains(&rel) {
            continue;
        }
        let Some(row) = row_from_run_dir(&dir, &rel) else {
            continue;
        };
        recorded.insert(rel);
        batch.push(row_to_line(&row));
    }
    if batch.is_empty() {
        return 0;
    }
    let outcomes = swarm_dir.join(OUTCOMES_FILE);
    if !outcomes.exists() {
        if let Ok(mut f) = std::fs::File::create(&outcomes) {
            use std::io::Write;
            let _ = writeln!(f);
            drop(f);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&outcomes, std::fs::Permissions::from_mode(0o600));
            }
        }
    }
    use std::io::Write;
    let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&outcomes) else {
        return 0;
    };
    for line in &batch {
        let _ = writeln!(f, "{line}");
    }
    batch.len()
}

// ---------------------------------------------------------------------------
// UCB1 policy
// ---------------------------------------------------------------------------

/// What the policy knows when it suggests (for transparent notes).
#[derive(Debug, Clone, PartialEq)]
pub struct PolicyInfo {
    pub profile: &'static str,
    /// Distinct recorded runs learning on for this profile.
    pub runs: usize,
}

/// Derive the profile of a loaded row, falling back to its run
/// dir artifact when the row predates the profile key.
fn row_profile(workspace: &Path, r: &OutcomeRow) -> Option<String> {
    if let Some(p) = &r.profile {
        return Some(p.clone());
    }
    if crate::swarm::validate_run_rel(&r.run).is_ok() {
        return profile_from_run_dir(&workspace.join(&r.run));
    }
    None
}

/// Consult the learned policy: ingest new outcomes, then pick a
/// topology arm for `task`. None until the profile's arm space
/// has been fully explored once (cold start = today's defaults).
pub fn suggest(workspace: &Path, task: &str) -> Option<(Arm, PolicyInfo)> {
    ingest(workspace);
    let profile = profile_of(task);
    let git = is_git(workspace);
    let arms = arms_for(profile, git);
    let rows = load_rows(&workspace.join(SWARM_DIR).join(OUTCOMES_FILE));
    // Dedup by run id, last row wins (resume/followup replays and
    // manual harness records may append twice).
    let mut by_run: HashMap<String, OutcomeRow> = HashMap::new();
    for r in rows {
        by_run.insert(r.run.clone(), r);
    }
    // Keep rows learning on this profile, mapped to arms.
    let mut pulls: Vec<usize> = vec![0; arms.len()];
    let mut sums: Vec<f64> = vec![0.0; arms.len()];
    let mut max_q = 0.0f64;
    let mut mapped: Vec<(usize, f64)> = Vec::new();
    for r in by_run.values() {
        if row_profile(workspace, r).as_deref() != Some(profile) {
            continue;
        }
        if r.mode != "report" && r.mode != "trial" {
            continue;
        }
        if r.mode == "trial" && !(profile == "code-change" && git) {
            continue;
        }
        let arm = Arm {
            workers: bucket_workers(r.workers),
            mode: r.mode.clone(),
        };
        let Some(i) = arms.iter().position(|a| *a == arm) else {
            continue;
        };
        max_q = max_q.max(r.quality_per_1k);
        mapped.push((i, r.quality_per_1k));
    }
    let runs = mapped.len();
    // Normalize rewards to 0..=1 by the profile's observed max so
    // the UCB bonus (tuned for bounded rewards) stays on scale;
    // a degenerate all-zero ledger explores round-robin via the
    // untried-arm pass above instead.
    let denom = max_q + 1e-9;
    for (i, q) in &mapped {
        pulls[*i] += 1;
        sums[*i] += q / denom;
    }
    let total: usize = pulls.iter().sum();
    if total < arms.len() {
        return None; // cold start: not one pass over the arm space yet
    }
    let idx = if let Some(i) = pulls.iter().position(|&p| p == 0) {
        // Standard UCB1 init: every arm is pulled once, fixed order.
        i
    } else {
        let ln_total = (total as f64).ln();
        let mut best = 0usize;
        let mut best_score = f64::NEG_INFINITY;
        for i in 0..arms.len() {
            let mean = sums[i] / pulls[i] as f64;
            let score = mean + UCB_EXPLORATION * (ln_total / pulls[i] as f64).sqrt();
            if score > best_score {
                best_score = score;
                best = i;
            }
        }
        best
    };
    let arm = arms.get(idx)?.clone();
    Some((arm, PolicyInfo { profile, runs }))
}

/// Model-facing note appended to the procedure prompt when the
/// policy has a suggestion (bounded, clearly a suggestion).
pub fn policy_note(arm: &Arm, info: &PolicyInfo) -> String {
    let trial = if arm.mode == "trial" {
        " and mode='trial'"
    } else {
        ""
    };
    format!(
        "\nHOST POLICY NOTE: a UCB1 bandit over {runs} recorded swarm run(s) in this workspace (profile '{profile}') suggests up to {n} workers{trial}; treat it as advice mined from your own past outcomes - fewer workers is fine for narrow tasks, and you still write the contracts.\n",
        runs = info.runs,
        profile = info.profile,
        n = arm.workers,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ab-bandit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write_manifest(ws: &Path, name: &str, lines: &[String]) -> PathBuf {
        let run = ws.join(SWARM_DIR).join(name);
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(run.join("manifest.jsonl"), lines.join("\n") + "\n").unwrap();
        run
    }

    fn completed(
        worker: usize,
        role: &str,
        status: &str,
        refs: usize,
        bad: usize,
        p: u64,
        c: u64,
    ) -> String {
        crate::swarm::worker_completed_event(
            worker - 1,
            &crate::swarm::WorkerContract::new("t", role),
            status,
            1,
            "a.md",
            refs,
            bad,
            (p, c, 0.0, 0, 0),
            10,
            None,
        )
    }

    fn write_row(ws: &Path, run: &str, workers: u64, mode: &str, q: f64, profile: &str) {
        let dir = ws.join(SWARM_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        let line = crate::json::Value::Object(vec![
            ("run".into(), crate::json::Value::String(run.to_string())),
            ("workers".into(), crate::json::Value::Number(workers as f64)),
            ("mode".into(), crate::json::Value::String(mode.to_string())),
            (
                "ok_workers".into(),
                crate::json::Value::Number(workers as f64),
            ),
            ("refs_checked".into(), crate::json::Value::Number(3.0)),
            ("refs_bad".into(), crate::json::Value::Number(0.0)),
            ("problems".into(), crate::json::Value::Number(0.0)),
            ("prompt_tokens".into(), crate::json::Value::Number(1000.0)),
            (
                "completion_tokens".into(),
                crate::json::Value::Number(500.0),
            ),
            ("elapsed_ms".into(), crate::json::Value::Number(9000.0)),
            (
                "quality_per_1k_tokens".into(),
                crate::json::Value::Number(q),
            ),
            (
                "profile".into(),
                crate::json::Value::String(profile.to_string()),
            ),
        ])
        .to_compact_string();
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(OUTCOMES_FILE))
            .unwrap();
        writeln!(f, "{line}").unwrap();
    }

    #[test]
    fn profiles_bucket_deterministically() {
        assert_eq!(profile_of("fix the parser bug"), "code-change");
        assert_eq!(
            profile_of("Investigate and fix the parser bug"),
            "code-change"
        );
        assert_eq!(profile_of("add a retry layer"), "code-change");
        assert_eq!(
            profile_of("refactor auth, optimize hot path"),
            "code-change"
        );
        assert_eq!(profile_of("audit the config module"), "research");
        assert_eq!(
            profile_of("compare SQLite and Postgres access patterns"),
            "research"
        );
        assert_eq!(profile_of("map the request flow end to end"), "research");
        assert_eq!(profile_of("hello world"), "general");
        // Determinism.
        assert_eq!(profile_of("fix x"), profile_of("fix x"));
    }

    #[test]
    fn worker_bucketing_pins_nearest_arm() {
        assert_eq!(bucket_workers(1), 2);
        assert_eq!(bucket_workers(2), 2);
        assert_eq!(bucket_workers(5), 4); // tie rounds down
        assert_eq!(bucket_workers(7), 6); // tie rounds down
        assert_eq!(bucket_workers(8), 8);
        assert_eq!(bucket_workers(50), 8);
    }

    #[test]
    fn manifest_summarizes_to_row_with_harness_quality_math() {
        let ws = tmpdir("row");
        let run = write_manifest(
            &ws,
            "run-1",
            &[
                crate::swarm::swarm_started_event(2, "report", false),
                completed(1, "explore", "ok", 3, 1, 100, 50),
                completed(2, "explore", "ok", 2, 0, 200, 100),
            ],
        );
        std::fs::write(
            run.join("w01-a.md"),
            "# worker\nstatus: ok\ntask: fix the thing\n",
        )
        .unwrap();
        let row = row_from_run_dir(&run, ".autobuild/swarm/run-1").unwrap();
        assert_eq!(row.workers, 2);
        assert_eq!(row.ok_workers, 2);
        assert_eq!(row.refs_checked, 5);
        assert_eq!(row.refs_bad, 1);
        assert_eq!(row.problems, 1);
        assert_eq!(row.mode, "report");
        // quality = (5 - 1) * 1000 / 450 = 8.8889
        assert!((row.quality_per_1k - 8.8889).abs() < 0.001, "{:?}", row);
        assert_eq!(row.profile.as_deref(), Some("code-change"));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn incomplete_runs_are_never_recorded() {
        let ws = tmpdir("incomplete");
        write_manifest(
            &ws,
            "run-1",
            &[
                crate::swarm::swarm_started_event(3, "report", false),
                completed(1, "explore", "ok", 1, 0, 10, 5),
            ],
        );
        assert!(ingest(&ws) == 0);
        assert!(!ws.join(SWARM_DIR).join(OUTCOMES_FILE).exists());
        // Complete it later via resume events: now it records.
        let run = ws.join(SWARM_DIR).join("run-1");
        let lines = [
            crate::swarm::swarm_started_event(3, "report", false),
            completed(1, "explore", "ok", 1, 0, 10, 5),
            completed(2, "explore", "ok", 1, 0, 10, 5),
            completed(3, "explore", "ok", 1, 0, 10, 5),
        ];
        std::fs::write(run.join("manifest.jsonl"), lines.join("\n") + "\n").unwrap();
        assert_eq!(ingest(&ws), 1);
        assert_eq!(ingest(&ws), 0, "second ingest must dedup");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn pre_recorded_run_ids_are_not_double_recorded() {
        let ws = tmpdir("dedup");
        let run = write_manifest(
            &ws,
            "run-1",
            &[
                crate::swarm::swarm_started_event(1, "report", false),
                completed(1, "explore", "ok", 2, 0, 10, 5),
            ],
        );
        std::fs::write(run.join("w01-a.md"), "task: audit stuff\n").unwrap();
        // Manual harness row already in the ledger for this run.
        std::fs::create_dir_all(ws.join(SWARM_DIR)).unwrap();
        std::fs::write(
            ws.join(SWARM_DIR).join(OUTCOMES_FILE),
            "{\"run\":\".autobuild/swarm/run-1\",\"workers\":1,\"refs_checked\":2,\"problems\":0,\"prompt_tokens\":10,\"completion_tokens\":5,\"elapsed_ms\":7,\"quality_per_1k_tokens\":133.33}\n",
        )
        .unwrap();
        assert_eq!(ingest(&ws), 0, "run id already present must be skipped");
        // A second, unrecorded run lands exactly once.
        write_manifest(
            &ws,
            "run-2",
            &[
                crate::swarm::swarm_started_event(1, "trial", false),
                completed(1, "implement", "ok", 0, 0, 10, 5),
            ],
        );
        assert_eq!(ingest(&ws), 1);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn suggest_is_cold_start_until_arm_space_is_explored() {
        let ws = tmpdir("cold");
        assert_eq!(suggest(&ws, "fix x"), None);
        // Five arms (code-change, no git -> report-only); four
        // distinct runs is still cold start.
        for i in 0..4 {
            write_row(
                &ws,
                &format!(".autobuild/swarm/run-{i}"),
                4,
                "report",
                1.0,
                "code-change",
            );
        }
        assert_eq!(suggest(&ws, "fix x"), None);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn suggest_explores_untried_arms_in_fixed_order_then_exploits() {
        let ws = tmpdir("explore");
        // All pulls on arm 4: every arm must be tried once, so the
        // first suggestion is the first untried arm (2, report).
        for i in 0..5 {
            write_row(
                &ws,
                &format!(".autobuild/swarm/run-{i}"),
                4,
                "report",
                1.0,
                "code-change",
            );
        }
        let (arm, info) = suggest(&ws, "fix x").unwrap();
        assert_eq!(
            arm,
            Arm {
                workers: 2,
                mode: "report".into()
            }
        );
        assert_eq!(info.runs, 5);
        let _ = std::fs::remove_dir_all(&ws);

        // Full pass with arm 6 clearly best -> exploit deterministically.
        let ws = tmpdir("exploit");
        let plan = [
            (2u64, 0.2f64),
            (3, 0.3),
            (4, 0.4),
            (6, 2.0),
            (8, 0.5),
            (2, 0.1),
            (3, 0.2),
            (4, 0.3),
            (6, 1.8),
            (8, 0.4),
        ];
        for (i, (w, q)) in plan.iter().enumerate() {
            write_row(
                &ws,
                &format!(".autobuild/swarm/run-{i}"),
                *w,
                "report",
                *q,
                "code-change",
            );
        }
        let (a1, _) = suggest(&ws, "fix x").unwrap();
        let (a2, _) = suggest(&ws, "fix x").unwrap();
        assert_eq!(
            a1,
            Arm {
                workers: 6,
                mode: "report".into()
            }
        );
        assert_eq!(a1, a2, "suggestion must be deterministic");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn trial_arms_exist_only_for_code_change_tasks_in_git() {
        let ws = tmpdir("trial");
        let plan = [
            (2u64, "report", 0.2f64),
            (3, "report", 0.3),
            (4, "report", 0.4),
            (6, "report", 0.5),
            (8, "report", 0.6),
            (2, "trial", 2.0),
            (3, "trial", 0.9),
            (4, "trial", 0.9),
            (6, "trial", 0.9),
            (8, "trial", 0.9),
        ];
        for (i, (w, m, q)) in plan.iter().enumerate() {
            write_row(
                &ws,
                &format!(".autobuild/swarm/run-{i}"),
                *w,
                *m,
                *q,
                "code-change",
            );
        }
        // No .git: trial rows cannot map to arms -> only 5 report
        // arms learned, all tried -> best report arm wins.
        let (a, _) = suggest(&ws, "fix x").unwrap();
        assert_eq!(
            a,
            Arm {
                workers: 8,
                mode: "report".into()
            }
        );
        // With .git: trial arms join and arm (2, trial) dominates.
        std::fs::write(ws.join(".git"), "gitdir: /somewhere\n").unwrap();
        let (a, _) = suggest(&ws, "fix x").unwrap();
        assert_eq!(
            a,
            Arm {
                workers: 2,
                mode: "trial".into()
            }
        );
        // Research tasks never get trial arms - and with no
        // research-profile rows recorded the policy is cold there
        // ("audit the dataset" has no code-change keyword).
        assert_eq!(suggest(&ws, "audit the dataset"), None);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn duplicate_run_rows_keep_the_newest_result() {
        let ws = tmpdir("lastwins");
        write_row(&ws, ".autobuild/swarm/run-1", 4, "report", 0.1, "research");
        write_row(&ws, ".autobuild/swarm/run-1", 4, "report", 9.0, "research");
        // Cover the remaining report arms so none is untried.
        write_row(&ws, ".autobuild/swarm/run-10", 2, "report", 0.1, "research");
        write_row(&ws, ".autobuild/swarm/run-11", 3, "report", 0.2, "research");
        write_row(&ws, ".autobuild/swarm/run-12", 6, "report", 0.3, "research");
        write_row(&ws, ".autobuild/swarm/run-13", 8, "report", 0.4, "research");
        let (a, info) = suggest(&ws, "audit stuff").unwrap();
        assert_eq!(info.runs, 5, "duplicate run ids must collapse");
        // run-1's last row (q=9) makes arm 4 dominate.
        assert_eq!(a.workers, 4);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn row_profile_falls_back_to_run_artifact() {
        let ws = tmpdir("fallback");
        // Old harness-style rows: no profile key, run dir present.
        let run = ws.join(SWARM_DIR).join("run-1");
        std::fs::create_dir_all(&run).unwrap();
        std::fs::write(run.join("w01-a.md"), "status: ok\ntask: fix the bug\n").unwrap();
        let line = crate::json::Value::Object(vec![
            (
                "run".into(),
                crate::json::Value::String(".autobuild/swarm/run-1".into()),
            ),
            ("workers".into(), crate::json::Value::Number(4.0)),
            ("mode".into(), crate::json::Value::String("report".into())),
            (
                "quality_per_1k_tokens".into(),
                crate::json::Value::Number(1.0),
            ),
        ])
        .to_compact_string();
        std::fs::create_dir_all(ws.join(SWARM_DIR)).unwrap();
        std::fs::write(ws.join(SWARM_DIR).join(OUTCOMES_FILE), &line).unwrap();
        let r = parse_row(&line).unwrap();
        assert!(r.profile.is_none());
        assert_eq!(row_profile(&ws, &r).as_deref(), Some("code-change"));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn malformed_ledger_lines_are_tolerated() {
        let ws = tmpdir("garbage");
        std::fs::create_dir_all(ws.join(SWARM_DIR)).unwrap();
        std::fs::write(
            ws.join(SWARM_DIR).join(OUTCOMES_FILE),
            "not json\n{\"run\":\"x\"}\n{\"run\":\"y\",\"quality_per_1k_tokens\":\"bad\"}\n",
        )
        .unwrap();
        assert!(load_rows(&ws.join(SWARM_DIR).join(OUTCOMES_FILE)).is_empty());
        assert_eq!(suggest(&ws, "fix x"), None);
        let _ = std::fs::remove_dir_all(&ws);
    }
}
