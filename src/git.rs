//! First-class git workflow for the autonomous agent: status, diff,
//! log, branch, worktree create/clean, argv-safe commit, push, and PR
//! creation through `gh`.
//!
//! Every command is invoked as an argv vector (never a shell string),
//! validates user-controlled branch/path inputs, bounds captured
//! output, redacts secrets in errors, and never prompts interactively.
//! Worktrees are the substrate for isolated branch work, backtracking,
//! and the self-improvement evaluation loop.

use crate::vault;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

pub const DEFAULT_AUTHOR_NAME: &str = "Autobuild";
pub const DEFAULT_AUTHOR_EMAIL: &str = "autobuild@localhost";
const MAX_OUTPUT_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitError {
    Io(String),
    Command {
        args: Vec<String>,
        status: Option<i32>,
        stderr: String,
    },
    Invalid(String),
    NotRepo(PathBuf),
}

impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GitError::Io(m) => write!(f, "git io error: {}", vault::redact(m)),
            GitError::Command {
                args,
                status,
                stderr,
            } => write!(
                f,
                "git {} failed (exit {:?}): {}",
                args.join(" "),
                status,
                vault::redact(stderr.trim())
            ),
            GitError::Invalid(m) => write!(f, "invalid git input: {m}"),
            GitError::NotRepo(p) => {
                write!(f, "not a git repository: {}", p.display())
            }
        }
    }
}

impl std::error::Error for GitError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitOutput {
    pub stdout: String,
    pub stderr: String,
    pub status: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitInfo {
    pub hash: String,
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitOptions {
    pub message: String,
    pub author_name: String,
    pub author_email: String,
    pub stage_all: bool,
}

impl CommitOptions {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            author_name: DEFAULT_AUTHOR_NAME.to_string(),
            author_email: DEFAULT_AUTHOR_EMAIL.to_string(),
            stage_all: false,
        }
    }

    pub fn author(mut self, name: impl Into<String>, email: impl Into<String>) -> Self {
        self.author_name = name.into();
        self.author_email = email.into();
        self
    }

    pub fn stage_all(mut self, yes: bool) -> Self {
        self.stage_all = yes;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrRequest {
    pub title: String,
    pub body: String,
    pub base: Option<String>,
    pub head: Option<String>,
    pub draft: bool,
}

impl PrRequest {
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            base: None,
            head: None,
            draft: false,
        }
    }

    pub fn base(mut self, base: impl Into<String>) -> Self {
        self.base = Some(base.into());
        self
    }

    pub fn head(mut self, head: impl Into<String>) -> Self {
        self.head = Some(head.into());
        self
    }

    pub fn draft(mut self, draft: bool) -> Self {
        self.draft = draft;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrResult {
    pub url: String,
    pub argv: Vec<String>,
}

fn bound_text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_end_matches(['\r', '\n']);
    if text.len() <= MAX_OUTPUT_BYTES {
        return text.to_string();
    }
    let mut cut = MAX_OUTPUT_BYTES;
    while cut > 0 && !text.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}\n[... truncated ...]", &text[..cut])
}

fn validate_branch(branch: &str) -> Result<(), GitError> {
    if branch.is_empty()
        || branch.starts_with('-')
        || branch.contains("..")
        || branch.contains("@{")
        || branch.chars().any(|c| c.is_whitespace() || c.is_control())
        || branch.ends_with('/')
        || branch.ends_with(".lock")
    {
        return Err(GitError::Invalid(format!(
            "unsafe or malformed branch name: {branch:?}"
        )));
    }
    let out = Command::new("git")
        .args(["check-ref-format", "--branch", branch])
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| GitError::Io(e.to_string()))?;
    if !out.status.success() {
        return Err(GitError::Invalid(format!(
            "git rejects branch name: {branch:?}"
        )));
    }
    Ok(())
}

fn validate_rel_path(path: &str) -> Result<String, GitError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(GitError::Invalid("empty path".into()));
    }
    let p = Path::new(trimmed);
    if p.is_absolute() {
        return Err(GitError::Invalid(format!(
            "path must be workspace-relative: {path}"
        )));
    }
    for comp in p.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            _ => {
                return Err(GitError::Invalid(format!(
                    "path escapes workspace: {path}"
                )))
            }
        }
    }
    if trimmed.contains('\n') || trimmed.contains('\0') {
        return Err(GitError::Invalid("path contains control characters".into()));
    }
    Ok(trimmed.to_string())
}

fn run_git(workspace: &Path, args: &[&str]) -> Result<GitOutput, GitError> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(workspace)
        .args(args)
        .env("LC_ALL", "C")
        .env("GIT_PAGER", "cat")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null());
    vault::scrub_command_env(&mut cmd);
    let out = cmd.output().map_err(|e| GitError::Io(e.to_string()))?;
    let stdout = bound_text(&out.stdout);
    let stderr = bound_text(&out.stderr);
    let status = out.status.code();
    if !out.status.success() {
        return Err(GitError::Command {
            args: args.iter().map(|s| vault::redact(s)).collect(),
            status,
            stderr,
        });
    }
    Ok(GitOutput {
        stdout,
        stderr,
        status: status.unwrap_or(0),
    })
}

/// Initialize a repository with a deterministic initial branch.
pub fn init_repo(workspace: &Path, initial_branch: &str) -> Result<(), GitError> {
    validate_branch(initial_branch)?;
    std::fs::create_dir_all(workspace).map_err(|e| GitError::Io(e.to_string()))?;
    let out = Command::new("git")
        .args(["init", "--quiet", "--initial-branch", initial_branch])
        .arg(workspace)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| GitError::Io(e.to_string()))?;
    if !out.status.success() {
        return Err(GitError::Command {
            args: vec!["init".into()],
            status: out.status.code(),
            stderr: bound_text(&out.stderr),
        });
    }
    Ok(())
}

pub fn is_repo(workspace: &Path) -> bool {
    run_git(workspace, &["rev-parse", "--is-inside-work-tree"])
        .map(|o| o.stdout.trim() == "true")
        .unwrap_or(false)
}

pub fn status(workspace: &Path) -> Result<String, GitError> {
    if !is_repo(workspace) {
        return Err(GitError::NotRepo(workspace.to_path_buf()));
    }
    Ok(run_git(workspace, &["status", "--short", "--branch"])?.stdout)
}

pub fn diff(workspace: &Path) -> Result<String, GitError> {
    if !is_repo(workspace) {
        return Err(GitError::NotRepo(workspace.to_path_buf()));
    }
    Ok(run_git(workspace, &["diff", "--no-color", "--no-ext-diff"])?.stdout)
}

pub fn diff_staged(workspace: &Path) -> Result<String, GitError> {
    if !is_repo(workspace) {
        return Err(GitError::NotRepo(workspace.to_path_buf()));
    }
    Ok(run_git(
        workspace,
        &["diff", "--cached", "--no-color", "--no-ext-diff"],
    )?
    .stdout)
}

pub fn current_branch(workspace: &Path) -> Result<String, GitError> {
    if !is_repo(workspace) {
        return Err(GitError::NotRepo(workspace.to_path_buf()));
    }
    Ok(run_git(workspace, &["rev-parse", "--abbrev-ref", "HEAD"])?.stdout)
}

pub fn log(workspace: &Path, limit: usize) -> Result<Vec<CommitInfo>, GitError> {
    if !is_repo(workspace) {
        return Err(GitError::NotRepo(workspace.to_path_buf()));
    }
    let max = limit.clamp(1, 200);
    let n = format!("-{max}");
    let out = run_git(
        workspace,
        &[
            "log",
            "--no-color",
            "--format=%H%x1f%s",
            n.as_str(),
        ],
    )?;
    let mut commits = Vec::new();
    for line in out.stdout.lines() {
        if let Some((hash, subject)) = line.split_once('\x1f') {
            commits.push(CommitInfo {
                hash: hash.to_string(),
                subject: vault::redact(subject),
            });
        }
    }
    Ok(commits)
}

pub fn branches(workspace: &Path) -> Result<Vec<String>, GitError> {
    if !is_repo(workspace) {
        return Err(GitError::NotRepo(workspace.to_path_buf()));
    }
    let out = run_git(
        workspace,
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
    )?;
    Ok(out
        .stdout
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect())
}

pub fn create_branch(workspace: &Path, branch: &str, checkout: bool) -> Result<(), GitError> {
    if !is_repo(workspace) {
        return Err(GitError::NotRepo(workspace.to_path_buf()));
    }
    validate_branch(branch)?;
    if branches(workspace)?.iter().any(|b| b == branch) {
        return Err(GitError::Invalid(format!("branch already exists: {branch}")));
    }
    if checkout {
        run_git(workspace, &["switch", "-c", branch, "--quiet"])?;
    } else {
        run_git(workspace, &["branch", branch])?;
    }
    Ok(())
}

/// Create a linked worktree at `path`. When `create_branch` is true a
/// new branch is created at HEAD (`git worktree add -b`), otherwise an
/// existing branch is checked out. `path` may be absolute or relative
/// to the repository root; `..` traversal and paths equal to the root
/// are rejected.
pub fn add_worktree(
    workspace: &Path,
    path: &Path,
    branch: &str,
    create_branch: bool,
) -> Result<PathBuf, GitError> {
    if !is_repo(workspace) {
        return Err(GitError::NotRepo(workspace.to_path_buf()));
    }
    validate_branch(branch)?;
    let root = std::fs::canonicalize(workspace).map_err(|e| GitError::Io(e.to_string()))?;
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    for comp in candidate.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(GitError::Invalid(format!(
                "worktree path escapes: {}",
                path.display()
            )));
        }
    }
    if candidate == root {
        return Err(GitError::Invalid(
            "worktree path cannot be the main repository root".into(),
        ));
    }
    if candidate.exists() {
        return Err(GitError::Invalid(format!(
            "worktree path already exists: {}",
            candidate.display()
        )));
    }
    if let Some(parent) = candidate.parent() {
        std::fs::create_dir_all(parent).map_err(|e| GitError::Io(e.to_string()))?;
    }
    let branch_arg = format!("refs/heads/{branch}");
    let path_str = candidate.to_string_lossy().into_owned();
    let mut args: Vec<&str> = vec!["worktree", "add", "--quiet"];
    if create_branch {
        args.extend(["-b", branch]);
        args.push(&path_str);
    } else {
        args.push(&path_str);
        args.push(&branch_arg);
    }
    run_git(workspace, &args)?;
    std::fs::canonicalize(&candidate).map_err(|e| GitError::Io(e.to_string()))
}

/// Remove a linked worktree (force discards uncommitted work only when
/// `force` is true), then prune stale worktree metadata.
pub fn remove_worktree(workspace: &Path, path: &Path, force: bool) -> Result<(), GitError> {
    if !is_repo(workspace) {
        return Err(GitError::NotRepo(workspace.to_path_buf()));
    }
    let root = std::fs::canonicalize(workspace).map_err(|e| GitError::Io(e.to_string()))?;
    let target = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    if target == root {
        return Err(GitError::Invalid(
            "refusing to remove the main repository".into(),
        ));
    }
    let target_str = target.to_string_lossy().into_owned();
    let mut args: Vec<&str> = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(&target_str);
    run_git(workspace, &args)?;
    run_git(workspace, &["worktree", "prune"])?;
    Ok(())
}

pub fn list_worktrees(workspace: &Path) -> Result<Vec<String>, GitError> {
    if !is_repo(workspace) {
        return Err(GitError::NotRepo(workspace.to_path_buf()));
    }
    let out = run_git(workspace, &["worktree", "list", "--porcelain"])?;
    Ok(out
        .stdout
        .lines()
        .filter_map(|l| l.strip_prefix("worktree "))
        .map(str::to_string)
        .collect())
}

/// Stage paths and commit them. Refuses empty commit messages, paths
/// escaping the repository, and a clean index (nothing to commit).
pub fn commit(
    workspace: &Path,
    paths: &[String],
    opts: &CommitOptions,
) -> Result<CommitInfo, GitError> {
    if !is_repo(workspace) {
        return Err(GitError::NotRepo(workspace.to_path_buf()));
    }
    let message = opts.message.trim();
    if message.is_empty() {
        return Err(GitError::Invalid("commit message is empty".into()));
    }
    if message.contains('\0') {
        return Err(GitError::Invalid("commit message contains NUL".into()));
    }
    if opts.stage_all {
        run_git(workspace, &["add", "-A"])?;
    } else {
        if paths.is_empty() {
            return Err(GitError::Invalid(
                "no paths given to commit (pass paths or stage_all)".into(),
            ));
        }
        let mut rels = Vec::new();
        for p in paths {
            rels.push(validate_rel_path(p)?);
        }
        let mut args: Vec<&str> = vec!["add", "--"];
        for r in &rels {
            args.push(r.as_str());
        }
        run_git(workspace, &args)?;
    }
    let staged = run_git(workspace, &["diff", "--cached", "--quiet"]);
    if staged.is_ok() {
        return Err(GitError::Invalid("nothing staged to commit".into()));
    }
    let name_cfg = format!("user.name={}", opts.author_name);
    let email_cfg = format!("user.email={}", opts.author_email);
    run_git(
        workspace,
        &[
            "-c",
            &name_cfg,
            "-c",
            &email_cfg,
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            message,
        ],
    )?;
    let hash = run_git(workspace, &["rev-parse", "HEAD"])?.stdout;
    Ok(CommitInfo {
        hash: hash.trim().to_string(),
        subject: message.lines().next().unwrap_or("").to_string(),
    })
}

pub fn push(
    workspace: &Path,
    remote: &str,
    branch: &str,
    set_upstream: bool,
) -> Result<GitOutput, GitError> {
    if !is_repo(workspace) {
        return Err(GitError::NotRepo(workspace.to_path_buf()));
    }
    validate_branch(branch)?;
    if remote.is_empty()
        || remote.starts_with('-')
        || remote.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(GitError::Invalid(format!("unsafe remote name: {remote:?}")));
    }
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
    let mut args: Vec<&str> = vec!["push"];
    if set_upstream {
        args.push("-u");
    }
    args.push(remote);
    args.push(&refspec);
    run_git(workspace, &args)
}

/// Create a pull request via the GitHub CLI (`gh`). Uses argv only,
/// stdin closed, and returns the URL printed by `gh`. Errors are
/// redacted and bounded.
pub fn create_pr(workspace: &Path, req: &PrRequest, gh_bin: &str) -> Result<PrResult, GitError> {
    let title = req.title.trim();
    if title.is_empty() {
        return Err(GitError::Invalid("PR title is empty".into()));
    }
    if title.contains('\n') || title.contains('\r') {
        return Err(GitError::Invalid("PR title must be one line".into()));
    }
    if req.body.contains('\0') {
        return Err(GitError::Invalid("PR body contains NUL".into()));
    }
    if let Some(base) = &req.base {
        validate_branch(base)?;
    }
    if let Some(head) = &req.head {
        validate_branch(head)?;
    }
    let mut argv: Vec<String> = vec![
        "pr".into(),
        "create".into(),
        "--title".into(),
        title.to_string(),
        "--body".into(),
        req.body.clone(),
    ];
    if let Some(base) = &req.base {
        argv.push("--base".into());
        argv.push(base.clone());
    }
    if let Some(head) = &req.head {
        argv.push("--head".into());
        argv.push(head.clone());
    }
    if req.draft {
        argv.push("--draft".into());
    }
    let mut cmd = Command::new(gh_bin);
    cmd.args(&argv)
        .current_dir(workspace)
        .stdin(std::process::Stdio::null())
        .env("GH_PROMPT_DISABLED", "1")
        .env("LC_ALL", "C");
    vault::scrub_command_env(&mut cmd);
    let out = cmd.output().map_err(|e| {
        GitError::Io(format!("failed to launch {gh_bin}: {}", vault::redact(&e.to_string())))
    })?;
    if !out.status.success() {
        return Err(GitError::Command {
            args: std::iter::once("gh".to_string())
                .chain(argv.iter().map(|a| vault::redact(a)))
                .collect(),
            status: out.status.code(),
            stderr: bound_text(&out.stderr),
        });
    }
    let stdout = bound_text(&out.stdout);
    let url = stdout
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| l.starts_with("http://") || l.starts_with("https://"))
        .unwrap_or(stdout.trim())
        .to_string();
    Ok(PrResult { url, argv })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("ab-git-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn repo_with_commit(name: &str) -> PathBuf {
        let ws = tmp(name);
        init_repo(&ws, "main").unwrap();
        std::fs::write(ws.join("README.md"), "# demo\n").unwrap();
        let info = commit(
            &ws,
            &["README.md".to_string()],
            &CommitOptions::new("initial commit"),
        )
        .unwrap();
        assert_eq!(info.hash.len(), 40);
        assert_eq!(info.subject, "initial commit");
        ws
    }

    #[test]
    fn status_diff_log_branch_round_trip() {
        let ws = repo_with_commit("basic");
        assert!(is_repo(&ws));
        assert_eq!(current_branch(&ws).unwrap(), "main");
        std::fs::write(ws.join("README.md"), "# demo\nchanged\n").unwrap();
        let st = status(&ws).unwrap();
        assert!(st.contains("M README.md"), "{st}");
        let d = diff(&ws).unwrap();
        assert!(d.contains("+changed"), "{d}");
        assert_eq!(branches(&ws).unwrap(), vec!["main"]);
        create_branch(&ws, "feature/one", true).unwrap();
        assert_eq!(current_branch(&ws).unwrap(), "feature/one");
        assert!(create_branch(&ws, "feature/one", false).is_err());
        // Invalid branch names and option-like names are rejected.
        for bad in ["", "-x", "a..b", "bad name", "x.lock"] {
            assert!(create_branch(&ws, bad, false).is_err(), "accepted {bad:?}");
        }
        // Commit staged change and read log.
        let info = commit(
            &ws,
            &["README.md".to_string()],
            &CommitOptions::new("second commit").author("Tester", "t@example.invalid"),
        )
        .unwrap();
        assert_eq!(info.subject, "second commit");
        let log = log(&ws, 10).unwrap();
        assert_eq!(log.len(), 2, "{log:?}");
        assert_eq!(log[0].subject, "second commit");
        assert_eq!(log[1].subject, "initial commit");
        // Nothing staged -> error.
        assert!(commit(
            &ws,
            &["README.md".to_string()],
            &CommitOptions::new("empty")
        )
        .is_err());
        // Path escape refused.
        assert!(commit(
            &ws,
            &["../outside".to_string()],
            &CommitOptions::new("escape")
        )
        .is_err());
        // Secret in error path redacted.
        let err = commit(&ws, &["README.md".to_string()], &CommitOptions::new("  ")).unwrap_err();
        assert!(err.to_string().contains("empty"));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn git_worktree_dogfood_branch_edit_verify_commit_pr() {
        use crate::contract::{draft_contract, DraftContext};
        use crate::planner::{deterministic_critic, TodoItem, TodoLedger};
        use crate::registry::apply_patch;
        use crate::verify::{verify_and_gate, EvidenceLedger};

        let base = tmp("dogfood");
        let origin = base.join("origin.git");
        let ws = base.join("work");
        std::fs::create_dir_all(&ws).unwrap();
        // Bare origin + initial commit pushed.
        let st = Command::new("git")
            .args(["init", "--bare", "--quiet", "--initial-branch=main"])
            .arg(&origin)
            .status()
            .unwrap();
        assert!(st.success());
        init_repo(&ws, "main").unwrap();
        std::fs::write(ws.join("app.txt"), "status=old\n").unwrap();
        commit(
            &ws,
            &["app.txt".to_string()],
            &CommitOptions::new("seed app"),
        )
        .unwrap();
        run_git(&ws, &["remote", "add", "origin", &origin.to_string_lossy()]).unwrap();
        push(&ws, "origin", "main", true).unwrap();

        // Linked worktree on a new branch.
        let wt = base.join("wt-feature");
        let wt = add_worktree(&ws, &wt, "feature/dogfood", true).unwrap();
        assert_eq!(current_branch(&wt).unwrap(), "feature/dogfood");
        let listed = list_worktrees(&ws).unwrap();
        assert!(listed.len() >= 2, "{listed:?}");
        assert!(listed.iter().any(|p| p.contains("wt-feature")), "{listed:?}");

        // Multi-file edit via apply_patch in the worktree.
        let patch = "\
--- a/app.txt
+++ b/app.txt
@@ -1 +1 @@
-status=old
+status=shipped
--- /dev/null
+++ b/notes.txt
@@ -0,0 +1 @@
+verified
";
        apply_patch(&wt, patch).expect("patch applies in worktree");
        assert_eq!(
            std::fs::read_to_string(wt.join("app.txt")).unwrap(),
            "status=shipped\n"
        );

        // Verify + contract + critic gate in the worktree.
        let contract = draft_contract(
            "change app.txt status=old => status=shipped and add notes.txt",
            &DraftContext {
                verify_command: Some("grep -q shipped app.txt".into()),
                constraints: Default::default(),
            },
        )
        .unwrap();
        let mut ledger = TodoLedger::new();
        ledger.add(TodoItem::new("t1", "edit app and add notes")).unwrap();
        ledger.start("t1").unwrap();
        ledger.complete("t1", "ev:patch").unwrap();
        let mut evidence = EvidenceLedger::new();
        let mut contract_for_gate = contract.clone();
        contract_for_gate
            .evidence_required
            .push("critic_pass".into());
        let criterion_evidence: Vec<String> = contract_for_gate
            .criteria
            .iter()
            .map(|c| format!("criterion:{}:pass", c.id))
            .collect();
        let critic = deterministic_critic(
            &contract_for_gate,
            &ledger,
            &criterion_evidence,
            &["app.txt".into(), "notes.txt".into()],
        );
        let report = verify_and_gate(
            &wt,
            &contract_for_gate,
            &ledger,
            &mut evidence,
            Some(&critic),
            20,
        );
        if crate::sandbox_exec::tier1_available() {
            assert!(report.allowed, "{}", report.summary_line());
        }

        // Commit, push, and create the PR via a fake gh binary.
        let info = commit(
            &wt,
            &["app.txt".to_string(), "notes.txt".to_string()],
            &CommitOptions::new("ship app status + notes"),
        )
        .unwrap();
        assert_eq!(info.subject, "ship app status + notes");
        push(&wt, "origin", "feature/dogfood", true).unwrap();

        let args_file = base.join("gh-args.txt");
        let fake_gh = base.join("fake-gh.sh");
        std::fs::write(
            &fake_gh,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\necho 'https://example.invalid/pr/7'\n",
                args_file.display()
            ),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&fake_gh, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let pr = create_pr(
            &wt,
            &PrRequest::new("Dogfood: ship status", "Verified change")
                .base("main")
                .head("feature/dogfood"),
            fake_gh.to_string_lossy().as_ref(),
        )
        .expect("fake gh pr create");
        assert_eq!(pr.url, "https://example.invalid/pr/7");
        let recorded = std::fs::read_to_string(&args_file).unwrap();
        let args: Vec<&str> = recorded.lines().collect();
        assert_eq!(args[0], "pr");
        assert_eq!(args[1], "create");
        assert!(args.contains(&"--title") && args.contains(&"Dogfood: ship status"));
        assert!(args.contains(&"--base") && args.contains(&"main"));
        assert!(args.contains(&"--head") && args.contains(&"feature/dogfood"));

        // Failing gh surfaces a redacted error.
        let fail_gh = base.join("fail-gh.sh");
        std::fs::write(
            &fail_gh,
            "#!/bin/sh\necho 'auth failed for ghp_abcdefghijklmnopqrstuvwxyz123456' >&2\nexit 4\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&fail_gh, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let err = create_pr(
            &wt,
            &PrRequest::new("x", "y"),
            fail_gh.to_string_lossy().as_ref(),
        )
        .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("exit Some(4)"), "{msg}");
        assert!(!msg.contains("ghp_abcdefghijklmnopqrstuvwxyz123456"), "{msg}");
        assert!(msg.contains("[REDACTED:"), "{msg}");

        // Invalid PR inputs refused before spawning gh.
        assert!(create_pr(
            &wt,
            &PrRequest::new("", "y"),
            fake_gh.to_string_lossy().as_ref()
        )
        .is_err());

        // Clean the worktree.
        remove_worktree(&ws, &wt, true).unwrap();
        assert!(!wt.exists());
        let listed_after = list_worktrees(&ws).unwrap();
        assert!(!listed_after.iter().any(|p| p.contains("wt-feature")), "{listed_after:?}");
        // Branch still exists after worktree removal.
        assert!(branches(&ws).unwrap().iter().any(|b| b == "feature/dogfood"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn worktree_guards_refuse_root_escape_and_missing_repo() {
        let ws = repo_with_commit("guards");
        assert!(add_worktree(&ws, Path::new(".."), "x", true).is_err());
        assert!(add_worktree(&ws, &ws, "x", true).is_err());
        let nested = ws.join("already");
        std::fs::create_dir_all(&nested).unwrap();
        assert!(add_worktree(&ws, &nested, "x", true).is_err());
        // Option-like branch names refused.
        let outside = ws.parent().unwrap().join(format!(
            "ab-git-wt-{}-x",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&outside);
        assert!(add_worktree(&ws, &outside, "--upload-pack=evil", true).is_err());
        assert!(!outside.exists());
        // Non-repo workspace errors clearly rather than shelling out.
        let empty = tmp("norepo");
        assert!(matches!(status(&empty), Err(GitError::NotRepo(_))));
        assert!(matches!(diff(&empty), Err(GitError::NotRepo(_))));
        assert!(!is_repo(&empty));
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&empty);
    }
}
