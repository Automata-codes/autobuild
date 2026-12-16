//! Multi-worker swarm runs (S1/S3/S5 of the swarm plan).
//!
//! Architecture, from the research: lead-as-manager (OpenAI
//! "agents as tools"), bounded workers with explicit delegation
//! contracts (Anthropic), worker output persisted as filesystem
//! artifacts so the lead reads files rather than summaries of
//! summaries, deterministic verification of `path:line`
//! references (FACT-lite, same discipline as `/deep` citations),
//! and an execution gate: implement workers PROPOSE patches in
//! artifacts - the lead applies them and runs tests - because
//! execution-grounded verification is the largest measured
//! coding gain in the multi-agent literature (AgentForge,
//! arXiv:2604.13120). Parallel workers are read-only by
//! construction (deny list in `agent.rs::spawn_swarm`); the
//! min-cut result (arXiv:2606.13733) is why tightly coupled
//! writers are never fanned out.

use std::path::{Path, PathBuf};

/// Hard cap on workers per swarm call. The lead is prompted to
/// use <=4 for most work (Claude Code agent-teams guidance);
/// 8 is the enforced ceiling, not a suggestion target.
pub const MAX_SWARM_WORKERS: usize = 8;
const MAX_TASK_CHARS: usize = 4_000;
const MAX_FIELD_CHARS: usize = 2_000;
/// Artifact body cap: a worker report past this is truncated
/// with an explicit marker (the full text also lives in the
/// worker summary, truncated at the same bound by the host).
const MAX_ARTIFACT_BYTES: usize = 32 * 1024;

/// One worker's delegation contract. Everything a worker needs
/// is stated up front - it cannot ask questions back.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkerContract {
    pub task: String,
    /// What this worker must NOT cover (a sibling owns it).
    pub boundaries: Option<String>,
    /// Expected output shape (default: findings with file:line).
    pub output: Option<String>,
    /// "explore" (read-only report) or "implement" (propose a
    /// patch in the artifact; never applied by the worker).
    pub role: String,
}

/// Parse + validate `spawn_swarm` arguments:
/// `{"tasks":[{task,boundaries?,output?,role?}...], "max_turns"?}`.
/// Closed schema like every other tool: unknown keys rejected.
pub fn parse_spawn_swarm_args(
    arguments: &str,
) -> Result<(Vec<WorkerContract>, Option<u64>), String> {
    let value = crate::json::parse(arguments)
        .map_err(|e| format!("spawn_swarm arguments are not valid JSON: {e}"))?;
    let obj = value.as_object().ok_or_else(|| {
        "spawn_swarm arguments must be a JSON object; expected {\"tasks\":[{\"task\":\"...\"}]}"
            .to_string()
    })?;
    for (k, _) in obj {
        if k != "tasks" && k != "max_turns" {
            return Err(format!(
                "spawn_swarm: unknown argument '{k}' (allowed: tasks, max_turns)"
            ));
        }
    }
    let max_turns = match value.get("max_turns") {
        None | Some(crate::json::Value::Null) => None,
        Some(crate::json::Value::Number(n)) if *n >= 0.0 && n.fract() == 0.0 => Some(*n as u64),
        Some(_) => return Err("spawn_swarm: max_turns must be a non-negative integer".to_string()),
    };
    let tasks = value
        .get("tasks")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "spawn_swarm: 'tasks' must be an array of worker contracts".to_string())?;
    if tasks.is_empty() {
        return Err(
            "spawn_swarm: 'tasks' is empty - give at least one worker contract".to_string(),
        );
    }
    if tasks.len() > MAX_SWARM_WORKERS {
        return Err(format!(
            "spawn_swarm: {} workers exceeds the hard cap of {MAX_SWARM_WORKERS}; split the swarm into sequential calls",
            tasks.len()
        ));
    }
    let mut contracts = Vec::with_capacity(tasks.len());
    for (i, t) in tasks.iter().enumerate() {
        let o = t.as_object().ok_or_else(|| {
            format!("spawn_swarm: tasks[{i}] must be an object like {{\"task\":\"...\"}}")
        })?;
        for (k, _) in o {
            if !matches!(k.as_str(), "task" | "boundaries" | "output" | "role") {
                return Err(format!(
                    "spawn_swarm: tasks[{i}] unknown key '{k}' (allowed: task, boundaries, output, role)"
                ));
            }
        }
        let task = required_str(t, "task").ok_or_else(|| {
            format!("spawn_swarm: tasks[{i}].task is required and must be a string")
        })?;
        if task.trim().is_empty() {
            return Err(format!("spawn_swarm: tasks[{i}].task is empty"));
        }
        if task.chars().count() > MAX_TASK_CHARS {
            return Err(format!(
                "spawn_swarm: tasks[{i}].task exceeds {MAX_TASK_CHARS} chars; state it tighter or split it"
            ));
        }
        let boundaries = optional_str(t, "boundaries", i)?;
        let output = optional_str(t, "output", i)?;
        let role_raw = optional_str(t, "role", i)?.unwrap_or_else(|| "explore".to_string());
        let role = match role_raw.trim().to_ascii_lowercase().as_str() {
            "explore" | "research" | "audit" | "review" | "read" | "readonly" | "read-only" => {
                "explore"
            }
            "implement" | "code" | "coder" | "patch" => "implement",
            other => {
                return Err(format!(
                    "spawn_swarm: tasks[{i}].role '{other}' unknown (expected explore|implement)"
                ))
            }
        }
        .to_string();
        contracts.push(WorkerContract {
            task: task.trim().to_string(),
            boundaries,
            output,
            role,
        });
    }
    Ok((contracts, max_turns))
}

fn required_str(v: &crate::json::Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(str::to_string)
}

fn optional_str(v: &crate::json::Value, key: &str, idx: usize) -> Result<Option<String>, String> {
    match v.get(key) {
        None | Some(crate::json::Value::Null) => Ok(None),
        Some(crate::json::Value::String(s)) => {
            if s.chars().count() > MAX_FIELD_CHARS {
                return Err(format!(
                    "spawn_swarm: tasks[{idx}].{key} exceeds {MAX_FIELD_CHARS} chars"
                ));
            }
            let s = s.trim().to_string();
            Ok(if s.is_empty() { None } else { Some(s) })
        }
        Some(_) => Err(format!("spawn_swarm: tasks[{idx}].{key} must be a string")),
    }
}

/// The prompt a worker runs under. The contract is restated in
/// full (workers share nothing with the lead), boundaries are
/// explicit (duplicate coverage is the classic swarm failure),
/// and implement workers are told their output is a PROPOSAL.
pub fn worker_prompt(c: &WorkerContract, idx: usize, total: usize) -> String {
    let mut p = format!(
        "You are swarm worker {}/{} (role: {}). You cannot ask questions back and you cannot spawn subagents. You are READ-ONLY: file-writing and shell tools are denied for you - your output is a report (the host saves it as an artifact), findings you state are read from that artifact by the lead.\n\nTASK:\n{}\n",
        idx + 1,
        total,
        c.role,
        c.task
    );
    if let Some(b) = &c.boundaries {
        p.push_str(&format!(
            "\nBOUNDARIES - do NOT cover these (a sibling worker owns them): {b}\n"
        ));
    }
    if let Some(o) = &c.output {
        p.push_str(&format!("\nEXPECTED OUTPUT: {o}\n"));
    }
    if c.role == "implement" {
        p.push_str(
            "\nIMPLEMENT ROLE: do not edit files (you cannot). Produce a concrete proposal: the exact unified diff (or exact replacement text) the lead should apply, the files it touches, and how the lead must verify it (which tests to run). A proposal that cannot be applied verbatim is useless - quote exact current code from your reads.\n",
        );
    } else {
        p.push_str(
            "\nEXPLORE ROLE: report findings with concrete file:line references for every claim (e.g. src/agent.rs:4651). No reference, no claim. End with an explicit coverage note: what you inspected and what you deliberately did not.\n",
        );
    }
    p
}

/// Deterministic FACT-lite check: every `path:line` reference in
/// `text` must resolve to an existing workspace file whose line
/// count reaches the cited line. Returns (checked, bad) with
/// bad capped at 10 entries. References are whitespace/backtick
/// tokens with trailing punctuation trimmed; paths must be
/// workspace-relative with normal components only.
pub fn verify_refs(workspace: &Path, text: &str) -> (usize, Vec<String>) {
    let mut checked = 0usize;
    let mut bad: Vec<String> = Vec::new();
    for tok in text.split(|c: char| c.is_whitespace() || c == '`') {
        let tok = tok.trim_matches(|c: char| {
            matches!(
                c,
                '(' | ')' | '[' | ']' | '{' | '}' | '"' | '\'' | ',' | ';' | '!'
            )
        });
        let tok = tok.trim_end_matches(':');
        let Some(colon) = tok.rfind(':') else {
            continue;
        };
        let (path, line_s) = tok.split_at(colon);
        let line_s = &line_s[1..];
        if line_s.is_empty() || !line_s.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        // Only path-like tokens count as references (avoids
        // clock times, ratio text, C:\ style accidents).
        if !path.contains('/') && !path.contains('.') {
            continue;
        }
        if path.starts_with('/') || path.split('/').any(|c| c == ".." || c.is_empty()) {
            continue;
        }
        let Ok(line_no) = line_s.parse::<usize>() else {
            continue;
        };
        if line_no == 0 {
            continue;
        }
        checked += 1;
        let full = workspace.join(path);
        let ok = std::fs::read(&full)
            .map(|bytes| {
                let capped: &[u8] = if bytes.len() > 1_048_576 {
                    &bytes[..1_048_576]
                } else {
                    &bytes
                };
                capped.iter().filter(|&&b| b == b'\n').count() + 1 >= line_no
            })
            .unwrap_or(false);
        if !ok && bad.len() < 10 {
            bad.push(tok.to_string());
        }
    }
    (checked, bad)
}

/// Run directory name under `.autobuild/swarm/`: slug of the
/// first task + millisecond timestamp (sorts chronologically,
/// collision-safe enough for one lead process).
pub fn run_dir_name(first_task: &str) -> String {
    let slug = crate::research::slugify(first_task);
    let slug: String = slug
        .chars()
        .take(28)
        .collect::<String>()
        .trim_end_matches('-')
        .to_string();
    let slug = if slug.is_empty() {
        "run".to_string()
    } else {
        slug
    };
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{slug}-{millis}")
}

/// Create the swarm run dir (0700 where supported) and return
/// (absolute dir, workspace-relative posix path).
pub fn init_run_dir(workspace: &Path, first_task: &str) -> Result<(PathBuf, String), String> {
    let name = run_dir_name(first_task);
    let rel = format!(".autobuild/swarm/{name}");
    let dir = workspace.join(&rel);
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create swarm run dir {rel}: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok((dir, rel))
}

/// Write one worker artifact; returns its file name. The body
/// is capped with an explicit truncation marker.
pub fn write_artifact(
    dir: &Path,
    idx: usize,
    c: &WorkerContract,
    status: &str,
    body: &str,
) -> Result<String, String> {
    let name = format!("w{:02}-{}.md", idx + 1, crate::research::slugify(&c.task));
    let name: String = name.chars().take(80).collect();
    let mut text = format!(
        "# swarm worker {} ({})\nstatus: {}\n\n## contract\ntask: {}\n",
        idx + 1,
        c.role,
        status,
        c.task
    );
    if let Some(b) = &c.boundaries {
        text.push_str(&format!("boundaries: {b}\n"));
    }
    if let Some(o) = &c.output {
        text.push_str(&format!("expected output: {o}\n"));
    }
    text.push_str("\n## report\n");
    if body.len() > MAX_ARTIFACT_BYTES {
        let cut = body
            .char_indices()
            .nth(MAX_ARTIFACT_BYTES / 4)
            .map(|(i, _)| i)
            .unwrap_or(body.len());
        text.push_str(&body[..cut.min(body.len())]);
        text.push_str("\n\n[artifact truncated by host at 32KiB - the lead saw the same bound; re-ask this worker narrower if more is needed]\n");
    } else {
        text.push_str(body);
    }
    std::fs::write(dir.join(&name), text)
        .map_err(|e| format!("cannot write swarm artifact {name}: {e}"))?;
    Ok(name)
}

/// One manifest.jsonl line (structured via the stdlib JSON
/// writer - values are worker/model-controlled text).
pub fn manifest_line(
    idx: usize,
    c: &WorkerContract,
    status: &str,
    tool_calls: usize,
    artifact: &str,
    refs_checked: usize,
    refs_bad: usize,
) -> String {
    crate::json::Value::Object(vec![
        (
            "worker".into(),
            crate::json::Value::Number((idx + 1) as f64),
        ),
        ("role".into(), crate::json::Value::String(c.role.clone())),
        (
            "status".into(),
            crate::json::Value::String(status.to_string()),
        ),
        (
            "tool_calls".into(),
            crate::json::Value::Number(tool_calls as f64),
        ),
        (
            "artifact".into(),
            crate::json::Value::String(artifact.to_string()),
        ),
        (
            "refs_checked".into(),
            crate::json::Value::Number(refs_checked as f64),
        ),
        (
            "refs_bad".into(),
            crate::json::Value::Number(refs_bad as f64),
        ),
    ])
    .to_compact_string()
}

/// `/swarm <task> [--workers N] [--effort quick|standard|deep]`:
/// strip flags, return (task, suggested worker count). The
/// session layer rewrites the line into a procedure prompt
/// (same shape as `/deep`); `spawn_swarm` enforces the caps.
pub fn parse_swarm_args(rest: &str) -> Result<(String, Option<u64>), String> {
    let mut words: Vec<String> = Vec::new();
    let mut workers: Option<u64> = None;
    let mut it = rest.split_whitespace().peekable();
    while let Some(w) = it.next() {
        if w == "--workers" {
            let n = it.next().ok_or("swarm: --workers needs a number")?;
            workers = Some(
                n.parse::<u64>()
                    .map_err(|_| format!("swarm: --workers '{n}' is not a number"))?,
            );
        } else if let Some(v) = w.strip_prefix("--workers=") {
            workers = Some(
                v.parse::<u64>()
                    .map_err(|_| format!("swarm: --workers '{v}' is not a number"))?,
            );
        } else if w == "--effort" {
            let e = it.next().ok_or("swarm: --effort needs a tier")?;
            crate::research::Effort::parse(e).map_err(|m| format!("swarm: {m}"))?;
        } else if let Some(v) = w.strip_prefix("--effort=") {
            crate::research::Effort::parse(v).map_err(|m| format!("swarm: {m}"))?;
        } else {
            words.push(w.to_string());
        }
    }
    let task = words.join(" ");
    if task.is_empty() {
        return Err(
            "usage: /swarm <task> [--workers N] [--effort quick|standard|deep]".to_string(),
        );
    }
    Ok((task, workers))
}

/// Procedure prompt behind `/swarm` (the `/deep` pattern: the
/// normal turn path runs it; `spawn_swarm` enforces the caps).
pub fn swarm_prompt(task: &str, workers: Option<u64>) -> String {
    let cap = workers
        .map(|n| (n as usize).clamp(1, MAX_SWARM_WORKERS))
        .unwrap_or(4);
    format!(
        "Run a swarm on this task with spawn_swarm: break it into {cap} or fewer independent worker contracts, each with a complete 'task' statement and explicit 'boundaries' naming what sibling workers own (no overlapping coverage, no gaps). Use role 'explore' for research/audit questions (parallel, read-only) and role 'implement' only for concrete changes - implement workers PROPOSE diffs in their artifacts; you must apply them yourself and verify with run_tests before claiming success. Simple lookups do not need a swarm: use one worker or answer directly. After spawn_swarm returns, READ the artifact files it lists (do not rely on the inline summaries alone), fix any bad file:line references it flags, then synthesize the final answer.\n\nTASK: {task}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ab-swarm-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn parse_contracts_ok_and_rejects() {
        let (cs, mt) = parse_spawn_swarm_args(
            r#"{"tasks":[{"task":"audit X","boundaries":"not Y","role":"research"},{"task":"patch Z","role":"implement"}],"max_turns":3}"#,
        )
        .unwrap();
        assert_eq!(cs.len(), 2);
        assert_eq!(cs[0].role, "explore");
        assert_eq!(cs[1].role, "implement");
        assert_eq!(mt, Some(3));
        // Empty, over-cap, unknown key, bad role, missing task.
        assert!(parse_spawn_swarm_args(r#"{"tasks":[]}"#).is_err());
        let many = format!(
            "{{\"tasks\":[{}]}}",
            (0..9)
                .map(|i| format!("{{\"task\":\"t{i}\"}}"))
                .collect::<Vec<_>>()
                .join(",")
        );
        assert!(parse_spawn_swarm_args(&many).unwrap_err().contains("cap"));
        assert!(parse_spawn_swarm_args(r#"{"tasks":[{"task":"a","zap":1}]}"#).is_err());
        assert!(parse_spawn_swarm_args(r#"{"tasks":[{"task":"a","role":"boss"}]}"#).is_err());
        assert!(parse_spawn_swarm_args(r#"{"tasks":[{"role":"explore"}]}"#).is_err());
        assert!(parse_spawn_swarm_args(r#"{"tasks":[{"task":"  "}]}"#).is_err());
        assert!(parse_spawn_swarm_args(r#"{"tasks":[{"task":"a"}],"bogus":1}"#).is_err());
        assert!(parse_spawn_swarm_args("not json").is_err());
    }

    #[test]
    fn verify_refs_resolves_and_flags() {
        let dir = tmpdir("refs");
        std::fs::write(dir.join("a.rs"), "l1\nl2\nl3\n").unwrap();
        let (checked, bad) = verify_refs(
            &dir,
            "see a.rs:2 and `a.rs:99` plus missing.rs:1 and time 12:30",
        );
        assert_eq!(checked, 3, "12:30 is not a path-like ref");
        assert_eq!(bad.len(), 2, "{bad:?}");
        assert!(bad.iter().any(|b| b.contains("a.rs:99")));
        assert!(bad.iter().any(|b| b.contains("missing.rs:1")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_swarm_slash_args() {
        let (t, w) = parse_swarm_args("audit the parser --workers 3").unwrap();
        assert_eq!(t, "audit the parser");
        assert_eq!(w, Some(3));
        let (t2, w2) = parse_swarm_args("compare x and y --effort deep").unwrap();
        assert_eq!(t2, "compare x and y");
        assert_eq!(w2, None);
        assert!(parse_swarm_args("  ").is_err());
        assert!(parse_swarm_args("x --effort bogus").is_err());
        assert!(swarm_prompt("do x", Some(99)).contains("8 or fewer"));
    }

    #[test]
    fn worker_prompt_states_contract() {
        let c = WorkerContract {
            task: "audit the auth module".into(),
            boundaries: Some("not billing".into()),
            output: None,
            role: "explore".into(),
        };
        let p = worker_prompt(&c, 0, 3);
        assert!(p.contains("1/3"));
        assert!(p.contains("BOUNDARIES"));
        assert!(p.contains("READ-ONLY"));
        let ci = WorkerContract {
            role: "implement".into(),
            ..c
        };
        assert!(
            worker_prompt(&ci, 1, 3).contains("PROPOSAL")
                || worker_prompt(&ci, 1, 3).contains("proposal")
        );
    }
}
