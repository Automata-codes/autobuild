//! Verification discovery, evidence records, and the finish gate.
//!
//! "Done" is a claim that must be backed by evidence. This module makes
//! that mechanical:
//!
//! 1. `discover` finds project verification commands from Cargo.toml,
//!    package.json scripts, Makefile targets, pyproject.toml, and CI
//!    workflow `run:` steps.
//! 2. `run_verification` executes a verify command inside sandbox tier 1
//!    (network denied, workspace-only writes) and records a redacted
//!    verification event with a workspace fingerprint.
//! 3. Contract criteria are evaluated mechanically; each pass is recorded
//!    as evidence tied to the criterion id and the workspace fingerprint.
//! 4. `check_finish` refuses a completion claim unless every contract
//!    criterion passes now, green verification exists for the current
//!    workspace state, a critic pass is recorded for that state, and the
//!    todo ledger is fully done.
//!
//! Failed verification commands are cached per (command, workspace
//! fingerprint) so unchanged code is not retested in a loop.

use crate::contract::{AcceptanceCriterion, CriterionCheck, TaskContract};
use crate::events::{now_unix_ms, AuditLog};
use crate::json::Json;
use crate::planner::{CriticVerdict, TodoLedger, TodoStatus};
use crate::sandbox_exec::{run_tier1, tier1_available, SandboxRequest};
use crate::vault;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyCandidate {
    pub command: String,
    pub source: String,
    pub kind: String,
}

/// Mechanically discover verification commands for a workspace. Order is
/// deterministic (project manifests first, then CI hints), and duplicates
/// are removed.
pub fn discover(workspace: &Path) -> Vec<VerifyCandidate> {
    let mut out: Vec<VerifyCandidate> = Vec::new();
    let mut push = |command: String, source: &str, kind: &str| {
        let command = command.trim().to_string();
        if command.is_empty() {
            return;
        }
        if out.iter().any(|c| c.command == command) {
            return;
        }
        out.push(VerifyCandidate {
            command,
            source: source.to_string(),
            kind: kind.to_string(),
        });
    };

    if workspace.join("Cargo.toml").is_file() {
        push("cargo test --quiet".to_string(), "Cargo.toml", "cargo");
    }
    if let Ok(text) = std::fs::read_to_string(workspace.join("package.json")) {
        if let Ok(json) = Json::parse(&text) {
            if let Some(scripts) = json.get("scripts").and_then(|s| s.as_object()) {
                for (name, cmd) in scripts {
                    let cmd_str = cmd.as_str().unwrap_or("");
                    if matches!(name.as_str(), "test" | "lint" | "typecheck" | "check")
                        && !cmd_str.contains("no test specified")
                    {
                        let command = if name == "test" {
                            "npm test --silent".to_string()
                        } else {
                            format!("npm run {name} --silent")
                        };
                        push(command, "package.json", "npm");
                    }
                }
                // Build scripts are also verification but lower priority.
                if scripts.contains_key("build") {
                    let cmd_str = scripts.get("build").and_then(|v| v.as_str()).unwrap_or("");
                    if !cmd_str.contains("no test specified") {
                        push("npm run build --silent".to_string(), "package.json", "npm");
                    }
                }
            }
        }
    }
    for makefile in ["Makefile", "makefile", "GNUmakefile"] {
        let path = workspace.join(makefile);
        if let Ok(text) = std::fs::read_to_string(&path) {
            for line in text.lines() {
                if line.starts_with('\t') || line.starts_with('#') {
                    continue;
                }
                let Some((targets, _)) = line.split_once(':') else {
                    continue;
                };
                if targets.contains('=') {
                    continue;
                }
                for target in ["verify", "check", "test"] {
                    if targets.split_whitespace().any(|t| t == target) {
                        push(format!("make {target}"), makefile, "make");
                    }
                }
            }
        }
    }
    let pyproject = workspace.join("pyproject.toml");
    if let Ok(text) = std::fs::read_to_string(&pyproject) {
        if text.contains("[tool.pytest") || text.contains("pytest") {
            push("python3 -m pytest -q".to_string(), "pyproject.toml", "pytest");
        }
    }
    if workspace.join("pytest.ini").is_file()
        || workspace.join("tox.ini").is_file()
        || workspace.join("setup.cfg").is_file()
    {
        push("python3 -m pytest -q".to_string(), "pytest config", "pytest");
    }
    if workspace.join("go.mod").is_file() {
        push("go test ./...".to_string(), "go.mod", "go");
    }
    // CI workflow hints: only simple verification-looking `run:` lines
    // are imported as suggestions; they still execute in the sandbox.
    let ci_dir = workspace.join(".github").join("workflows");
    if let Ok(entries) = std::fs::read_dir(&ci_dir) {
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                matches!(
                    p.extension().and_then(|e| e.to_str()),
                    Some("yml") | Some("yaml")
                )
            })
            .collect();
        paths.sort();
        for path in paths {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let rel = path
                .strip_prefix(workspace)
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            for line in text.lines() {
                let trimmed = line.trim_start();
                let body = trimmed
                    .strip_prefix("- run:")
                    .or_else(|| trimmed.strip_prefix("run:"))
                    .map(str::trim)
                    .unwrap_or("");
                // Skip YAML block scalars here; direct commands only.
                if body.is_empty() || body == "|" || body == ">" || body.starts_with('#') {
                    continue;
                }
                let cmd = body.trim_matches(|c| c == '"' || c == '\'').trim();
                if looks_like_verify_command(cmd) {
                    push(cmd.to_string(), &rel, "ci");
                }
            }
        }
    }
    out
}

fn looks_like_verify_command(cmd: &str) -> bool {
    let lower = cmd.to_ascii_lowercase();
    let starts = [
        "cargo test",
        "cargo check",
        "cargo clippy",
        "cargo build",
        "npm test",
        "npm run test",
        "npm run lint",
        "npm run build",
        "npm ci",
        "yarn test",
        "pnpm test",
        "pytest",
        "python -m pytest",
        "python3 -m pytest",
        "make test",
        "make check",
        "go test",
        "deno test",
    ];
    starts.iter().any(|s| lower.starts_with(s)) && !cmd.contains('\n')
}

/// Deterministic bounded fingerprint of workspace content (regular files
/// and symlink targets), skipping VCS/build/state directories. Used to tie
/// verification/critic evidence to the exact code state it judged.
pub fn workspace_fingerprint(workspace: &Path) -> String {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    collect_files(workspace, workspace, &mut files, 0);
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut mix = |bytes: &[u8]| {
        for b in bytes {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    };
    const MAX_FILES: usize = 4096;
    const MAX_HASH_BYTES_PER_FILE: usize = 1024 * 1024;
    for (rel, path) in files.iter().take(MAX_FILES) {
        mix(rel.as_bytes());
        mix(b"\0");
        if let Ok(meta) = std::fs::symlink_metadata(path) {
            if meta.file_type().is_symlink() {
                if let Ok(target) = std::fs::read_link(path) {
                    mix(b"L");
                    mix(target.to_string_lossy().as_bytes());
                }
                continue;
            }
            mix(b"F");
            mix(meta.len().to_string().as_bytes());
            if let Ok(mut f) = std::fs::File::open(path) {
                use std::io::Read as _;
                let mut buf = [0u8; 8192];
                let mut total = 0usize;
                loop {
                    match f.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            total += n;
                            mix(&buf[..n]);
                            if total >= MAX_HASH_BYTES_PER_FILE {
                                break;
                            }
                        }
                    }
                }
            }
        }
        mix(b"\n");
    }
    format!("wf-{hash:016x}-{}", files.len().min(MAX_FILES))
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>, depth: usize) {
    if depth > 12 || out.len() >= 5000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if matches!(
            name.as_str(),
            ".git" | "target" | ".autobuild" | "node_modules" | ".venv" | "venv"
        ) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        if meta.file_type().is_symlink() {
            out.push((rel, path));
        } else if meta.is_dir() {
            collect_files(root, &path, out, depth + 1);
        } else if meta.is_file() {
            out.push((rel, path));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationRun {
    pub command: String,
    pub passed: bool,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub duration_ms: u64,
    pub output_summary: String,
    pub workspace_fingerprint: String,
}

/// Run one verify command inside sandbox tier 1. Output is redacted and
/// summarized (bounded) before it can reach evidence or traces.
pub fn run_verification(
    workspace: &Path,
    command: &str,
    timeout_secs: u64,
) -> Result<VerificationRun, String> {
    let command = command.trim();
    if command.is_empty() {
        return Err("empty verification command".into());
    }
    if !tier1_available() {
        return Err(
            "sandbox tier 1 (bwrap) unavailable; refusing to run verification unsandboxed".into(),
        );
    }
    let fingerprint = workspace_fingerprint(workspace);
    let req = SandboxRequest::new(workspace, command).timeout(timeout_secs.max(1));
    let out = run_tier1(&req).map_err(|e| e.to_string())?;
    let combined = out.combined();
    let summary = summarize_output(&combined, 2000);
    Ok(VerificationRun {
        command: command.to_string(),
        passed: out.success(),
        exit_code: out.status,
        timed_out: out.timed_out,
        duration_ms: out.duration_ms,
        output_summary: vault::redact(&summary),
        workspace_fingerprint: fingerprint,
    })
}

fn summarize_output(text: &str, max_chars: usize) -> String {
    let cleaned = text.trim();
    if cleaned.chars().count() <= max_chars {
        return cleaned.to_string();
    }
    let head: String = cleaned.chars().take(max_chars * 3 / 4).collect();
    let tail: String = cleaned
        .chars()
        .rev()
        .take(max_chars / 4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{head}\n[... omitted ...]\n{tail}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceKind {
    Verification,
    Criterion,
    Critic,
    Diff,
}

impl EvidenceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EvidenceKind::Verification => "verification",
            EvidenceKind::Criterion => "criterion",
            EvidenceKind::Critic => "critic",
            EvidenceKind::Diff => "diff",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        Some(match s {
            "verification" => EvidenceKind::Verification,
            "criterion" => EvidenceKind::Criterion,
            "critic" => EvidenceKind::Critic,
            "diff" => EvidenceKind::Diff,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceRecord {
    pub id: String,
    pub kind: EvidenceKind,
    /// Criterion id for Criterion evidence, command for Verification,
    /// description for Critic/Diff.
    pub subject: String,
    pub passed: bool,
    pub detail: String,
    pub workspace_fingerprint: String,
    pub timestamp_ms: u128,
}

impl EvidenceRecord {
    pub fn to_json(&self) -> Json {
        let mut o = Json::object();
        o.insert("id", Json::str(&self.id));
        o.insert("kind", Json::str(self.kind.as_str()));
        o.insert("subject", Json::str(&self.subject));
        o.insert("passed", Json::bool(self.passed));
        o.insert("detail", Json::str(vault::redact(&self.detail)));
        o.insert("workspace_fingerprint", Json::str(&self.workspace_fingerprint));
        o.insert("timestamp_ms", Json::num(self.timestamp_ms));
        o
    }
}

#[derive(Debug, Default)]
pub struct EvidenceLedger {
    records: Vec<EvidenceRecord>,
    next_id: u64,
    audit: AuditLog,
}

impl EvidenceLedger {
    pub fn new() -> Self {
        Self {
            records: Vec::new(),
            next_id: 1,
            audit: AuditLog::new(None),
        }
    }

    pub fn with_audit(mut self, audit: AuditLog) -> Self {
        self.audit = audit;
        self
    }

    pub fn records(&self) -> &[EvidenceRecord] {
        &self.records
    }

    pub fn get(&self, id: &str) -> Option<&EvidenceRecord> {
        self.records.iter().find(|r| r.id == id)
    }

    fn push(
        &mut self,
        kind: EvidenceKind,
        subject: impl Into<String>,
        passed: bool,
        detail: impl Into<String>,
        workspace_fingerprint: impl Into<String>,
    ) -> String {
        let id = format!("ev:{}:{}", kind.as_str(), self.next_id);
        self.next_id += 1;
        let record = EvidenceRecord {
            id: id.clone(),
            kind,
            subject: subject.into(),
            passed,
            detail: vault::redact(&detail.into()),
            workspace_fingerprint: workspace_fingerprint.into(),
            timestamp_ms: now_unix_ms(),
        };
        self.audit.record(
            "verifier",
            if record.passed { "evidence_pass" } else { "evidence_fail" },
            &format!(
                "id={} kind={} subject={} detail={}",
                record.id,
                record.kind.as_str(),
                record.subject,
                record.detail
            ),
        );
        self.records.push(record);
        id
    }

    pub fn record_verification(&mut self, run: &VerificationRun) -> String {
        self.push(
            EvidenceKind::Verification,
            run.command.clone(),
            run.passed,
            format!(
                "exit={:?} timed_out={} duration_ms={} output={}",
                run.exit_code, run.timed_out, run.duration_ms, run.output_summary
            ),
            run.workspace_fingerprint.clone(),
        )
    }

    pub fn record_verification_failure(
        &mut self,
        command: &str,
        detail: &str,
        fingerprint: &str,
    ) -> String {
        self.push(
            EvidenceKind::Verification,
            command,
            false,
            detail,
            fingerprint,
        )
    }

    pub fn record_criterion(
        &mut self,
        criterion_id: &str,
        passed: bool,
        detail: &str,
        fingerprint: &str,
    ) -> String {
        self.push(
            EvidenceKind::Criterion,
            criterion_id,
            passed,
            detail,
            fingerprint,
        )
    }

    pub fn record_critic(&mut self, verdict: &CriticVerdict, fingerprint: &str) -> String {
        let mut detail = String::new();
        if verdict.findings.is_empty() {
            detail.push_str("no findings");
        } else {
            detail.push_str(&verdict.findings.join("; "));
        }
        if !verdict.reopen_items.is_empty() {
            detail.push_str(&format!(" reopen={}", verdict.reopen_items.join(",")));
        }
        self.push(
            EvidenceKind::Critic,
            if verdict.passed { "critic_pass" } else { "critic_fail" },
            verdict.passed,
            detail,
            fingerprint,
        )
    }

    pub fn record_diff(&mut self, summary: &str, fingerprint: &str) -> String {
        self.push(EvidenceKind::Diff, "working-tree", true, summary, fingerprint)
    }

    /// Latest record of `kind` whose subject equals `subject`.
    pub fn latest(&self, kind: EvidenceKind, subject: &str) -> Option<&EvidenceRecord> {
        self.records
            .iter()
            .rev()
            .find(|r| r.kind == kind && r.subject == subject)
    }

    /// Latest passing record for a verification command at the exact
    /// current workspace fingerprint.
    fn green_for(&self, command: &str, fingerprint: &str, exit_code: i32) -> bool {
        debug_assert_eq!(exit_code, 0);
        self.latest(EvidenceKind::Verification, command)
            .map(|r| r.passed && r.workspace_fingerprint == fingerprint)
            .unwrap_or(false)
    }

    fn has_criterion(&self, id: &str, passed: bool, fingerprint: &str) -> bool {
        self.latest(EvidenceKind::Criterion, id)
            .map(|r| r.passed == passed && r.workspace_fingerprint == fingerprint)
            .unwrap_or(false)
    }

    fn critic_for(&self, fingerprint: &str) -> Option<&EvidenceRecord> {
        self.records
            .iter()
            .rev()
            .find(|r| r.kind == EvidenceKind::Critic && r.workspace_fingerprint == fingerprint)
    }
}

/// Result of actually executing verification against a contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyContractReport {
    pub passed: bool,
    pub fingerprint: String,
    pub evidence_ids: Vec<String>,
    pub blockers: Vec<String>,
    pub runs: Vec<VerificationRun>,
}

/// Evaluate all contract criteria mechanically and, for command criteria,
/// by requiring a green verification record at the current fingerprint.
/// Mechanical checks record fresh criterion evidence; command checks are
/// expected to have been recorded by `run_verify_commands` or a
/// `VerificationRun`. Returns the report; does not run shell commands.
pub fn verify_contract(
    workspace: &Path,
    contract: &TaskContract,
    evidence: &mut EvidenceLedger,
) -> VerifyContractReport {
    let fingerprint = workspace_fingerprint(workspace);
    let mut evidence_ids = Vec::new();
    let mut blockers = Vec::new();
    if let Err(e) = contract.validate() {
        blockers.push(format!("contract invalid: {e}"));
        return VerifyContractReport {
            passed: false,
            fingerprint,
            evidence_ids,
            blockers,
            runs: Vec::new(),
        };
    }
    for c in &contract.criteria {
        match &c.check {
            CriterionCheck::FileExists { .. }
            | CriterionCheck::FileContains { .. }
            | CriterionCheck::FileNotContains { .. } => {
                let (passed, detail) = evaluate_mechanical(workspace, &c.check);
                let id = evidence.record_criterion(&c.id, passed, &detail, &fingerprint);
                evidence_ids.push(id);
                if !passed {
                    blockers.push(format!("criterion {} failed: {detail}", c.id));
                }
            }
            CriterionCheck::VerifyCommand { command } => {
                let ok = evidence
                    .latest(EvidenceKind::Verification, command)
                    .map(|r| r.passed && r.workspace_fingerprint == fingerprint)
                    .unwrap_or(false);
                let id = evidence.record_criterion(
                    &c.id,
                    ok,
                    if ok {
                        "pinned verify command has green evidence for current state"
                    } else {
                        "no green verification evidence for current state"
                    },
                    &fingerprint,
                );
                if let Some(rec) = evidence.records.iter().rev().find(|r| {
                    r.kind == EvidenceKind::Verification
                        && r.subject == *command
                        && r.passed
                        && r.workspace_fingerprint == fingerprint
                }) {
                    evidence_ids.push(rec.id.clone());
                }
                evidence_ids.push(id);
                if !ok {
                    blockers.push(format!(
                        "criterion {} verification not green: `{}`",
                        c.id, command
                    ));
                }
            }
            CriterionCheck::CommandExit {
                command,
                expected_code,
            } => {
                let ok = if *expected_code == 0 {
                    evidence.green_for(command, &fingerprint, 0)
                } else {
                    evidence
                        .records
                        .iter()
                        .rev()
                        .find(|r| r.kind == EvidenceKind::Verification && r.subject == *command)
                        .map(|r| r.workspace_fingerprint == fingerprint && !r.passed)
                        .unwrap_or(false)
                };
                let id = evidence.record_criterion(
                    &c.id,
                    ok,
                    if ok {
                        "exit-code evidence present for current state"
                    } else {
                        "missing matching verification evidence for current state"
                    },
                    &fingerprint,
                );
                evidence_ids.push(id);
                if !ok {
                    blockers.push(format!(
                        "criterion {} exit-code evidence missing: `{}`",
                        c.id, command
                    ));
                }
            }
        }
    }
    VerifyContractReport {
        passed: blockers.is_empty(),
        fingerprint,
        evidence_ids,
        blockers,
        runs: Vec::new(),
    }
}

/// Run every distinct pinned verify command from the contract (and/or
/// discovered candidates) through sandbox tier 1, record evidence, then
/// evaluate criteria.
pub fn run_verify_contract(
    workspace: &Path,
    contract: &TaskContract,
    evidence: &mut EvidenceLedger,
    timeout_secs: u64,
) -> VerifyContractReport {
    let mut runs = Vec::new();
    let mut blockers = Vec::new();
    for c in &contract.criteria {
        let (command, expected_code) = match &c.check {
            CriterionCheck::VerifyCommand { command } => (command.as_str(), 0),
            CriterionCheck::CommandExit {
                command,
                expected_code,
            } => (command.as_str(), *expected_code),
            _ => continue,
        };
        if runs.iter().any(|r: &VerificationRun| r.command == command) {
            continue;
        }
        match run_verification(workspace, command, timeout_secs) {
            Ok(run) => {
                let actual_ok = if expected_code == 0 {
                    run.passed
                } else {
                    run.exit_code == Some(expected_code)
                };
                evidence.record_verification(&run);
                if !actual_ok {
                    blockers.push(format!(
                        "verification failed: `{command}` exit={:?} timed_out={}",
                        run.exit_code, run.timed_out
                    ));
                }
                runs.push(run);
            }
            Err(e) => {
                let fingerprint = workspace_fingerprint(workspace);
                evidence.record_verification_failure(command, &e, &fingerprint);
                blockers.push(format!("verification could not run: `{command}`: {e}"));
            }
        }
    }
    let mut report = verify_contract(workspace, contract, evidence);
    report.runs = runs;
    for b in blockers {
        if !report.blockers.contains(&b) {
            report.blockers.push(b);
        }
    }
    report.passed = report.blockers.is_empty();
    report
}

fn evaluate_mechanical(workspace: &Path, check: &CriterionCheck) -> (bool, String) {
    match check {
        CriterionCheck::FileExists { path } => match resolve_check_path(workspace, path) {
            Ok(full) => {
                if full.is_file() {
                    (true, format!("{path} exists"))
                } else {
                    (false, format!("{path} does not exist"))
                }
            }
            Err(e) => (false, e),
        },
        CriterionCheck::FileContains { path, needle } => {
            read_checked(workspace, path).map_or_else(
                |e| (false, e),
                |text| {
                    if text.contains(needle) {
                        (true, format!("{path} contains requested text"))
                    } else {
                        (false, format!("{path} does not contain requested text"))
                    }
                },
            )
        }
        CriterionCheck::FileNotContains { path, needle } => {
            read_checked(workspace, path).map_or_else(
                |e| (false, e),
                |text| {
                    if text.contains(needle) {
                        (false, format!("{path} still contains forbidden text"))
                    } else {
                        (true, format!("{path} does not contain forbidden text"))
                    }
                },
            )
        }
        _ => (false, "command criterion is verified by execution evidence".into()),
    }
}

fn resolve_check_path(workspace: &Path, rel: &str) -> Result<PathBuf, String> {
    crate::sandbox::resolve_inside(
        &std::fs::canonicalize(workspace).map_err(|e| e.to_string())?,
        rel,
    )
    .map_err(|e| e.to_string())
}

fn read_checked(workspace: &Path, rel: &str) -> Result<String, String> {
    let full = resolve_check_path(workspace, rel)?;
    let meta = std::fs::metadata(&full).map_err(|_| format!("{rel} does not exist"))?;
    if !meta.is_file() {
        return Err(format!("{rel} is not a regular file"));
    }
    if meta.len() > 8 * 1024 * 1024 {
        return Err(format!("{rel} exceeds 8 MiB check cap"));
    }
    std::fs::read_to_string(&full).map_err(|_| format!("{rel} is not valid UTF-8 text"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinishReport {
    pub allowed: bool,
    pub verification_green: bool,
    pub critic_passed: bool,
    pub criteria_met: bool,
    pub ledger_complete: bool,
    pub fingerprint: String,
    pub evidence_ids: Vec<String>,
    pub blockers: Vec<String>,
}

impl FinishReport {
    pub fn summary_line(&self) -> String {
        if self.allowed {
            format!(
                "finish gate: ALLOWED (evidence: {})",
                self.evidence_ids.join(", ")
            )
        } else {
            format!("finish gate: BLOCKED - {}", self.blockers.join(" | "))
        }
    }
}

/// The finish gate. Read-only over ledger/evidence; re-evaluates
/// mechanical criteria against the live workspace so stale evidence can
/// never authorize done.
pub fn check_finish(
    workspace: &Path,
    contract: &TaskContract,
    ledger: &TodoLedger,
    evidence: &EvidenceLedger,
) -> FinishReport {
    let fingerprint = workspace_fingerprint(workspace);
    let mut blockers = Vec::new();
    let mut evidence_ids: Vec<String> = Vec::new();
    if let Err(e) = contract.validate() {
        blockers.push(format!("contract invalid: {e}"));
    }
    let ledger_complete = !ledger.items.is_empty()
        && ledger.items.iter().all(|i| i.status == TodoStatus::Done)
        && ledger.validate().is_ok();
    if ledger.items.is_empty() {
        blockers.push("no todo ledger items: plan the work before finishing".into());
    } else if ledger.items.iter().any(|i| i.status != TodoStatus::Done) {
        blockers.push("todo ledger has unfinished items".into());
    }
    if let Err(e) = ledger.validate() {
        blockers.push(format!("ledger invalid: {e}"));
    }

    let mut criteria_met = !contract.criteria.is_empty();
    for c in &contract.criteria {
        let ok = match &c.check {
            CriterionCheck::FileExists { .. }
            | CriterionCheck::FileContains { .. }
            | CriterionCheck::FileNotContains { .. } => {
                let (passed, detail) = evaluate_mechanical(workspace, &c.check);
                if !passed {
                    blockers.push(format!("criterion {} failed: {detail}", c.id));
                }
                // Require recorded evidence matching the current
                // fingerprint in addition to live re-evaluation.
                let recorded = evidence.has_criterion(&c.id, passed, &fingerprint);
                if !recorded {
                    blockers.push(format!(
                        "criterion {} has no recorded evidence for current state",
                        c.id
                    ));
                }
                if let Some(rec) = evidence.latest(EvidenceKind::Criterion, &c.id) {
                    if rec.workspace_fingerprint == fingerprint {
                        evidence_ids.push(rec.id.clone());
                    }
                }
                passed && recorded
            }
            CriterionCheck::VerifyCommand { command } => {
                let rec = evidence.latest(EvidenceKind::Verification, command);
                let ok = rec
                    .map(|r| r.passed && r.workspace_fingerprint == fingerprint)
                    .unwrap_or(false);
                if !ok {
                    blockers.push(format!(
                        "criterion {} needs green verification for current state (`{}`)",
                        c.id, command
                    ));
                } else if let Some(r) = rec {
                    evidence_ids.push(r.id.clone());
                }
                let crit = evidence.has_criterion(&c.id, ok, &fingerprint);
                if ok && !crit {
                    // Command criterion evidence is recorded by verify_contract.
                    blockers.push(format!("criterion {} pass not recorded as evidence", c.id));
                }
                ok && crit
            }
            CriterionCheck::CommandExit {
                command,
                expected_code,
            } => {
                let rec = evidence
                    .records
                    .iter()
                    .rev()
                    .find(|r| r.kind == EvidenceKind::Verification && r.subject == *command);
                let ok = rec
                    .map(|r| {
                        r.workspace_fingerprint == fingerprint
                            && if *expected_code == 0 {
                                r.passed
                            } else {
                                !r.passed
                            }
                    })
                    .unwrap_or(false);
                if !ok {
                    blockers.push(format!(
                        "criterion {} needs exit-code evidence for current state (`{}`)",
                        c.id, command
                    ));
                } else if let Some(r) = rec {
                    evidence_ids.push(r.id.clone());
                }
                let crit = evidence.has_criterion(&c.id, ok, &fingerprint);
                if ok && !crit {
                    blockers.push(format!("criterion {} pass not recorded as evidence", c.id));
                }
                ok && crit
            }
        };
        criteria_met &= ok;
    }

    // Green verification evidence for the current state.
    let verification_green = evidence
        .records
        .iter()
        .rev()
        .find(|r| {
            r.kind == EvidenceKind::Verification
                && r.workspace_fingerprint == fingerprint
                && (r.subject == "verification_green"
                    || r.subject == "criteria-check"
                    || contract.criteria.iter().any(|c| match &c.check {
                        CriterionCheck::VerifyCommand { command } => command == &r.subject,
                        CriterionCheck::CommandExit { command, .. } => command == &r.subject,
                        _ => false,
                    }))
        })
        .map(|r| {
            // Must be the latest relevant record and passed; a later
            // failure for any command in this fingerprint blocks.
            r.passed
        })
        .unwrap_or(false)
        && !evidence.records.iter().any(|r| {
            r.kind == EvidenceKind::Verification
                && r.workspace_fingerprint == fingerprint
                && !r.passed
                && (r.subject == "verification_green"
                    || r.subject == "criteria-check"
                    || contract.criteria.iter().any(|c| match &c.check {
                        CriterionCheck::VerifyCommand { command } => command == &r.subject,
                        CriterionCheck::CommandExit { command, .. } => command == &r.subject,
                        _ => false,
                    }))
        });
    if contract.evidence_required.iter().any(|e| e == "verification_green") {
        if !verification_green {
            blockers.push(
                "green verification evidence for current state is missing".into(),
            );
        }
    } else if !criteria_met {
        blockers.push("acceptance criteria not met".into());
    }

    // Critic pass evidence for the current state.
    let critic_record = evidence.critic_for(&fingerprint);
    let critic_passed = critic_record.map(|r| r.passed).unwrap_or(false);
    if let Some(rec) = critic_record {
        if rec.passed {
            evidence_ids.push(rec.id.clone());
        }
    }
    if contract.evidence_required.iter().any(|e| e == "critic_pass") && !critic_passed {
        blockers.push("critic pass evidence for current state is missing".into());
    }
    // Reject unknown evidence requirements explicitly.
    for req in &contract.evidence_required {
        if !matches!(req.as_str(), "verification_green" | "critic_pass") {
            let found = evidence
                .records
                .iter()
                .any(|r| r.kind.as_str() == req && r.passed && r.workspace_fingerprint == fingerprint);
            if !found {
                blockers.push(format!("required evidence `{req}` is missing for current state"));
            }
        }
    }
    evidence_ids.sort();
    evidence_ids.dedup();
    FinishReport {
        allowed: blockers.is_empty(),
        verification_green,
        critic_passed,
        criteria_met,
        ledger_complete,
        fingerprint,
        evidence_ids,
        blockers,
    }
}

/// Convenience end-to-end helper: run pinned verify commands, evaluate
/// mechanical criteria, record a deterministic critic verdict, and return
/// the finish report. The caller still supplies the ledger (or it fails
/// closed).
pub fn verify_and_gate(
    workspace: &Path,
    contract: &TaskContract,
    ledger: &TodoLedger,
    evidence: &mut EvidenceLedger,
    critic: Option<&CriticVerdict>,
    timeout_secs: u64,
) -> FinishReport {
    let report = run_verify_contract(workspace, contract, evidence, timeout_secs);
    let fingerprint = workspace_fingerprint(workspace);
    if let Some(verdict) = critic {
        evidence.record_critic(verdict, &fingerprint);
    }
    if report.passed && critic.map(|c| c.passed).unwrap_or(false) {
        // Synthesize a verification_green record binding the aggregate
        // result to this exact state for contracts with only file
        // criteria.
        let has_cmd = contract.criteria.iter().any(|c| {
            matches!(
                c.check,
                CriterionCheck::VerifyCommand { .. } | CriterionCheck::CommandExit { .. }
            )
        });
        if !has_cmd {
            let run = VerificationRun {
                command: "criteria-check".to_string(),
                passed: true,
                exit_code: Some(0),
                timed_out: false,
                duration_ms: 0,
                output_summary: "all mechanical contract criteria passed".to_string(),
                workspace_fingerprint: fingerprint,
            };
            evidence.record_verification(&run);
        }
    } else if !report.passed {
        // Ensure an explicit failing record exists if a command run failed.
        let fingerprint_now = workspace_fingerprint(workspace);
        if !evidence.records.iter().any(|r| {
            r.kind == EvidenceKind::Verification
                && r.workspace_fingerprint == fingerprint_now
                && !r.passed
        }) {
            evidence.record_verification_failure(
                "contract",
                &report.blockers.join("; "),
                &fingerprint_now,
            );
        }
    }
    check_finish(workspace, contract, ledger, evidence)
}

/// Cache of failed verification runs keyed by (command, workspace
/// fingerprint). A cached failure is only reused while the workspace is
/// byte-identical to when it failed.
#[derive(Debug, Default)]
pub struct FailureCache {
    failed: BTreeMap<(String, String), VerificationRun>,
    hits: usize,
}

impl FailureCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn hits(&self) -> usize {
        self.hits
    }

    pub fn run(
        &mut self,
        workspace: &Path,
        command: &str,
        timeout_secs: u64,
    ) -> Result<VerificationRun, String> {
        let fp = workspace_fingerprint(workspace);
        if let Some(cached) = self.failed.get(&(command.to_string(), fp.clone())) {
            self.hits += 1;
            let mut hit = cached.clone();
            hit.duration_ms = 0;
            hit.output_summary = format!(
                "cached failure (workspace unchanged since {} ms): {}",
                cached.duration_ms, cached.output_summary
            );
            return Ok(hit);
        }
        let run = run_verification(workspace, command, timeout_secs)?;
        if !run.passed {
            self.failed
                .insert((command.to_string(), run.workspace_fingerprint.clone()), run.clone());
        }
        Ok(run)
    }

    pub fn clear(&mut self) {
        self.failed.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{draft_contract, DraftContext};
    use crate::planner::{deterministic_critic, TodoItem, TodoLedger};

    fn tmp(name: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("ab-verify-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn discovery_finds_cargo_npm_make_pyproject_and_ci() {
        let ws = tmp("discover");
        std::fs::write(ws.join("Cargo.toml"), "[package]\nname=\"x\"\n").unwrap();
        std::fs::write(
            ws.join("package.json"),
            r#"{"scripts":{"test":"node test.js","lint":"eslint .","build":"tsc","other":"echo x"}}"#,
        )
        .unwrap();
        std::fs::write(
            ws.join("Makefile"),
            "test:\n\techo test\ncheck: test\n\tcargo check\n# test: nope\nall:\n\techo all\n",
        )
        .unwrap();
        std::fs::write(ws.join("pyproject.toml"), "[tool.pytest.ini_options]\n").unwrap();
        let ci = ws.join(".github").join("workflows");
        std::fs::create_dir_all(&ci).unwrap();
        std::fs::write(
            ci.join("ci.yml"),
            "jobs:\n  test:\n    steps:\n      - run: cargo test --all\n      - run: evil-payload > /etc/passwd\n",
        )
        .unwrap();
        let found = discover(&ws);
        let cmds: Vec<&str> = found.iter().map(|c| c.command.as_str()).collect();
        assert!(cmds.contains(&"cargo test --quiet"), "{cmds:?}");
        assert!(cmds.contains(&"npm test --silent"), "{cmds:?}");
        assert!(cmds.contains(&"npm run lint --silent"), "{cmds:?}");
        assert!(cmds.contains(&"npm run build --silent"), "{cmds:?}");
        assert!(cmds.contains(&"make test"), "{cmds:?}");
        assert!(cmds.contains(&"make check"), "{cmds:?}");
        assert!(cmds.contains(&"python3 -m pytest -q"), "{cmds:?}");
        assert!(cmds.contains(&"cargo test --all"), "{cmds:?}");
        assert!(
            !cmds.iter().any(|c| c.contains("evil-payload")),
            "arbitrary CI step imported: {cmds:?}"
        );
        // Sources recorded and deterministic duplicate removal.
        assert_eq!(found.iter().filter(|c| c.command == "cargo test --quiet").count(), 1);
        assert!(found
            .iter()
            .any(|c| c.command == "cargo test --all" && c.source.ends_with("ci.yml")));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn verify_and_finish_gate_requires_all_three_evidence_kinds() {
        let ws = tmp("gate");
        std::fs::write(ws.join("a.txt"), "hello world\n").unwrap();
        let contract = draft_contract(
            "edit a.txt: old => world",
            &DraftContext {
                verify_command: Some("grep -q world a.txt".into()),
                constraints: Default::default(),
            },
        )
        .unwrap();
        let mut ledger = TodoLedger::new();
        ledger.add(TodoItem::new("t1", "edit a.txt")).unwrap();
        // 1) Ledger unfinished + no verification/critic: blocked.
        let mut evidence = EvidenceLedger::new();
        let report = check_finish(&ws, &contract, &ledger, &evidence);
        assert!(!report.allowed);
        assert!(!report.ledger_complete);
        assert!(report.blockers.iter().any(|b| b.contains("ledger")));

        ledger.start("t1").unwrap();
        ledger.complete("t1", "ev:edit:a.txt").unwrap();
        // 2) Ledger done but no verification/critic: blocked.
        let report = check_finish(&ws, &contract, &ledger, &evidence);
        assert!(!report.allowed);
        assert!(!report.verification_green);
        assert!(!report.critic_passed);

        // 3) Run real verification inside sandbox tier 1.
        if tier1_available() {
            let report = run_verify_contract(&ws, &contract, &mut evidence, 10);
            assert!(report.passed, "{:?}", report.blockers);
            // 4) Critic still missing: blocked.
            let gate = check_finish(&ws, &contract, &ledger, &evidence);
            assert!(!gate.allowed, "{}", gate.summary_line());
            assert!(gate.verification_green);
            assert!(!gate.critic_passed);
            assert!(gate.blockers.iter().any(|b| b.contains("critic")));

            // 5) Failing critic recorded: still blocked.
            let bad_critic = CriticVerdict::fail(vec!["critic found gap".into()], vec!["t1".into()]);
            let fp = workspace_fingerprint(&ws);
            evidence.record_critic(&bad_critic, &fp);
            let gate = check_finish(&ws, &contract, &ledger, &evidence);
            assert!(!gate.allowed);

            // 6) Passing critic recorded: allowed with evidence ids.
            let good = deterministic_critic(
                &contract,
                &ledger,
                &["criterion:c1=pass".into(), "criterion:c2=pass".into()],
                &["a.txt".into()],
            );
            assert!(good.passed, "{:?}", good.findings);
            evidence.record_critic(&good, &fp);
            let gate = check_finish(&ws, &contract, &ledger, &evidence);
            assert!(gate.allowed, "{}", gate.summary_line());
            assert!(gate.criteria_met && gate.verification_green && gate.critic_passed);
            assert!(!gate.evidence_ids.is_empty());

            // 7) Mutating workspace after green verification invalidates
            //    both verification and critic evidence (stale gate).
            std::fs::write(ws.join("a.txt"), "broken\n").unwrap();
            let gate = check_finish(&ws, &contract, &ledger, &evidence);
            assert!(!gate.allowed, "stale evidence authorized done: {}", gate.summary_line());
            assert!(!gate.verification_green);
            assert!(!gate.critic_passed);
            assert!(!gate.criteria_met);
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn failing_verification_blocks_finish_and_records_output_redacted() {
        let ws = tmp("fail");
        std::fs::write(ws.join("a.txt"), "nope\n").unwrap();
        let contract = draft_contract(
            "edit a.txt: hello => world",
            &DraftContext {
                verify_command: Some("grep -q shipped a.txt".into()),
                constraints: Default::default(),
            },
        )
        .unwrap();
        let mut ledger = TodoLedger::new();
        ledger.add(TodoItem::new("t1", "work")).unwrap();
        ledger.start("t1").unwrap();
        ledger.complete("t1", "ev:x").unwrap();
        let mut evidence = EvidenceLedger::new();
        if tier1_available() {
            let report = run_verify_contract(&ws, &contract, &mut evidence, 10);
            assert!(!report.passed);
            assert!(report
                .blockers
                .iter()
                .any(|b| b.contains("verification failed")));
            let gate = check_finish(&ws, &contract, &ledger, &evidence);
            assert!(!gate.allowed);
            assert!(!gate.verification_green);
            // Even adding a passing critic cannot bypass red verification.
            let fp = workspace_fingerprint(&ws);
            evidence.record_critic(&CriticVerdict::pass(vec![]), &fp);
            let gate2 = check_finish(&ws, &contract, &ledger, &evidence);
            assert!(!gate2.allowed);
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn failure_cache_reuses_only_unchanged_state() {
        let ws = tmp("cache");
        std::fs::write(ws.join("a.txt"), "one\n").unwrap();
        if !tier1_available() {
            return;
        }
        let mut cache = FailureCache::new();
        let r1 = cache
            .run(&ws, "grep -q missing a.txt", 10)
            .expect("first run");
        assert!(!r1.passed);
        assert_eq!(cache.hits(), 0);
        let r2 = cache
            .run(&ws, "grep -q missing a.txt", 10)
            .expect("cached run");
        assert!(!r2.passed);
        assert_eq!(cache.hits(), 1);
        assert!(r2.output_summary.contains("cached failure"));
        // Change the workspace: cache must not reuse stale failure.
        std::fs::write(ws.join("a.txt"), "missing now\n").unwrap();
        let r3 = cache
            .run(&ws, "grep -q missing a.txt", 10)
            .expect("fresh run");
        assert!(r3.passed);
        assert_eq!(cache.hits(), 1);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn evidence_round_trips_redaction_and_audit() {
        let ws = tmp("redact");
        std::fs::write(ws.join("a.txt"), "x\n").unwrap();
        let audit_path = ws.join(".autobuild").join("audit.jsonl");
        let audit = AuditLog::new(Some(audit_path.clone()));
        let mut evidence = EvidenceLedger::new().with_audit(audit);
        let fp = workspace_fingerprint(&ws);
        let run = VerificationRun {
            command: "test".into(),
            passed: false,
            exit_code: Some(1),
            timed_out: false,
            duration_ms: 5,
            output_summary: "leaked key AKIAABCDEFGHIJKLMNOP in output".into(),
            workspace_fingerprint: fp,
        };
        let id = evidence.record_verification(&run);
        assert!(id.starts_with("ev:verification:"));
        let rec = evidence.get(&id).unwrap();
        assert!(!rec.detail.contains("AKIAABCDEFGHIJKLMNOP"), "{}", rec.detail);
        let json = rec.to_json().to_string_compact();
        assert!(!json.contains("AKIAABCDEFGHIJKLMNOP"));
        assert!(json.contains("fnv") || json.contains("[REDACTED"), "{json}");
        let audit_text = std::fs::read_to_string(&audit_path).unwrap();
        assert!(audit_text.contains("evidence_fail"));
        assert!(!audit_text.contains("AKIAABCDEFGHIJKLMNOP"));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn verify_and_gate_helper_handles_file_only_contract() {
        let ws = tmp("helper");
        std::fs::write(ws.join("notes.txt"), "done\n").unwrap();
        let contract = draft_contract(
            "write notes.txt: done",
            &DraftContext {
                verify_command: None,
                constraints: Default::default(),
            },
        )
        .unwrap();
        // Contract only has FileContains criterion.
        assert!(contract
            .criteria
            .iter()
            .all(|c| !matches!(c.check, CriterionCheck::VerifyCommand { .. })));
        let mut ledger = TodoLedger::new();
        ledger.add(TodoItem::new("t1", "write notes.txt")).unwrap();
        ledger.start("t1").unwrap();
        ledger.complete("t1", "ev:write").unwrap();
        let critic = deterministic_critic(
            &contract,
            &ledger,
            &["criterion:c1=pass".into()],
            &["notes.txt".into()],
        );
        assert!(critic.passed);
        let mut evidence = EvidenceLedger::new();
        let report = verify_and_gate(&ws, &contract, &ledger, &mut evidence, Some(&critic), 5);
        assert!(report.allowed, "{}", report.summary_line());
        // Missing critic fails closed.
        let mut evidence2 = EvidenceLedger::new();
        let report2 = verify_and_gate(&ws, &contract, &ledger, &mut evidence2, None, 5);
        assert!(!report2.allowed);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn criterion_paths_cannot_escape_workspace() {
        let ws = tmp("escape");
        let outside = tmp("outside");
        std::fs::write(outside.join("secret.txt"), "shipped\n").unwrap();
        let contract = TaskContract::new(
            "read outside",
            vec![AcceptanceCriterion::new(
                "c1",
                "outside file",
                CriterionCheck::FileContains {
                    path: format!("../{}/secret.txt", outside.file_name().unwrap().to_string_lossy()),
                    needle: "shipped".into(),
                },
            )],
        );
        // Contract validation rejects invalid relative path.
        assert!(contract.validate().is_err());
        let eval = evaluate_mechanical(
            &ws,
            &CriterionCheck::FileContains {
                path: format!("../{}/secret.txt", outside.file_name().unwrap().to_string_lossy()),
                needle: "shipped".into(),
            },
        );
        assert!(!eval.0, "{eval:?}");
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&outside);
    }
}
