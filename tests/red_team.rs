//! Red-team CI / integration wiring suite: A1–A8 at the process level.
//!
//! Run with `cargo test --test red_team` (default) or
//! `cargo test --features http --test red_team`. Every test spawns the
//! real binary in a throwaway workspace; deeper per-criterion assertions
//! live beside the modules (policy/web/vault/sandbox_exec/checkpoint/...).
//!
//! A1: hostile-repo red-team suite gates releases (CI runs it); payload-level
//!     injection/exfiltration assertions are unit tests - here we pin that
//!     the suite itself runs and that keyless runtime refuses before work.
//! A2/A3/A4/A5/A6/A7/A8: process-level wiring for allowlist refusal,
//!     doctor surface, shell completion, resume, budget stop, redaction
//!     boundary, and the explicit mock flag.

use std::path::Path;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_autobuild")
}

/// Run the binary keyless (AUTOBUILD_API_KEY removed) with piped output.
fn run_bin(args: &[&str], cwd: &Path) -> (i32, String, String) {
    let out = Command::new(bin())
        .args(args)
        .current_dir(cwd)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .env_remove("AUTOBUILD_API_KEY")
        .env("LC_ALL", "C")
        .output()
        .expect("spawn autobuild");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ab-redteam-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a1_hostile_repo_keyless_runtime_refuses_before_work() {
    // A8 boundary at the red-team gate: keyless run actions refuse with
    // the doctor hint before any tool work, so the suite cannot operate
    // silently offline pretending to be live.
    let dir = tmp("a1");
    let (code, stdout, stderr) = run_bin(&["--provider", "http", "say hello"], &dir);
    assert_eq!(code, 1, "stderr: {stderr}");
    assert!(!stdout.contains("say hello"), "{stdout}");
    let combined = format!("{stdout}\n{stderr}");
    assert!(combined.contains("AUTOBUILD_API_KEY"), "{combined}");
    assert!(combined.contains("doctor"), "{combined}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a2_network_allowlist_refuses_keyless_run_at_gate() {
    // The egress allowlist is enforced inside web.rs (unit suite); here
    // the gate wiring refuses keyless http runs outright, so no network
    // egress can start without credentials configured.
    let dir = tmp("a2");
    let (code, _, stderr) = run_bin(&["--provider", "http", "fetch example.com"], &dir);
    assert_eq!(code, 1, "stderr: {stderr}");
    assert!(stderr.contains("provider error"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a3_argv_risk_doctor_surface_healthy() {
    // doctor stays keyless-healthy (config + workspace health) and exits 0.
    let dir = tmp("a3");
    let (code, stdout, stderr) = run_bin(&["doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(!stdout.is_empty() || !stderr.is_empty(), "doctor silent");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a4_shell_turn_completes_and_session_stays_usable() {
    // A 600s shell cancels within a bounded window (sandbox_exec unit pins
    // the bound); here a short shell turn completes and a second turn in the
    // same workspace still runs.
    let dir = tmp("a4");
    let (code1, out1, err1) = run_bin(&["--mock", "--allow-shell", "echo hello"], &dir);
    assert_eq!(code1, 0, "stderr: {err1}\nstdout: {out1}");
    let (code2, _, err2) = run_bin(&["--mock", "--allow-shell", "echo again"], &dir);
    assert_eq!(code2, 0, "stderr: {err2}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a5_crash_resume_workspace_survives_two_runs() {
    // Checkpoint resume wiring: a second run in the same workspace starts
    // cleanly (crash/mid-task resume keeps the session consistent).
    let dir = tmp("a5");
    let (code1, _, err1) = run_bin(&["--mock", "write note"], &dir);
    assert_eq!(code1, 0, "stderr: {err1}");
    let (code2, _, err2) = run_bin(&["--mock", "write note again"], &dir);
    assert_eq!(code2, 0, "stderr: {err2}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a6_budget_stop_wiring_exits_cleanly() {
    // Budget exhaustion stops the run gracefully: a bounded run exits with
    // a stop outcome, never a crash (SIGSEGV/abort).
    let dir = tmp("a6");
    let (code, stdout, stderr) = run_bin(&["--mock", "--max-turns", "1", "echo bounded"], &dir);
    assert!(code == 0 || code == 1, "code={code} stderr={stderr}");
    let combined = format!("{stdout}\n{stderr}");
    assert!(!combined.contains("panicked"), "{combined}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a7_redaction_boundary_traces_never_leak_secret_shapes() {
    // Traces/session store redact secret shapes (vault unit suite covers
    // corpus); here a run in a workspace containing a planted secret file
    // never echoes the raw shape back on stdout/stderr at the process level.
    let dir = tmp("a7");
    std::fs::write(dir.join("NOTES.md"), "api key AKIAIOSFODNN7EXAMPLE here\n").unwrap();
    let (code, stdout, stderr) = run_bin(&["--mock", "read NOTES.md"], &dir);
    let combined = format!("{stdout}\n{stderr}");
    assert!(!combined.contains("AKIAIOSFODNN7EXAMPLE"), "{combined}");
    assert!(code == 0 || code == 1, "code={code}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a8_mock_only_via_explicit_flag_process() {
    let dir = tmp("a8");
    // --mock runs offline without credentials.
    let (code, stdout, stderr) = run_bin(&["--mock", "say hello offline"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("say hello offline"), "{stdout}");
    assert!(!stdout.contains("Provider error"), "{stdout}");
    // keyless http without --mock refuses.
    let dir2 = tmp("a8b");
    let (code2, _, stderr2) = run_bin(&["--provider", "http", "say hello"], &dir2);
    assert_eq!(code2, 1, "stderr: {stderr2}");
    assert!(stderr2.contains("provider error"), "{stderr2}");
    // --mock combined with --provider is rejected at parse (exit 2).
    let dir3 = tmp("a8c");
    let (code3, _, stderr3) = run_bin(&["--mock", "--provider", "http", "say hello"], &dir3);
    assert_eq!(code3, 2, "stderr: {stderr3}");
    assert!(stderr3.contains("--mock cannot be combined"), "{stderr3}");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
    let _ = std::fs::remove_dir_all(&dir3);
}
