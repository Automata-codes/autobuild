//! Process-level pins for the CLI subcommand surface
//! (cycle 782): main() dispatch wiring (parse-error exit
//! code and envelope, --help/--version output, doctor and
//! init arms, traces export) was pinned only in-process
//! (cycles 754/776/777/778) or not at all for init/doctor
//! printing. These tests spawn the built binary and pin
//! exit codes plus stdout/stderr shapes end to end.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

fn run_bin(args: &[&str], cwd: &std::path::Path) -> (i32, String, String) {
    run_bin_inner(args, cwd, None, &[])
}

fn run_bin_stdin(
    args: &[&str],
    cwd: &std::path::Path,
    input: &[u8],
) -> (i32, String, String) {
    run_bin_inner(args, cwd, Some(input), &[])
}

fn run_bin_env(
    args: &[&str],
    cwd: &std::path::Path,
    envs: &[(&str, &str)],
) -> (i32, String, String) {
    run_bin_inner(args, cwd, None, envs)
}

fn run_bin_inner(
    args: &[&str],
    cwd: &std::path::Path,
    input: Option<&[u8]>,
    envs: &[(&str, &str)],
) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_autobuild"))
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("AUTOBUILD_API_KEY")
        .envs(envs.iter().copied())
        .spawn()
        .expect("spawn autobuild");
    {
        let mut stdin = child.stdin.take().expect("stdin");
        if let Some(bytes) = input {
            stdin.write_all(bytes).expect("write stdin");
        }
    }
    let mut status = None;
    for _ in 0..500 {
        match child.try_wait().expect("try_wait") {
            Some(s) => {
                status = Some(s);
                break;
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    let status = status.unwrap_or_else(|| {
        let _ = child.kill();
        panic!("autobuild {args:?} did not exit within 10s");
    });
    let output = child.wait_with_output().expect("wait_with_output");
    (
        status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn temp_workspace(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ab-cliproc-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn version_and_help_process_surface() {
    let dir = temp_workspace("ver");
    let (code, stdout, stderr) = run_bin(&["--version"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(
        stdout,
        format!("autobuild {} (Automata · autocodes)\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(stderr.is_empty(), "stderr: {stderr}");

    let (code, stdout, stderr) = run_bin(&["--help"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("USAGE"), "{stdout}");
    assert!(stdout.contains("--allow-shell"), "{stdout}");
    assert!(stdout.contains("mcp-serve"), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn parse_error_process_surface() {
    let dir = temp_workspace("err");
    let (code, stdout, stderr) = run_bin(&["--bogus-flag"], &dir);
    assert_eq!(code, 2, "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout: {stdout}");
    assert!(stderr.starts_with("autobuild:"), "stderr: {stderr}");
    assert!(stderr.contains("USAGE"), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn parse_value_error_process_surface() {
    // Flag value errors at the process level (cycle 900):
    // the unknown-flag arm was pinned (cycle 781); missing
    // values, flag-like values, and non-numeric --max-turns
    // reach the same stderr+usage surface with exit 2 and
    // empty stdout. Behavior verified manually first.
    let dir = temp_workspace("valerr");
    for (args, want) in [
        (&["--model"][..], "--model needs a value"),
        (&["--endpoint", "--provider", "mock", "hi"][..], "--endpoint needs a value"),
        (
            &["--max-turns", "abc", "hi"][..],
            "--max-turns needs a number, got: abc",
        ),
    ] {
        let (code, stdout, stderr) = run_bin(args, &dir);
        assert_eq!(code, 2, "{args:?} stdout: {stdout} stderr: {stderr}");
        assert!(stdout.is_empty(), "{args:?} stdout: {stdout}");
        assert!(stderr.starts_with("autobuild:"), "{args:?} stderr: {stderr}");
        assert!(stderr.contains(want), "{args:?} stderr: {stderr}");
        assert!(stderr.contains("USAGE"), "{args:?} stderr: {stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn flag_applicability_process_surface() {
    // Flag-applicability guards at the process level
    // (cycle 901): the parser fuzz models the guard texts,
    // but exit 2 + stderr shape + empty stdout through the
    // real binary was unpinned per guard family. Positive
    // control: --provider with doctor is legitimate.
    let dir = temp_workspace("flagguard");
    for (args, want) in [
        (
            &["--yes", "doctor"][..],
            "--yes only approves writes/edits for interactive and one-shot runs (drop it for subcommands)",
        ),
        (
            &["--verify", "x", "init"][..],
            "--verify only applies to interactive, one-shot, and doctor runs (drop it here)",
        ),
        (
            &["--provider", "mock", "traces"][..],
            "--provider only applies to interactive, one-shot, and doctor runs (drop it here)",
        ),
        (
            &["--allow-shell", "traces"][..],
            "--allow-shell only applies to interactive, one-shot, doctor, and mcp-serve runs (drop it here)",
        ),
        (&["doctor", "extra"][..], "unexpected arguments: extra"),
    ] {
        let (code, stdout, stderr) = run_bin(args, &dir);
        assert_eq!(code, 2, "{args:?} stdout: {stdout} stderr: {stderr}");
        assert!(stdout.is_empty(), "{args:?} stdout: {stdout}");
        assert!(stderr.starts_with("autobuild:"), "{args:?} stderr: {stderr}");
        assert!(stderr.contains(want), "{args:?} stderr: {stderr}");
    }
    let (code, stdout, stderr) = run_bin(&["--provider", "mock", "doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("provider=mock"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mcp_serve_flag_guard_process_surface() {
    // mcp-serve/init guard exemptions at the process level
    // (cycle 902): cycle 901 pinned traces/doctor guards;
    // mcp-serve differs (gate flags --allow-shell/
    // --unattended are legitimate there, config/run flags
    // are not) and init refuses config flags. Verified
    // manually against the release binary first.
    let dir = temp_workspace("mcpguard");
    for (args, want) in [
        (
            &["--yes", "mcp-serve"][..],
            "--yes only approves writes/edits for interactive and one-shot runs (drop it for subcommands)",
        ),
        (
            &["--model", "x", "mcp-serve"][..],
            "--model only applies to interactive, one-shot, and doctor runs (drop it here)",
        ),
        (
            &["--verify", "x", "mcp-serve"][..],
            "--verify only applies to interactive, one-shot, and doctor runs (drop it here)",
        ),
        (
            &["--provider", "mock", "init"][..],
            "--provider only applies to interactive, one-shot, and doctor runs (drop it here)",
        ),
    ] {
        let (code, stdout, stderr) = run_bin(args, &dir);
        assert_eq!(code, 2, "{args:?} stdout: {stdout} stderr: {stderr}");
        assert!(stdout.is_empty(), "{args:?} stdout: {stdout}");
        assert!(stderr.contains(want), "{args:?} stderr: {stderr}");
    }
    // Positive control: gate flags are legitimate for
    // mcp-serve; closed stdin ends the serve loop cleanly.
    let (code, stdout, stderr) = run_bin_stdin(&["--allow-shell", "mcp-serve"], &dir, b"");
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.is_empty(), "{stdout}");
    assert!(stderr.is_empty(), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn help_version_precedence_process_surface() {
    // Help/version early-return precedence (cycle 903): the
    // parser returns the moment it encounters --help/-h or
    // --version/-V, so later tokens (incompatible flags,
    // subcommand words, even unknown flags) are never seen,
    // while errors before the flag still fire. Verified
    // manually against the release binary first.
    let dir = temp_workspace("helpver");
    for args in [
        &["--help", "--provider", "mock"][..],
        &["--provider", "mock", "--help"][..],
        &["doctor", "--help"][..],
        &["--help", "--bogus-flag"][..],
    ] {
        let (code, stdout, stderr) = run_bin(args, &dir);
        assert_eq!(code, 0, "{args:?} stderr: {stderr}");
        assert!(stdout.contains("USAGE"), "{args:?} stdout: {stdout}");
        assert!(!stdout.contains("workspace="), "{args:?} stdout: {stdout}");
        assert!(stderr.is_empty(), "{args:?} stderr: {stderr}");
    }
    for args in [&["--version", "extra"][..], &["-V", "extra"][..]] {
        let (code, stdout, stderr) = run_bin(args, &dir);
        assert_eq!(code, 0, "{args:?} stderr: {stderr}");
        assert!(stdout.contains("autobuild 0.3.0"), "{args:?} stdout: {stdout}");
        assert!(!stdout.contains("USAGE"), "{args:?} stdout: {stdout}");
        assert!(stderr.is_empty(), "{args:?} stderr: {stderr}");
    }
    for (args, want) in [
        (&["--bogus-flag", "--help"][..], "unknown flag: --bogus-flag"),
        (&["--model", "--help"][..], "--model needs a value"),
    ] {
        let (code, stdout, stderr) = run_bin(args, &dir);
        assert_eq!(code, 2, "{args:?} stdout: {stdout} stderr: {stderr}");
        assert!(stdout.is_empty(), "{args:?} stdout: {stdout}");
        assert!(stderr.contains(want), "{args:?} stderr: {stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn doctor_and_init_process_surface() {
    let dir = temp_workspace("docinit");
    let (code, stdout, stderr) = run_bin(&["doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("provider="), "{stdout}");
    assert!(stdout.contains("api key:"), "{stdout}");

    let (code, stdout, stderr) = run_bin(&["init"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("Created "), "{stdout}");
    assert!(stdout.contains("edit it, then run"), "{stdout}");
    let config = dir.join(".autobuild").join("config");
    let body = std::fs::read_to_string(&config).expect("config template written");
    assert!(body.contains("model="), "{body}");

    let (code, stdout, stderr) = run_bin(&["init"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("Already exists "), "{stdout}");
    assert!(stdout.contains("left untouched"), "{stdout}");
    assert_eq!(std::fs::read_to_string(&config).unwrap(), body);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn traces_process_surface() {
    let dir = temp_workspace("traces");
    // Missing store: empty success.
    let (code, stdout, stderr) = run_bin(&["traces"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout: {stdout}");
    // Seeded store: entries exported as JSONL lines.
    let sessions = dir.join(".autobuild").join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    std::fs::write(
        sessions.join("session.jsonl"),
        "{\"role\":\"user\",\"content\":\"hello traces\"}\n{\"role\":\"assistant\",\"content\":\"second line\"}\n",
    )
    .unwrap();
    let (code, stdout, stderr) = run_bin(&["traces"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(stdout.lines().count(), 2, "{stdout}");
    assert!(stdout.contains("hello traces"), "{stdout}");
    assert!(stdout.contains("second line"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn once_process_surface_fresh_and_seeded() {
    // One-shot prompt at the process level (cycle 783):
    // fresh workspace stays pristine (no session store
    // created), the rendered turn carries the prompt and
    // perf line, exit is 0 with empty stderr; a pre-seeded
    // store gains the user prompt and assistant summary.
    let dir = temp_workspace("once");
    let (code, stdout, stderr) =
        run_bin(&["--provider", "mock", "say hello once"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("say hello once"), "{stdout}");
    assert!(stdout.contains("perf "), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    assert!(
        !dir.join(".autobuild").join("sessions").join("session.jsonl").exists(),
        "fresh one-shot must stay pristine"
    );

    let sessions = dir.join(".autobuild").join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    std::fs::write(
        sessions.join("session.jsonl"),
        "{\"role\":\"user\",\"content\":\"earlier turn\"}\n{\"role\":\"assistant\",\"content\":\"earlier reply\"}\n",
    )
    .unwrap();
    let (code, stdout, stderr) =
        run_bin(&["--provider", "mock", "follow up prompt"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("follow up prompt"), "{stdout}");
    let body = std::fs::read_to_string(sessions.join("session.jsonl")).unwrap();
    assert_eq!(body.lines().count(), 4, "{body}");
    assert!(body.contains("follow up prompt"), "{body}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn named_session_process_surface() {
    // Named transcripts: --session selects sessions/<name>.jsonl
    // for one-shot, interactive, and traces; fresh named runs stay
    // pristine; switching in the REPL persists to the named store;
    // unsafe names are rejected at parse time (exit 2).
    let dir = temp_workspace("sessionnamed");
    let (code, stdout, stderr) =
        run_bin(&["--provider", "mock", "--session", "work", "say fresh named"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("say fresh named"), "{stdout}");
    let sessions = dir.join(".autobuild").join("sessions");
    assert!(!sessions.join("work.jsonl").exists(), "fresh named one-shot must stay pristine");

    std::fs::create_dir_all(&sessions).unwrap();
    std::fs::write(
        sessions.join("work.jsonl"),
        "{\"role\":\"user\",\"content\":\"earlier work\"}\n{\"role\":\"assistant\",\"content\":\"earlier reply\"}\n",
    )
    .unwrap();
    let (code, stdout, stderr) =
        run_bin(&["--provider", "mock", "--session", "work", "follow up named"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("follow up named"), "{stdout}");
    let work = std::fs::read_to_string(sessions.join("work.jsonl")).unwrap();
    assert_eq!(work.lines().count(), 4, "{work}");
    assert!(work.contains("follow up named"), "{work}");
    assert!(!sessions.join("session.jsonl").exists(), "default store must stay untouched");

    let (code, stdout, stderr) = run_bin(&["traces", "--session", "work"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(stdout.lines().count(), 4, "{stdout}");
    assert!(stdout.contains("follow up named"), "{stdout}");
    let (code, stdout, _stderr) = run_bin(&["traces"], &dir);
    assert_eq!(code, 0);
    assert!(stdout.is_empty(), "default traces must be empty: {stdout}");

    let (code, stdout, stderr) = run_bin_stdin(
        &["--provider", "mock", "--session", "work"],
        &dir,
        b"/sessions\n/traces\n/exit\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("session 'work': 4 entr(ies) on disk"), "{stdout}");
    assert!(stdout.contains("* work (4 entr(ies))"), "{stdout}");
    assert!(stdout.contains("follow up named"), "{stdout}");

    for bad in ["../x", ".hidden", "a/b", "with space"] {
        let (code, _stdout, stderr) =
            run_bin(&["--provider", "mock", "--session", bad, "hi"], &dir);
        assert_eq!(code, 2, "{bad}: stderr: {stderr}");
        assert!(stderr.contains("invalid session name"), "{bad}: {stderr}");
    }
    let (code, _stdout, stderr) = run_bin(&["doctor", "--session", "work"], &dir);
    assert_eq!(code, 2, "stderr: {stderr}");
    assert!(stderr.contains("--session only applies"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn once_json_process_surface() {
    // Headless contract at the process level: --json emits one
    // JSON object on stdout (never the text renderer), exits
    // honestly (0 ok, 1 failed/incomplete), and is rejected on
    // non-one-shot actions with exit 2.
    let dir = temp_workspace("jsononce");
    let (code, stdout, stderr) =
        run_bin(&["--provider", "mock", "--json", "say hello json"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(stdout.lines().count(), 1, "{stdout:?}");
    assert!(stdout.trim_start().starts_with('{'), "{stdout}");
    assert!(stdout.contains("\"status\":\"ok\""), "{stdout}");
    assert!(stdout.contains("\"exit_code\":0"), "{stdout}");
    assert!(stdout.contains("\"prompt\":\"say hello json\""), "{stdout}");
    assert!(!stdout.contains('\u{203a}'), "text glyph leaked: {stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    assert!(
        !dir.join(".autobuild").join("sessions").join("session.jsonl").exists(),
        "fresh JSON one-shot must stay pristine"
    );

    let (code, stdout, stderr) =
        run_bin(&["--provider", "mock", "--json", "read missing-proc.json"], &dir);
    assert_eq!(code, 1, "stderr: {stderr}");
    assert_eq!(stdout.lines().count(), 1, "{stdout:?}");
    assert!(stdout.contains("\"status\":\"error\""), "{stdout}");
    assert!(stdout.contains("\"exit_code\":1"), "{stdout}");
    assert!(stdout.contains("Read failed:"), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");

    let (code, stdout, stderr) =
        run_bin(&["--provider", "bogus", "--json", "hi"], &dir);
    assert_eq!(code, 1, "stderr: {stderr}");
    assert_eq!(stdout.lines().count(), 1, "{stdout:?}");
    assert!(stdout.contains("\"status\":\"error\""), "{stdout}");
    assert!(stdout.contains("unknown provider: bogus"), "{stdout}");

    for args in [
        vec!["--json", "doctor"],
        vec!["doctor", "--json"],
        vec!["--json"],
        vec!["--json", "traces"],
    ] {
        let (code, _stdout, stderr) = run_bin(&args, &dir);
        assert_eq!(code, 2, "{args:?} stderr: {stderr}");
        assert!(
            stderr.contains("--json only applies to one-shot runs"),
            "{args:?} stderr: {stderr}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn once_dashdash_separator_process_surface() {
    // "--" separator at the process level (cycle 899): after
    // a bare --, flag-shaped text is the one-shot prompt, not
    // a flag (--help must not print usage, --bogus-flag must
    // not be an unknown-flag error). The parser fuzz covers
    // the flag model; the main-arm wiring was unpinned.
    let dir = temp_workspace("dashdash");
    let (code, stdout, stderr) = run_bin(&["--provider", "mock", "--", "--help"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("[1/1] Understand: --help"), "{stdout}");
    assert!(!stdout.contains("USAGE"), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");

    let (code, stdout, stderr) =
        run_bin(&["--provider", "mock", "--", "--bogus-flag"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("[1/1] Understand: --bogus-flag"), "{stdout}");
    assert!(!stdout.contains("unknown flag"), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn interactive_tui_process_surface() {
    // TUI interactive at the process level (cycle 784):
    // --tui forces the framed session even on piped
    // streams; one mock turn renders inside the frame and
    // /exit ends cleanly.
    let dir = temp_workspace("tui");
    let (code, stdout, stderr) =
        run_bin_stdin(&["--provider", "mock", "--tui"], &dir, b"hello there\n/exit\n");
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("AUTOBUILD"), "{stdout}");
    assert!(stdout.contains("Draft plan"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn env_bogus_provider_process_surface() {
    // Env-sourced unknown provider at the process level
    // (cycle 904): the flag form is pinned (cycle 815) and
    // the env mapping in-process (cycle 750), but the
    // env -> config merge -> factory -> loop chain with an
    // invalid value was unpinned. Honest exit codes: a provider
    // error turn exits 1, with empty stderr.
    let dir = temp_workspace("envbogus");
    let (code, stdout, stderr) = run_bin_env(
        &["hi there"],
        &dir,
        &[("AUTOBUILD_PROVIDER", "bogus")],
    );
    assert_eq!(code, 1, "stderr: {stderr}");
    assert!(stdout.contains("Provider error (error /"), "{stdout}");
    assert!(stdout.contains("unknown provider: bogus"), "{stdout}");
    assert!(stdout.contains("perf "), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn env_numeric_clamp_process_surface() {
    // Env numeric parsing at the process level (cycle 905):
    // valid env values are pinned in-process (cycle 750);
    // unparseable values are silently ignored (defaults
    // stand) and parsed values clamp (max_turns 1..=200,
    // shell_timeout >= 1s) - visible on the doctor line.
    // Verified manually against the release binary first.
    let dir = temp_workspace("envnum");
    for (envs, want) in [
        (&[("AUTOBUILD_MAX_TURNS", "abc")][..], "max_turns=50"),
        (&[("AUTOBUILD_MAX_TURNS", "-3")][..], "max_turns=50"),
        (&[("AUTOBUILD_MAX_TURNS", "0")][..], "max_turns=1"),
        (&[("AUTOBUILD_MAX_TURNS", "999999")][..], "max_turns=200"),
        (&[("AUTOBUILD_MAX_TURNS", "7")][..], "max_turns=7"),
        (&[("AUTOBUILD_SHELL_TIMEOUT", "xyz")][..], "shell_timeout=180s"),
        (&[("AUTOBUILD_SHELL_TIMEOUT", "-1")][..], "shell_timeout=180s"),
        (&[("AUTOBUILD_SHELL_TIMEOUT", "0")][..], "shell_timeout=1s"),
        (&[("AUTOBUILD_SHELL_TIMEOUT", "5")][..], "shell_timeout=5s"),
    ] {
        let (code, stdout, stderr) = run_bin_env(&["doctor"], &dir, envs);
        assert_eq!(code, 0, "{envs:?} stderr: {stderr}");
        assert!(stdout.contains(want), "{envs:?} stdout: {stdout}");
        assert!(stderr.is_empty(), "{envs:?} stderr: {stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn env_bool_process_surface() {
    // Env bool parsing at the process level (cycle 906):
    // config_bool_enabled truth values are pinned in-process;
    // through the env layer they explicitly set true/false
    // (garbage/empty/off are false, not ignored) - visible
    // on the doctor line. Note the env name for auto_approve
    // is AUTOBUILD_UNATTENDED. Verified manually first.
    let dir = temp_workspace("envbool");
    for (envs, want) in [
        (&[("AUTOBUILD_ALLOW_SHELL", "yes")][..], "shell=allowed"),
        (&[("AUTOBUILD_ALLOW_SHELL", "TRUE")][..], "shell=allowed"),
        (&[("AUTOBUILD_ALLOW_SHELL", "garbage")][..], "shell=disabled"),
        (&[("AUTOBUILD_ALLOW_SHELL", "off")][..], "shell=disabled"),
        (&[("AUTOBUILD_ALLOW_SHELL", "")][..], "shell=disabled"),
        (&[("AUTOBUILD_UNATTENDED", "true")][..], "auto_approve=true"),
        (&[("AUTOBUILD_UNATTENDED", "1")][..], "auto_approve=true"),
        (&[("AUTOBUILD_UNATTENDED", "garbage")][..], "auto_approve=false"),
        (&[("AUTOBUILD_UNATTENDED", "")][..], "auto_approve=false"),
    ] {
        let (code, stdout, stderr) = run_bin_env(&["doctor"], &dir, envs);
        assert_eq!(code, 0, "{envs:?} stderr: {stderr}");
        assert!(stdout.contains(want), "{envs:?} stdout: {stdout}");
        assert!(stderr.is_empty(), "{envs:?} stderr: {stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tui_eof_process_surface() {
    // TUI EOF at the process level (cycle 907): closed stdin
    // (immediately, or after blank lines) ends the framed
    // session cleanly with exit 0 - banner/frame on stdout,
    // no turn runs, empty stderr. Non-TUI EOF is pinned at
    // cycle 817; the framed path shares the loop but renders
    // through the TUI surface. Verified manually first.
    let dir = temp_workspace("tuieof");
    for input in [&b""[..], &b"\n\n"[..]] {
        let (code, stdout, stderr) =
            run_bin_stdin(&["--provider", "mock", "--tui"], &dir, input);
        assert_eq!(code, 0, "{input:?} stderr: {stderr}");
        assert!(stdout.contains("AUTOBUILD"), "{input:?} stdout: {stdout}");
        assert!(!stdout.contains("Draft plan"), "{input:?} stdout: {stdout}");
        assert!(!stdout.contains("perf "), "{input:?} stdout: {stdout}");
        assert!(stderr.is_empty(), "{input:?} stderr: {stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn flag_equals_and_clamp_process_surface() {
    // --flag=value form and flag-side clamps (cycle 908):
    // the space-separated forms are pinned (cycles 900/905
    // for errors/env); the equals form through the real
    // binary (valid, empty-value, bad-number) and the
    // flag-side max_turns clamp on the doctor line were
    // unpinned. Verified manually first.
    let dir = temp_workspace("flageq");
    for (args, want) in [
        (&["--max-turns=5", "doctor"][..], "max_turns=5"),
        (&["--max-turns", "999", "doctor"][..], "max_turns=200"),
        (&["--max-turns", "0", "doctor"][..], "max_turns=1"),
        (&["--model=x", "doctor"][..], "model=x"),
    ] {
        let (code, stdout, stderr) = run_bin(args, &dir);
        assert_eq!(code, 0, "{args:?} stderr: {stderr}");
        assert!(stdout.contains(want), "{args:?} stdout: {stdout}");
        assert!(stderr.is_empty(), "{args:?} stderr: {stderr}");
    }
    for (args, want) in [
        (&["--model=", "doctor"][..], "--model needs a value"),
        (
            &["--max-turns=abc", "doctor"][..],
            "--max-turns needs a number, got: abc",
        ),
        (&["--provider=", "doctor"][..], "--provider needs a value"),
    ] {
        let (code, stdout, stderr) = run_bin(args, &dir);
        assert_eq!(code, 2, "{args:?} stdout: {stdout} stderr: {stderr}");
        assert!(stdout.is_empty(), "{args:?} stdout: {stdout}");
        assert!(stderr.contains(want), "{args:?} stderr: {stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn flag_spelling_edges_process_surface() {
    // Flag spelling edges (cycle 909): boolean flags do not
    // accept =value (only value flags split on '='); repeated
    // value flags are last-wins; an unknown single-dash token
    // is an unknown-flag error, not a prompt. Verified
    // manually against the release binary first.
    let dir = temp_workspace("flagedge");
    for (args, want) in [
        (&["--yes=true", "doctor"][..], "unknown flag: --yes=true"),
        (&["--allow-shell=x", "doctor"][..], "unknown flag: --allow-shell=x"),
        (&["-x"][..], "unknown flag: -x"),
    ] {
        let (code, stdout, stderr) = run_bin(args, &dir);
        assert_eq!(code, 2, "{args:?} stdout: {stdout} stderr: {stderr}");
        assert!(stdout.is_empty(), "{args:?} stdout: {stdout}");
        assert!(stderr.contains(want), "{args:?} stderr: {stderr}");
    }
    for (args, want) in [
        (&["--model", "a", "--model", "b", "doctor"][..], "model=b"),
        (
            &["--provider", "http", "--provider", "mock", "doctor"][..],
            "provider=mock",
        ),
    ] {
        let (code, stdout, stderr) = run_bin(args, &dir);
        assert_eq!(code, 0, "{args:?} stderr: {stderr}");
        assert!(stdout.contains(want), "{args:?} stdout: {stdout}");
        assert!(stderr.is_empty(), "{args:?} stderr: {stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn empty_prompt_edges_process_surface() {
    // Empty-prompt edges (cycle 910): a bare -- with no
    // following token yields no prompt parts, so the run
    // is interactive (banner, EOF exits cleanly); an empty
    // argv prompt is a one-shot turn with empty text; after
    // --, a literal -- is prompt text. Verified manually
    // against the release binary first.
    let dir = temp_workspace("emptyprompt");
    let (code, stdout, stderr) = run_bin_stdin(&["--provider", "mock", "--"], &dir, b"");
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("AUTOBUILD"), "{stdout}");
    assert!(!stdout.contains("Understand:"), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");

    let (code, stdout, stderr) = run_bin(&["--provider", "mock", ""], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("[1/1] Understand:"), "{stdout}");
    assert!(stdout.contains("perf "), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");

    let (code, stdout, stderr) = run_bin(&["--provider", "mock", "--", "--"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("[1/1] Understand: --"), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn prompt_interleave_and_tui_guard_process_surface() {
    // Prompt/flag interleaving and the --tui guard (cycle
    // 911): flags may appear anywhere in argv and prompt
    // parts join with single spaces; a whitespace-only argv
    // prompt is still a one-shot turn; --tui with a prompt
    // or subcommand is a parse error (interactive only).
    // Verified manually against the release binary first.
    let dir = temp_workspace("interleave");
    let (code, stdout, stderr) = run_bin(
        &["hello", "--provider", "mock", "brave", "world"],
        &dir,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("[1/1] Understand: hello brave world"),
        "{stdout}"
    );
    assert!(stderr.is_empty(), "stderr: {stderr}");

    let (code, stdout, stderr) = run_bin(&["--provider", "mock", "   "], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("[1/1] Understand:"), "{stdout}");
    assert!(stdout.contains("perf "), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");

    for args in [
        &["--provider", "mock", "--tui", "ignoredprompt"][..],
        &["--tui", "doctor"][..],
    ] {
        let (code, stdout, stderr) = run_bin(args, &dir);
        assert_eq!(code, 2, "{args:?} stdout: {stdout} stderr: {stderr}");
        assert!(stdout.is_empty(), "{args:?} stdout: {stdout}");
        assert!(
            stderr.contains(
                "--tui is only for interactive sessions (drop it for one-shot and subcommand runs)"
            ),
            "{args:?} stderr: {stderr}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn subcommand_case_process_surface() {
    // Subcommand case-insensitivity (cycle 912): the
    // subcommand words doctor/init/traces/mcp-serve match
    // case-insensitively - Doctor/DOCTOR run the doctor arm
    // (not a one-shot prompt), and Init/TRACES are still
    // recognized (hence refused with --provider). Verified
    // manually against the release binary first.
    let dir = temp_workspace("subcase");
    for word in ["Doctor", "DOCTOR"] {
        let (code, stdout, stderr) = run_bin(&["--provider", "mock", word], &dir);
        assert_eq!(code, 0, "{word} stderr: {stderr}");
        assert!(stdout.contains("provider=mock"), "{word} stdout: {stdout}");
        assert!(!stdout.contains("Understand:"), "{word} stdout: {stdout}");
        assert!(stderr.is_empty(), "{word} stderr: {stderr}");
    }
    for word in ["Init", "TRACES"] {
        let (code, stdout, stderr) = run_bin(&["--provider", "mock", word], &dir);
        assert_eq!(code, 2, "{word} stdout: {stdout} stderr: {stderr}");
        assert!(stdout.is_empty(), "{word} stdout: {stdout}");
        assert!(
            stderr.contains("--provider only applies"),
            "{word} stderr: {stderr}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn subcommand_position_process_surface() {
    // Subcommand position sensitivity (cycle 913): only the
    // first bare word can be a subcommand (x doctor is a
    // prompt), flags after the subcommand word still parse
    // (doctor --provider mock runs doctor), and after --
    // the word is literal prompt text. Verified manually
    // against the release binary first.
    let dir = temp_workspace("subpos");
    let (code, stdout, stderr) = run_bin(&["--provider", "mock", "x", "doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("[1/1] Understand: x doctor"), "{stdout}");
    assert!(!stdout.contains("workspace="), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");

    let (code, stdout, stderr) = run_bin(&["doctor", "--provider", "mock"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("provider=mock"), "{stdout}");
    assert!(!stdout.contains("Understand:"), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");

    let (code, stdout, stderr) = run_bin(&["--provider", "mock", "--", "doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("[1/1] Understand: doctor"), "{stdout}");
    assert!(!stdout.contains("workspace="), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn env_endpoint_and_empty_home_process_surface() {
    // Env endpoint display and empty HOME (cycle 914): the
    // endpoint display/redaction helpers are unit-pinned
    // (cycles 874/875), but the env -> config -> doctor
    // render chain was unpinned - a credentialed endpoint
    // must never reach stdout verbatim. Empty HOME is
    // treated as absent (home_from_var) and doctor still
    // runs. Verified manually first.
    let dir = temp_workspace("envendpoint");
    let (code, stdout, stderr) = run_bin_env(
        &["doctor"],
        &dir,
        &[("AUTOBUILD_ENDPOINT", "https://example.invalid/v1")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("endpoint=https://example.invalid/v1"),
        "{stdout}"
    );
    assert!(stderr.is_empty(), "stderr: {stderr}");

    let (code, stdout, stderr) = run_bin_env(
        &["doctor"],
        &dir,
        &[("AUTOBUILD_ENDPOINT", "https://user:pass@host.invalid/v1")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("https://user:***@host.invalid/v1"),
        "{stdout}"
    );
    assert!(!stdout.contains("user:pass@"), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");

    let (code, stdout, stderr) = run_bin_env(&["doctor"], &dir, &[("HOME", "")]);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("provider="), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn flag_endpoint_and_env_model_process_surface() {
    // Flag endpoint redaction and empty env model (cycle
    // 915): a credentialed --endpoint flag is redacted on
    // the doctor line exactly like the env form (cycle
    // 914); empty/whitespace AUTOBUILD_MODEL is ignored
    // (default stands) while a whitespace --model flag is a
    // parse error. Verified manually first.
    let dir = temp_workspace("flagep");
    let (code, stdout, stderr) = run_bin(
        &[
            "--endpoint",
            "https://user:pass@host.invalid/v1",
            "doctor",
        ],
        &dir,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("https://user:***@host.invalid/v1"),
        "{stdout}"
    );
    assert!(!stdout.contains("user:pass@"), "{stdout}");
    assert!(stderr.is_empty(), "stderr: {stderr}");

    for envs in [
        &[("AUTOBUILD_MODEL", "")][..],
        &[("AUTOBUILD_MODEL", "  ")][..],
    ] {
        let (code, stdout, stderr) = run_bin_env(&["doctor"], &dir, envs);
        assert_eq!(code, 0, "{envs:?} stderr: {stderr}");
        assert!(
            stdout.contains("model=meta/muse-ember-1.1:free"),
            "{envs:?} stdout: {stdout}"
        );
        assert!(stderr.is_empty(), "{envs:?} stderr: {stderr}");
    }

    let (code, stdout, stderr) = run_bin(&["--model", "  ", "doctor"], &dir);
    assert_eq!(code, 2, "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout: {stdout}");
    assert!(stderr.contains("--model needs a value"), "stderr: {stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn env_verify_lessons_empty_process_surface() {
    // Env verify/lessons empties (cycle 916): blank env
    // values trim to "" = off (an empty env value also
    // overwrites any lower-layer command/path, so the
    // presence-based trust promotion lands on an empty,
    // disabled value); a whitespace --verify/--lessons
    // flag is a parse error. Shell-timeout upper clamp
    // (600s in set()) rides along. Verified manually first.
    let dir = temp_workspace("envverify");
    for (envs, want) in [
        (&[("AUTOBUILD_VERIFY", "")][..], "verify=off"),
        (&[("AUTOBUILD_VERIFY", "  ")][..], "verify=off"),
        (&[("AUTOBUILD_LESSONS", "")][..], "lessons=off"),
        (&[("AUTOBUILD_LESSONS", "notes.md")][..], "lessons=notes.md"),
        (&[("AUTOBUILD_SHELL_TIMEOUT", "99999")][..], "shell_timeout=600s"),
    ] {
        let (code, stdout, stderr) = run_bin_env(&["doctor"], &dir, envs);
        assert_eq!(code, 0, "{envs:?} stderr: {stderr}");
        assert!(stdout.contains(want), "{envs:?} stdout: {stdout}");
        assert!(stderr.is_empty(), "{envs:?} stderr: {stderr}");
    }
    for (args, want) in [
        (&["--verify", "  ", "doctor"][..], "--verify needs a value"),
        (&["--lessons", "  ", "doctor"][..], "--lessons needs a value"),
    ] {
        let (code, stdout, stderr) = run_bin(args, &dir);
        assert_eq!(code, 2, "{args:?} stdout: {stdout} stderr: {stderr}");
        assert!(stdout.is_empty(), "{args:?} stdout: {stdout}");
        assert!(stderr.contains(want), "{args:?} stderr: {stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn env_identity_empty_process_surface() {
    // Env identity empties (cycle 917): blank
    // AUTOBUILD_PROVIDER/AUTOBUILD_ENDPOINT values are
    // ignored by set() (defaults stand, unlike the
    // verify/lessons overwrite-to-off of cycle 916), while
    // whitespace --provider/--endpoint flags are parse
    // errors. Verified manually first.
    let dir = temp_workspace("envident");
    for (envs, want) in [
        (
            &[("AUTOBUILD_PROVIDER", "")][..],
            "provider=http",
        ),
        (
            &[("AUTOBUILD_PROVIDER", "  ")][..],
            "provider=http",
        ),
        (
            &[("AUTOBUILD_ENDPOINT", "")][..],
            "endpoint=https://openrouter.ai/api/v1/chat/completions",
        ),
        (
            &[("AUTOBUILD_ENDPOINT", "  ")][..],
            "endpoint=https://openrouter.ai/api/v1/chat/completions",
        ),
    ] {
        let (code, stdout, stderr) = run_bin_env(&["doctor"], &dir, envs);
        assert_eq!(code, 0, "{envs:?} stderr: {stderr}");
        assert!(stdout.contains(want), "{envs:?} stdout: {stdout}");
        assert!(stderr.is_empty(), "{envs:?} stderr: {stderr}");
    }
    for (args, want) in [
        (&["--provider", "  ", "doctor"][..], "--provider needs a value"),
        (&["--endpoint", "  ", "doctor"][..], "--endpoint needs a value"),
    ] {
        let (code, stdout, stderr) = run_bin(args, &dir);
        assert_eq!(code, 2, "{args:?} stdout: {stdout} stderr: {stderr}");
        assert!(stdout.is_empty(), "{args:?} stdout: {stdout}");
        assert!(stderr.contains(want), "{args:?} stderr: {stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn env_api_key_trim_process_surface() {
    // Env API-key trimming (cycle 918): clean_api_key
    // trims incidental surrounding whitespace (CRLF-sourced
    // files, padded exports) and treats whitespace-only as
    // no key; doctor reports presence only and must never
    // echo the value. The obviously-fake probe value is
    // not a credential. Verified manually first.
    let dir = temp_workspace("envkey");
    for (envs, want) in [
        (&[("AUTOBUILD_API_KEY", "  testkey123  ")][..], "api key: present"),
        (&[("AUTOBUILD_API_KEY", "testkey123")][..], "api key: present"),
        (&[("AUTOBUILD_API_KEY", "   ")][..], "api key: none"),
        (&[("AUTOBUILD_API_KEY", "")][..], "api key: none"),
    ] {
        let (code, stdout, stderr) = run_bin_env(&["doctor"], &dir, envs);
        assert_eq!(code, 0, "{envs:?} stderr: {stderr}");
        assert!(stdout.contains(want), "{envs:?} stdout: {stdout}");
        assert!(!stdout.contains("testkey123"), "{envs:?} stdout: {stdout}");
        assert!(stderr.is_empty(), "{envs:?} stderr: {stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn piped_output_never_paints_process_surface() {
    // Piped stdout never paints (cycle 920): the color
    // matrix is unit-pinned (cycle 767-era) and the
    // NO_COLOR branch at cycle 919, but the assembled
    // binary writing zero ESC bytes to a pipe - with and
    // without NO_COLOR - was unpinned at process level.
    // A regression here corrupts every captured log.
    let dir = temp_workspace("nocolorpipe");
    for envs in [&[][..], &[("NO_COLOR", "1")][..]] {
        let (code, stdout, stderr) = run_bin_inner(
            &["--provider", "mock"],
            &dir,
            Some(b"hi\n/exit\n"),
            envs,
        );
        assert_eq!(code, 0, "{envs:?} stderr: {stderr}");
        assert!(stdout.contains("AUTOBUILD"), "{envs:?} stdout: {stdout}");
        assert!(!stdout.contains('\u{1b}'), "{envs:?} stdout: {stdout}");
        assert!(stderr.is_empty(), "{envs:?} stderr: {stderr}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pty_paints_unless_no_color_process_surface() {
    // Painted tty output (cycle 921): cycle 920 pinned
    // pipes never painting; the positive branch - a real
    // tty DOES paint (truecolor SGR sequences reach the
    // terminal) unless NO_COLOR is set - was unpinned at
    // process level. Drives the binary under a pty via
    // script(1); verified manually first.
    let dir = temp_workspace("ptyrun");
    let run_pty = |no_color: bool| {
        let bin = env!("CARGO_BIN_EXE_autobuild");
        let mut cmd = std::process::Command::new("script");
        cmd.args(["-qec", &format!("{bin} --provider mock"), "/dev/null"])
            .current_dir(&dir)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .env_remove("AUTOBUILD_API_KEY")
            .env_remove("NO_COLOR")
            .env("TERM", "xterm-256color");
        if no_color {
            cmd.env("NO_COLOR", "1");
        }
        let mut child = cmd.spawn().expect("spawn script pty");
        {
            use std::io::Write as _;
            let mut stdin = child.stdin.take().expect("stdin");
            stdin.write_all(b"hi\n/exit\n").expect("write stdin");
        }
        let mut status = None;
        for _ in 0..500 {
            match child.try_wait().expect("try_wait") {
                Some(s) => {
                    status = Some(s);
                    break;
                }
                None => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }
        let status = status.unwrap_or_else(|| {
            let _ = child.kill();
            panic!("pty autobuild did not exit within 10s");
        });
        let output = child.wait_with_output().expect("wait_with_output");
        (
            status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };

    let (code, stdout, stderr) = run_pty(false);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("AUTOBUILD"), "{stdout}");
    assert!(stdout.contains("\u{1b}[38;2;"), "tty must paint: {stdout}");

    let (code, stdout, stderr) = run_pty(true);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("AUTOBUILD"), "{stdout}");
    assert!(!stdout.contains("\u{1b}[38;2;"), "NO_COLOR must suppress: {stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pty_term_dumb_suppresses_paint_process_surface() {
    // TERM=dumb suppression under a pty (cycle 922): the
    // matrix branch (dumb disables, missing TERM still
    // colors on a tty) is unit-pinned, but through the
    // assembled binary under script(1) pty allocation it
    // was unpinned. Verified manually first.
    let dir = temp_workspace("ptyterm");
    let run_pty = |term: Option<&str>| {
        let bin = env!("CARGO_BIN_EXE_autobuild");
        let mut cmd = std::process::Command::new("script");
        cmd.args(["-qec", &format!("{bin} --provider mock"), "/dev/null"])
            .current_dir(&dir)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .env_remove("AUTOBUILD_API_KEY")
            .env_remove("NO_COLOR")
            .env_remove("TERM");
        if let Some(t) = term {
            cmd.env("TERM", t);
        }
        let mut child = cmd.spawn().expect("spawn script pty");
        {
            use std::io::Write as _;
            let mut stdin = child.stdin.take().expect("stdin");
            stdin.write_all(b"hi\n/exit\n").expect("write stdin");
        }
        let mut status = None;
        for _ in 0..500 {
            match child.try_wait().expect("try_wait") {
                Some(s) => {
                    status = Some(s);
                    break;
                }
                None => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }
        let status = status.unwrap_or_else(|| {
            let _ = child.kill();
            panic!("pty autobuild did not exit within 10s");
        });
        let output = child.wait_with_output().expect("wait_with_output");
        (
            status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };

    let (code, stdout, stderr) = run_pty(Some("dumb"));
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("AUTOBUILD"), "{stdout}");
    assert!(!stdout.contains("\u{1b}[38;2;"), "dumb TERM must not paint: {stdout}");

    let (code, stdout, stderr) = run_pty(None);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("\u{1b}[38;2;"), "missing TERM still paints: {stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pty_no_color_empty_vs_zero_process_surface() {
    // NO_COLOR empty vs non-empty under a pty (cycle 923):
    // the standard is present-AND-non-empty disables;
    // cycle 921 pinned unset (paints) and "1" (suppressed)
    // through the binary. The remaining matrix cells -
    // empty string still paints, "0" suppresses - were
    // unit-pinned only. Verified manually first.
    let dir = temp_workspace("ptynocol");
    let run_pty = |no_color: &str| {
        let bin = env!("CARGO_BIN_EXE_autobuild");
        let mut child = std::process::Command::new("script")
            .args(["-qec", &format!("{bin} --provider mock"), "/dev/null"])
            .current_dir(&dir)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .env_remove("AUTOBUILD_API_KEY")
            .env("TERM", "xterm-256color")
            .env("NO_COLOR", no_color)
            .spawn()
            .expect("spawn script pty");
        {
            use std::io::Write as _;
            let mut stdin = child.stdin.take().expect("stdin");
            stdin.write_all(b"hi\n/exit\n").expect("write stdin");
        }
        let mut status = None;
        for _ in 0..500 {
            match child.try_wait().expect("try_wait") {
                Some(s) => {
                    status = Some(s);
                    break;
                }
                None => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }
        let status = status.unwrap_or_else(|| {
            let _ = child.kill();
            panic!("pty autobuild did not exit within 10s");
        });
        let output = child.wait_with_output().expect("wait_with_output");
        (
            status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };

    let (code, stdout, stderr) = run_pty("");
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("\u{1b}[38;2;"),
        "empty NO_COLOR still paints: {stdout}"
    );

    let (code, stdout, stderr) = run_pty("0");
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        !stdout.contains("\u{1b}[38;2;"),
        "NO_COLOR=0 must suppress: {stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pty_term_empty_and_uppercase_process_surface() {
    // TERM empty/uppercase under a pty (cycle 924): the
    // dumb check is an exact lowercase comparison, so
    // TERM="" and TERM="DUMB" both still paint on a tty
    // (cycle 922 pinned lowercase dumb suppressing and
    // unset TERM painting). Verified manually first.
    let dir = temp_workspace("ptyterm2");
    let run_pty = |term: &str| {
        let bin = env!("CARGO_BIN_EXE_autobuild");
        let mut child = std::process::Command::new("script")
            .args(["-qec", &format!("{bin} --provider mock"), "/dev/null"])
            .current_dir(&dir)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .env_remove("AUTOBUILD_API_KEY")
            .env_remove("NO_COLOR")
            .env("TERM", term)
            .spawn()
            .expect("spawn script pty");
        {
            use std::io::Write as _;
            let mut stdin = child.stdin.take().expect("stdin");
            stdin.write_all(b"hi\n/exit\n").expect("write stdin");
        }
        let mut status = None;
        for _ in 0..500 {
            match child.try_wait().expect("try_wait") {
                Some(s) => {
                    status = Some(s);
                    break;
                }
                None => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }
        let status = status.unwrap_or_else(|| {
            let _ = child.kill();
            panic!("pty autobuild did not exit within 10s");
        });
        let output = child.wait_with_output().expect("wait_with_output");
        (
            status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };

    for term in ["", "DUMB"] {
        let (code, stdout, stderr) = run_pty(term);
        assert_eq!(code, 0, "TERM={term:?} stderr: {stderr}");
        assert!(
            stdout.contains("\u{1b}[38;2;"),
            "TERM={term:?} must paint: {stdout}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn reasoning_dropped_suffix_process_surface() {
    // Sticky reasoning-drop suffix at the process level
    // (cycle 925): provider-level stub pins (cycle 588/589)
    // and the /model renderer are unit-pinned, but the
    // assembled chain - binary -> http provider against a
    // stub endpoint returning a silent-stop empty reply
    // with reasoning tokens spent -> sticky mark ->
    // /model suffix in the REPL - was unpinned. Verified
    // manually against the release binary first.
    use std::io::{Read as _, Write as _};
    let silent_stop = r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5000,"reasoning_tokens":4990,"total_tokens":5100}}"#;
    let recovered = r#"{"choices":[{"message":{"content":"recovered ok","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}}"#;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        let mut served = 0usize;
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            let body = if served == 0 { silent_stop } else { recovered };
            served += 1;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("reaspfx");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_inner(
        &["--provider", "http", "--endpoint", &endpoint],
        &dir,
        Some(b"hi\n/model\n/exit\n"),
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("recovered ok"), "{stdout}");
    assert!(
        stdout.contains("reasoning=dropped (sticky after empty replies)"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn clear_resets_reasoning_suffix_process_surface() {
    // /clear resets the sticky reasoning drop at the
    // process level (cycle 926): cycle 925 pinned the
    // suffix appearing after a silent-stop empty reply;
    // the reset half of the chain (REPL /clear ->
    // agent.clear -> provider reset -> /model without the
    // suffix) was unit-pinned only (cycle 589). Verified
    // manually against the release binary first.
    use std::io::{Read as _, Write as _};
    let silent_stop = r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5000,"reasoning_tokens":4990,"total_tokens":5100}}"#;
    let recovered = r#"{"choices":[{"message":{"content":"recovered ok","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}}"#;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        let mut served = 0usize;
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            let body = if served == 0 { silent_stop } else { recovered };
            served += 1;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("clearreset");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_inner(
        &["--provider", "http", "--endpoint", &endpoint],
        &dir,
        Some(b"hi\n/clear\n/model\n/exit\n"),
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("recovered ok"), "{stdout}");
    assert!(stdout.contains("Conversation cleared"), "{stdout}");
    assert!(stdout.contains("provider=http (http)"), "{stdout}");
    assert!(
        !stdout.contains("reasoning=dropped (sticky after empty replies)"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn reasoning_retrap_after_clear_process_surface() {
    // Re-trap after /clear at the process level (cycle
    // 927): cycles 925/926 pinned the suffix appearing and
    // clearing; a fresh silent-stop after the clear must
    // re-request reasoning (proving the reset) and then
    // drop it again (proving the re-trap). Verified
    // manually against the release binary first.
    use std::io::{Read as _, Write as _};
    let silent_stop = r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5000,"reasoning_tokens":4990,"total_tokens":5100}}"#;
    let recovered = r#"{"choices":[{"message":{"content":"recovered ok","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}}"#;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        let mut served = 0usize;
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            let body = if served % 2 == 0 { silent_stop } else { recovered };
            served += 1;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("retrap");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_inner(
        &["--provider", "http", "--endpoint", &endpoint],
        &dir,
        Some(b"hi\n/clear\nhi2\n/model\n/exit\n"),
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(stdout.matches("recovered ok").count(), 2, "{stdout}");
    assert!(
        stdout.contains("reasoning=dropped (sticky after empty replies)"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn perf_line_reasoning_dropped_process_surface() {
    // Perf-line reasoning markers (cycle 928): the perf
    // line carries both the reasoning token count and the
    // dropped suffix (session rendering, bench-parsed);
    // cycles 925-927 pinned the /model sticky suffix and
    // its reset/re-trap, but the perf-line rendering
    // through a real stub-backed turn was unpinned.
    // Verified manually against the release binary first.
    use std::io::{Read as _, Write as _};
    let silent_stop = r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5000,"reasoning_tokens":4990,"total_tokens":5100}}"#;
    let recovered = r#"{"choices":[{"message":{"content":"recovered ok","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}}"#;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        let mut served = 0usize;
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            let body = if served == 0 { silent_stop } else { recovered };
            served += 1;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("perfdrop");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_env(
        &[
            "--provider",
            "http",
            "--endpoint",
            &endpoint,
            "--unattended",
            "hi there",
        ],
        &dir,
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("recovered ok"), "{stdout}");
    assert!(stdout.contains("reasoning 4990"), "{stdout}");
    assert!(stdout.contains("reasoning=dropped"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn usage_reasoning_aggregation_process_surface() {
    // /usage reasoning aggregation (cycle 929): the usage
    // line renders cumulative reasoning tokens summed
    // across turns' usage objects; cycles 925-928 pinned
    // the sticky-drop suffixes and perf markers against a
    // stub endpoint, but the /usage aggregation through a
    // real stub-backed turn was unpinned. Verified
    // manually first (usage line carried reasoning 4990).
    use std::io::{Read as _, Write as _};
    let silent_stop = r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5000,"reasoning_tokens":4990,"total_tokens":5100}}"#;
    let recovered = r#"{"choices":[{"message":{"content":"recovered ok","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}}"#;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        let mut served = 0usize;
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            let body = if served == 0 { silent_stop } else { recovered };
            served += 1;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("usagereason");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_inner(
        &["--provider", "http", "--endpoint", &endpoint],
        &dir,
        Some(b"hi\n/usage\n/exit\n"),
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("recovered ok"), "{stdout}");
    assert!(stdout.contains("usage: 1 turn(s)"), "{stdout}");
    assert!(stdout.contains("reasoning 4990"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn length_exhausted_drop_process_surface() {
    // Length-exhausted reasoning drop (cycle 930): cycles
    // 925-929 pinned the silent-stop trigger; the other
    // trigger - a reasoning-requested reply exhausted at
    // finish_reason=length with reasoning tokens spent -
    // drops reasoning for the in-call retry and stays
    // sticky, surfacing on /model and the perf line.
    // Verified manually against the release binary first
    // (request pattern reasoning on/off/off).
    use std::io::{Read as _, Write as _};
    let length_empty = r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"length"}],"usage":{"prompt_tokens":100,"completion_tokens":16000,"reasoning_tokens":15900,"total_tokens":16100}}"#;
    let empty_stop = r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":0,"total_tokens":100}}"#;
    let recovered = r#"{"choices":[{"message":{"content":"recovered ok","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}}"#;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        let mut served = 0usize;
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            let body = match served {
                0 => length_empty,
                1 => empty_stop,
                _ => recovered,
            };
            served += 1;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("lendrop");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_inner(
        &["--provider", "http", "--endpoint", &endpoint],
        &dir,
        Some(b"hi\n/model\n/exit\n"),
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("recovered ok"), "{stdout}");
    assert!(
        stdout.contains("reasoning=dropped (sticky after empty replies)"),
        "{stdout}"
    );
    assert!(stdout.contains("reasoning 15900"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn reasoning_non_triggers_process_surface() {
    // Reasoning-drop non-triggers (cycle 931): the drop
    // requires reasoning actually requested AND (for the
    // silent-stop path) reasoning tokens spent. A non-muse
    // model (reasoning never requested) and a zero-reasoning
    // silent reply under the default model must both leave
    // the sticky mark unset. Verified manually first
    // (request pattern reasoning off/off, then on/on).
    use std::io::{Read as _, Write as _};
    let recovered = r#"{"choices":[{"message":{"content":"recovered ok","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}}"#;
    let silent_reasoning = r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5000,"reasoning_tokens":4990,"total_tokens":5100}}"#;
    let silent_zero = r#"{"choices":[{"message":{"content":"","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":0,"total_tokens":100}}"#;

    let dir = temp_workspace("nondrop");
    let run_scenario = |first: &'static str, model: Option<&str>| {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
        let port = listener.local_addr().expect("stub addr").port();
        std::thread::spawn(move || {
            let mut served = 0usize;
            loop {
                let Ok((mut sock, _)) = listener.accept() else {
                    return;
                };
                let mut data: Vec<u8> = Vec::new();
                let mut buf = [0u8; 8192];
                while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                    match sock.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => data.extend_from_slice(&buf[..n]),
                        Err(_) => break,
                    }
                    if data.len() > 1_048_576 {
                        break;
                    }
                }
                let head_end = data
                    .windows(4)
                    .position(|w| w == b"\r\n\r\n")
                    .map(|p| p + 4)
                    .unwrap_or(data.len());
                let head =
                    String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
                let mut clen = 0usize;
                for line in head.lines() {
                    if let Some(v) = line.strip_prefix("content-length:") {
                        clen = v.trim().parse().unwrap_or(0);
                    }
                }
                while data.len() < head_end + clen {
                    match sock.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => data.extend_from_slice(&buf[..n]),
                        Err(_) => break,
                    }
                }
                let body = if served == 0 { first } else { recovered };
                served += 1;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes());
                let _ = sock.flush();
            }
        });
        let endpoint = format!("http://127.0.0.1:{port}/chat");
        let mut args: Vec<String> = vec![
            "--provider".into(),
            "http".into(),
            "--endpoint".into(),
            endpoint,
        ];
        if let Some(m) = model {
            args.push("--model".into());
            args.push(m.to_string());
        }
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        run_bin_inner(
            &arg_refs,
            &dir,
            Some(b"hi\n/model\n/exit\n"),
            &[("AUTOBUILD_API_KEY", "test-key")],
        )
    };

    let (code, stdout, stderr) = run_scenario(silent_reasoning, Some("some/other-model"));
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("recovered ok"), "{stdout}");
    assert!(
        !stdout.contains("reasoning=dropped (sticky after empty replies)"),
        "{stdout}"
    );

    let (code, stdout, stderr) = run_scenario(silent_zero, None);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("recovered ok"), "{stdout}");
    assert!(
        !stdout.contains("reasoning=dropped (sticky after empty replies)"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn reasoning_nonempty_content_no_drop_process_surface() {
    // Non-empty content never drops reasoning (cycle 932):
    // both triggers require an empty reply; a silent-stop
    // reply carrying visible content with reasoning tokens
    // spent must deliver its content and leave the sticky
    // mark unset. Verified manually first (single request,
    // content delivered, no suffix).
    use std::io::{Read as _, Write as _};
    let hello = r#"{"choices":[{"message":{"content":"hello there","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5000,"reasoning_tokens":4990,"total_tokens":5100}}"#;
    let recovered = r#"{"choices":[{"message":{"content":"second ok","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}}"#;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        let mut served = 0usize;
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            let body = if served == 0 { hello } else { recovered };
            served += 1;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("nonemptydrop");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_inner(
        &["--provider", "http", "--endpoint", &endpoint],
        &dir,
        Some(b"hi\n/model\n/exit\n"),
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("hello there"), "{stdout}");
    assert!(
        !stdout.contains("reasoning=dropped (sticky after empty replies)"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn tool_calls_present_no_drop_process_surface() {
    // Tool-calls-present no-drop (cycle 933): both triggers
    // also require no tool calls - an empty-content reply
    // that carries a tool call made visible progress, so
    // reasoning stays requested. Cycles 925-932 pinned the
    // triggers and the requested/spent/content negative
    // cells; the tool-calls cell was a provider condition
    // only. Verified manually first (tool executed, second
    // request still asked reasoning, no suffix).
    use std::io::{Read as _, Write as _};
    let tool_call = r#"{"choices":[{"message":{"content":"","tool_calls":[{"id":"c1","type":"function","function":{"name":"read_file","arguments":"{\"path\":\"a.txt\"}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":100,"completion_tokens":5000,"reasoning_tokens":4990,"total_tokens":5100}}"#;
    let recovered = r#"{"choices":[{"message":{"content":"tool result seen","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}}"#;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        let mut served = 0usize;
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            let body = if served == 0 { tool_call } else { recovered };
            served += 1;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("tooldrop");
    std::fs::write(dir.join("a.txt"), "alpha content\n").expect("seed a.txt");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_inner(
        &["--provider", "http", "--endpoint", &endpoint],
        &dir,
        Some(b"hi\n/model\n/exit\n"),
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("alpha content"), "{stdout}");
    assert!(stdout.contains("tool result seen"), "{stdout}");
    assert!(
        !stdout.contains("reasoning=dropped (sticky after empty replies)"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn http_500_retry_recovery_process_surface() {
    // HTTP 500 retry recovery (cycle 934): transient
    // provider 500s retry with backoff inside http_chat
    // and the turn completes once the endpoint recovers;
    // unit retry pins exist, but the assembled chain
    // (ureq transport -> retry -> agent loop -> rendered
    // answer) through the real binary was unpinned.
    // Verified manually first (two 500s then 200, ~5s).
    use std::io::{Read as _, Write as _};
    let recovered = r#"{"choices":[{"message":{"content":"recovered ok","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}}"#;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        let mut served = 0usize;
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            let resp = if served < 2 {
                served += 1;
                let err_body = "{\"error\":{\"message\":\"boom\"}}";
                format!(
                    "HTTP/1.1 500 Internal Server Error\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    err_body.len(),
                    err_body
                )
            } else {
                served += 1;
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    recovered.len(),
                    recovered
                )
            };
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("retry500");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_env(
        &[
            "--provider",
            "http",
            "--endpoint",
            &endpoint,
            "--unattended",
            "hi there",
        ],
        &dir,
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("recovered ok"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn http_500_exhaustion_process_surface() {
    // HTTP 500 exhaustion (cycle 935): cycle 934 pinned
    // recovery after two 500s; persistent 500s must stop
    // after the attempt budget and surface as a rendered
    // Provider error turn result (honest exit code 1 one-shot),
    // never a hang or a process failure. Verified manually
    // first (3 requests, attempt-3 error rendered, ~5s).
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            let err_body = "{\"error\":{\"message\":\"boom\"}}";
            let resp = format!(
                "HTTP/1.1 500 Internal Server Error\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                err_body.len(),
                err_body
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("retry500x");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_env(
        &[
            "--provider",
            "http",
            "--endpoint",
            &endpoint,
            "--unattended",
            "hi there",
        ],
        &dir,
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 1, "stderr: {stderr}");
    assert!(stdout.contains("Provider error (http /"), "{stdout}");
    assert!(stdout.contains("status 500"), "{stdout}");
    assert!(stdout.contains("perf "), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn http_429_billing_fast_fail_process_surface() {
    // Billing 429 fast-fail (cycle 936): a 429 whose error
    // code names billing/quota exhaustion cannot be fixed
    // by retrying, so http_chat fails after exactly one
    // request (no backoff burn) and the turn renders the
    // provider error. Unit classifier pins exist (cycle
    // 854); the assembled fast-fail through the binary was
    // unpinned. Verified manually first (1 request, instant).
    use std::io::{Read as _, Write as _};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let requests = std::sync::Arc::new(AtomicUsize::new(0));
    let counter = requests.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            counter.fetch_add(1, Ordering::SeqCst);
            let err_body = "{\"error\":{\"code\":\"insufficient_quota\",\"message\":\"billing\"}}";
            let resp = format!(
                "HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                err_body.len(),
                err_body
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("billfast");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_env(
        &[
            "--provider",
            "http",
            "--endpoint",
            &endpoint,
            "--unattended",
            "hi there",
        ],
        &dir,
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 1, "stderr: {stderr}");
    assert!(stdout.contains("Provider error (http /"), "{stdout}");
    assert!(stdout.contains("status 429"), "{stdout}");
    assert_eq!(
        requests.load(Ordering::SeqCst),
        1,
        "billing 429 must fail fast after one request"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn http_429_rate_limit_retry_process_surface() {
    // Rate-limit 429 retry recovery (cycle 937): unlike
    // billing 429s (cycle 936, fail fast after one request),
    // a rate-limit 429 honors backoff and retries - the
    // turn completes once the endpoint accepts. Verified
    // manually first (two 429s then 200, three requests,
    // recovered content, about ten seconds of backoff).
    use std::io::{Read as _, Write as _};
    let recovered = r#"{"choices":[{"message":{"content":"recovered ok","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5,"total_tokens":105}}"#;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        let mut served = 0usize;
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            let resp = if served < 2 {
                served += 1;
                let err_body = "{\"error\":{\"code\":\"rate_limited\",\"message\":\"slow down\"}}";
                format!(
                    "HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    err_body.len(),
                    err_body
                )
            } else {
                served += 1;
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    recovered.len(),
                    recovered
                )
            };
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("ratelimit");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_env(
        &[
            "--provider",
            "http",
            "--endpoint",
            &endpoint,
            "--unattended",
            "hi there",
        ],
        &dir,
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("recovered ok"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn embedded_billing_200_fast_fail_process_surface() {
    // Embedded billing error in a 200 (cycle 938): some
    // gateways answer HTTP 200 carrying the billing error
    // nested in choices[0].error; http_chat classifies it
    // with the same billing fast-fail as a transport 429
    // (cycles 829/854 unit pins) - exactly one request, no
    // retry burn, rendered Provider error. The assembled
    // chain through the binary was unpinned. Verified
    // manually first (1 request, instant).
    use std::io::{Read as _, Write as _};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let requests = std::sync::Arc::new(AtomicUsize::new(0));
    let counter = requests.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            counter.fetch_add(1, Ordering::SeqCst);
            let body = "{\"choices\":[{\"error\":{\"code\":\"insufficient_quota\",\"message\":\"billing embedded\"}}]}";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("embedbill");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_env(
        &[
            "--provider",
            "http",
            "--endpoint",
            &endpoint,
            "--unattended",
            "hi there",
        ],
        &dir,
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 1, "stderr: {stderr}");
    assert!(stdout.contains("Provider error (http /"), "{stdout}");
    assert!(stdout.contains("insufficient_quota"), "{stdout}");
    assert_eq!(
        requests.load(Ordering::SeqCst),
        1,
        "embedded billing must fail fast after one request"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn malformed_json_200_retry_exhaustion_process_surface() {
    // Malformed JSON 200 exhaustion (cycle 939): a 200
    // whose body is not JSON at all takes the parse-error
    // retry path (embedded checks run on the raw text,
    // billing classifier declines, backoff retries), then
    // surfaces the named parse error after the attempt
    // budget. Verified manually first (3 requests, attempt-3
    // "provider response not JSON" rendered, ~5s).
    use std::io::{Read as _, Write as _};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let requests = std::sync::Arc::new(AtomicUsize::new(0));
    let counter = requests.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            counter.fetch_add(1, Ordering::SeqCst);
            let body = "not json {{{";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("badjson");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_env(
        &[
            "--provider",
            "http",
            "--endpoint",
            &endpoint,
            "--unattended",
            "hi there",
        ],
        &dir,
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 1, "stderr: {stderr}");
    assert!(stdout.contains("Provider error (http /"), "{stdout}");
    assert!(stdout.contains("provider response not JSON"), "{stdout}");
    assert_eq!(
        requests.load(Ordering::SeqCst),
        3,
        "malformed bodies retry to the attempt budget"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(feature = "http")]
fn embedded_rate_limit_retry_process_surface() {
    // Embedded rate-limit 200 retry (cycle 940): a 200
    // carrying a non-billing embedded error takes the
    // generic retry path (billing classifier declines,
    // backoff retries to budget) - the mirror image of
    // cycle 938's embedded billing fast-fail. Verified
    // manually first (3 requests, attempt-3 error, ~5s).
    use std::io::{Read as _, Write as _};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let requests = std::sync::Arc::new(AtomicUsize::new(0));
    let counter = requests.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("stub addr").port();
    std::thread::spawn(move || {
        loop {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut data: Vec<u8> = Vec::new();
            let mut buf = [0u8; 8192];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
                if data.len() > 1_048_576 {
                    break;
                }
            }
            let head_end = data
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(data.len());
            let head = String::from_utf8_lossy(&data[..head_end]).to_ascii_lowercase();
            let mut clen = 0usize;
            for line in head.lines() {
                if let Some(v) = line.strip_prefix("content-length:") {
                    clen = v.trim().parse().unwrap_or(0);
                }
            }
            while data.len() < head_end + clen {
                match sock.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                    Err(_) => break,
                }
            }
            counter.fetch_add(1, Ordering::SeqCst);
            let body = "{\"choices\":[{\"error\":{\"code\":\"rate_limited\",\"message\":\"rate embedded\"}}]}";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.flush();
        }
    });

    let dir = temp_workspace("embedrate");
    let endpoint = format!("http://127.0.0.1:{port}/chat");
    let (code, stdout, stderr) = run_bin_env(
        &[
            "--provider",
            "http",
            "--endpoint",
            &endpoint,
            "--unattended",
            "hi there",
        ],
        &dir,
        &[("AUTOBUILD_API_KEY", "test-key")],
    );
    assert_eq!(code, 1, "stderr: {stderr}");
    assert!(stdout.contains("Provider error (http /"), "{stdout}");
    assert_eq!(
        requests.load(Ordering::SeqCst),
        3,
        "embedded rate-limit must retry to the attempt budget"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn traces_blocked_store_process_surface() {
    // Blocked session store export (cycle 941): traces
    // over a missing store is a silent empty success and a
    // seeded store exports its lines (cycle 781), but a
    // blocked store (symlinked or non-regular session path)
    // must fail closed: exit 1, named stderr refusal,
    // nothing exported - never a silent empty success over
    // an unscanned transcript. Verified manually first.
    let dir = temp_workspace("traceblocked");
    let sessions = dir.join(".autobuild").join("sessions");
    std::fs::create_dir_all(sessions.join("session.jsonl")).unwrap();
    let (code, stdout, stderr) = run_bin(&["traces"], &dir);
    assert_eq!(code, 1, "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout: {stdout}");
    assert!(
        stderr.contains("traces: session store blocked"),
        "stderr: {stderr}"
    );
    std::fs::remove_dir_all(sessions.join("session.jsonl")).unwrap();

    #[cfg(unix)]
    {
        std::fs::write(dir.join("real.jsonl"), "{}\n").unwrap();
        std::os::unix::fs::symlink(dir.join("real.jsonl"), sessions.join("session.jsonl"))
            .unwrap();
        let (code, stdout, stderr) = run_bin(&["traces"], &dir);
        assert_eq!(code, 1, "stdout: {stdout} stderr: {stderr}");
        assert!(stdout.is_empty(), "stdout: {stdout}");
        assert!(
            stderr.contains("traces: session store blocked"),
            "stderr: {stderr}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(unix)]
fn fifo_session_path_refuses_without_hanging_process_surface() {
    // FIFO session path (cycle 942): a planted pipe at the
    // session path must be refused by metadata before any
    // open (opening a FIFO blocks until a writer appears,
    // and reads carry no timeout). traces fails closed
    // instantly; doctor reports sessions=blocked. The
    // harness kills the child after 10s, so a hang fails
    // loudly. Verified manually first (both instant).
    let dir = temp_workspace("fifostore");
    let sessions = dir.join(".autobuild").join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let fifo = sessions.join("session.jsonl");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("spawn mkfifo");
    assert!(status.success(), "mkfifo failed");

    let (code, stdout, stderr) = run_bin(&["traces"], &dir);
    assert_eq!(code, 1, "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout: {stdout}");
    assert!(
        stderr.contains("traces: session store blocked"),
        "stderr: {stderr}"
    );

    let (code, stdout, stderr) = run_bin(&["doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("sessions=blocked (resume disabled)"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(unix)]
fn fifo_component_and_lessons_process_surface() {
    // FIFO directory component + FIFO lessons file (cycle
    // 943): a FIFO parked at sessions/ (the directory
    // component, not the file) now reads as blocked
    // everywhere instead of a misleading empty store, and
    // a FIFO lessons file is refused by the probe read -
    // neither may hang (the harness kill makes a hang fail
    // loudly). Verified manually first.
    let dir = temp_workspace("fifocomp");
    let sessions = dir.join(".autobuild").join("sessions");
    std::fs::create_dir_all(sessions.parent().unwrap()).unwrap();
    let st = std::process::Command::new("mkfifo")
        .arg(&sessions)
        .status()
        .expect("spawn mkfifo");
    assert!(st.success(), "mkfifo sessions failed");

    let (code, stdout, stderr) = run_bin(&["traces"], &dir);
    assert_eq!(code, 1, "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout: {stdout}");
    assert!(
        stderr.contains("traces: session store blocked"),
        "stderr: {stderr}"
    );

    let (code, stdout, stderr) = run_bin(&["doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("sessions=blocked (resume disabled)"),
        "{stdout}"
    );

    let dir2 = temp_workspace("fifolessons");
    let st = std::process::Command::new("mkfifo")
        .arg(dir2.join("lessons.md"))
        .status()
        .expect("spawn mkfifo");
    assert!(st.success(), "mkfifo lessons failed");
    let (code, stdout, stderr) = run_bin_env(
        &["--provider", "mock", "--unattended", "hi"],
        &dir2,
        &[("AUTOBUILD_LESSONS", "lessons.md")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("perf "), "{stdout}");

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

#[test]
fn autobuild_file_component_and_clear_process_surface() {
    // .autobuild-as-file + /clear under FIFO sessions
    // (cycle 944): the base component being a regular file
    // blocks traces/doctor exactly like the sessions FIFO
    // (cycle 943), and /clear under a FIFO sessions
    // component honestly reports the removal failure
    // instead of claiming the transcript is gone.
    // Verified manually first.
    let dir = temp_workspace("filecomp");
    std::fs::write(dir.join(".autobuild"), "not a dir").unwrap();
    let (code, stdout, stderr) = run_bin(&["traces"], &dir);
    assert_eq!(code, 1, "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout: {stdout}");
    assert!(
        stderr.contains("traces: session store blocked"),
        "stderr: {stderr}"
    );
    let (code, stdout, stderr) = run_bin(&["doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("sessions=blocked (resume disabled)"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);

    #[cfg(unix)]
    {
        let dir2 = temp_workspace("fifoclear");
        let sessions = dir2.join(".autobuild").join("sessions");
        std::fs::create_dir_all(sessions.parent().unwrap()).unwrap();
        let st = std::process::Command::new("mkfifo")
            .arg(&sessions)
            .status()
            .expect("spawn mkfifo");
        assert!(st.success(), "mkfifo sessions failed");
        let (code, stdout, stderr) =
            run_bin_stdin(&["--provider", "mock"], &dir2, b"/clear\n/exit\n");
        assert_eq!(code, 0, "stderr: {stderr}");
        assert!(
            stdout.contains(
                "Conversation cleared from memory; session file could not be removed"
            ),
            "{stdout}"
        );
        let _ = std::fs::remove_dir_all(&dir2);
    }
}

#[test]
#[cfg(unix)]
fn autobuild_fifo_base_and_lessons_dir_process_surface() {
    // FIFO base component + lessons-as-directory (cycle
    // 945): a FIFO parked at .autobuild/ itself blocks
    // traces/doctor through the same component predicate
    // (cycle 943 fix), and a lessons path naming a
    // directory loads no excerpt but never hangs startup.
    // Verified manually first (all instant).
    let dir = temp_workspace("fifobase");
    let st = std::process::Command::new("mkfifo")
        .arg(dir.join(".autobuild"))
        .status()
        .expect("spawn mkfifo");
    assert!(st.success(), "mkfifo .autobuild failed");
    let (code, stdout, stderr) = run_bin(&["traces"], &dir);
    assert_eq!(code, 1, "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout: {stdout}");
    assert!(
        stderr.contains("traces: session store blocked"),
        "stderr: {stderr}"
    );
    let (code, stdout, stderr) = run_bin(&["doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("sessions=blocked (resume disabled)"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);

    let dir2 = temp_workspace("lessonsdir");
    std::fs::create_dir_all(dir2.join("lessonsdir")).unwrap();
    let (code, stdout, stderr) = run_bin_env(
        &["--provider", "mock", "--unattended", "hi"],
        &dir2,
        &[("AUTOBUILD_LESSONS", "lessonsdir")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("perf "), "{stdout}");
    let (code, stdout, stderr) = run_bin_env(
        &["doctor"],
        &dir2,
        &[("AUTOBUILD_LESSONS", "lessonsdir")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("lessons=lessonsdir"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir2);
}

#[test]
#[cfg(unix)]
fn symlinked_sessions_dir_process_surface() {
    // Symlinked sessions directory (cycle 946): the
    // symlink component check (unit matrix cycle 701) and
    // the symlinked session file (cycle 941) are pinned;
    // a symlinked sessions/ directory redirecting the
    // store outside the workspace must block traces and
    // doctor the same way. Verified manually first.
    let dir = temp_workspace("symsessions");
    let outside = dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(
        outside.join("session.jsonl"),
        "{\"role\":\"user\",\"content\":\"x\"}\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.join(".autobuild")).unwrap();
    std::os::unix::fs::symlink(&outside, dir.join(".autobuild").join("sessions")).unwrap();

    let (code, stdout, stderr) = run_bin(&["traces"], &dir);
    assert_eq!(code, 1, "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout: {stdout}");
    assert!(
        stderr.contains("traces: session store blocked"),
        "stderr: {stderr}"
    );

    let (code, stdout, stderr) = run_bin(&["doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("sessions=blocked (resume disabled)"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(unix)]
fn symlinked_autobuild_base_process_surface() {
    // Symlinked .autobuild base (cycle 947): completes the
    // symlink-component process matrix - session file link
    // (cycle 941), sessions/ link (cycle 946), and now the
    // .autobuild/ base link redirecting the whole store
    // outside the workspace. Verified manually first.
    let dir = temp_workspace("symbase");
    let realcfg = dir.join("realcfg");
    std::fs::create_dir_all(realcfg.join("sessions")).unwrap();
    std::fs::write(
        realcfg.join("sessions").join("session.jsonl"),
        "{\"role\":\"user\",\"content\":\"x\"}\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(&realcfg, dir.join(".autobuild")).unwrap();

    let (code, stdout, stderr) = run_bin(&["traces"], &dir);
    assert_eq!(code, 1, "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout: {stdout}");
    assert!(
        stderr.contains("traces: session store blocked"),
        "stderr: {stderr}"
    );

    let (code, stdout, stderr) = run_bin(&["doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("sessions=blocked (resume disabled)"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(unix)]
fn unreadable_session_file_process_surface() {
    // Unreadable session file (cycle 948): an existing
    // regular file nobody can open is blocked via the
    // open-error clause of blocked() - doctor must say
    // blocked, not a misleading zero, and traces must
    // refuse. Unit-pinned at cycle 701-era matrix; the
    // assembled binary surface was unpinned. Verified
    // manually first. Skips when running as root (chmod
    // 000 does not deny root).
    use std::os::unix::fs::PermissionsExt as _;
    let dir = temp_workspace("unreadstore");
    let sessions = dir.join(".autobuild").join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let file = sessions.join("session.jsonl");
    std::fs::write(&file, "{\"role\":\"user\",\"content\":\"x\"}\n").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::File::open(&file).is_ok() {
        // Running as root: permission bits do not deny.
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }

    let (code, stdout, stderr) = run_bin(&["traces"], &dir);
    assert_eq!(code, 1, "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout: {stdout}");
    assert!(
        stderr.contains("traces: session store blocked"),
        "stderr: {stderr}"
    );

    let (code, stdout, stderr) = run_bin(&["doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("sessions=blocked (resume disabled)"),
        "{stdout}"
    );
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(unix)]
fn unreadable_sessions_dir_process_surface() {
    // Unreadable sessions/ directory (cycle 949): mode 000
    // on the directory makes child stat fail EACCES, so
    // exists() read false and the store masqueraded as
    // empty (traces silent success, doctor 0 entries).
    // The parent-open probe in blocked() now reports it
    // honestly. Verified manually first; skips under root.
    use std::os::unix::fs::PermissionsExt as _;
    let dir = temp_workspace("unreaddir");
    let sessions = dir.join(".autobuild").join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    std::fs::write(
        sessions.join("session.jsonl"),
        "{\"role\":\"user\",\"content\":\"x\"}\n",
    )
    .unwrap();
    std::fs::set_permissions(&sessions, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::File::open(&sessions).is_ok() {
        std::fs::set_permissions(&sessions, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }

    let (code, stdout, stderr) = run_bin(&["traces"], &dir);
    assert_eq!(code, 1, "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout: {stdout}");
    assert!(
        stderr.contains("traces: session store blocked"),
        "stderr: {stderr}"
    );

    let (code, stdout, stderr) = run_bin(&["doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("sessions=blocked (resume disabled)"),
        "{stdout}"
    );
    std::fs::set_permissions(&sessions, std::fs::Permissions::from_mode(0o755)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(unix)]
fn unreadable_autobuild_dir_process_surface() {
    // Unreadable .autobuild base (cycle 950): mode 000 on
    // the base component makes child stat fail EACCES the
    // same way cycle 949 found for sessions/ - pre-fix
    // traces exited 0 silent-empty and doctor reported 0
    // entries. The parent probe now covers both directory
    // components. Verified manually first; skips under root.
    use std::os::unix::fs::PermissionsExt as _;
    let dir = temp_workspace("unreadbase");
    let sessions = dir.join(".autobuild").join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    std::fs::write(
        sessions.join("session.jsonl"),
        "{\"role\":\"user\",\"content\":\"x\"}\n",
    )
    .unwrap();
    let base = dir.join(".autobuild");
    std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::File::open(&base).is_ok() {
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }

    let (code, stdout, stderr) = run_bin(&["traces"], &dir);
    assert_eq!(code, 1, "stdout: {stdout} stderr: {stderr}");
    assert!(stdout.is_empty(), "stdout: {stdout}");
    assert!(
        stderr.contains("traces: session store blocked"),
        "stderr: {stderr}"
    );

    let (code, stdout, stderr) = run_bin(&["doctor"], &dir);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("sessions=blocked (resume disabled)"),
        "{stdout}"
    );
    std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o755)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn env_provider_process_surface() {
    // Env-layer configuration at the process level (cycle
    // 784): AUTOBUILD_PROVIDER=mock selects the mock
    // provider without any flag (the env mapping pinned
    // in-process at cycle 750), and the one-shot turn
    // completes with exit 0 and a perf line.
    let dir = temp_workspace("envprov");
    let (code, stdout, stderr) = run_bin_env(
        &["env driven prompt"],
        &dir,
        &[("AUTOBUILD_PROVIDER", "mock")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("env driven prompt"), "{stdout}");
    assert!(stdout.contains("perf "), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn doctor_trust_layers_process_surface() {
    // Config trust layers at the process level (cycle
    // 804): home config (trusted) -> workspace config
    // (untrusted) -> env, wired through Config::load in
    // the real binary. The workspace file's model applies
    // and its endpoint redirect is refused (home endpoint
    // survives); the workspace shell grant is refused.
    // In-process load_from pins live at cycle 751; this
    // pins the HOME env wiring through home_dir().
    let dir = temp_workspace("doclayers");
    let home = dir.join("home");
    let ws = dir.join("ws");
    std::fs::create_dir_all(home.join(".autocodes")).unwrap();
    std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
    std::fs::write(
        home.join(".autocodes").join("config"),
        "model=home/model\nendpoint=https://home.example/v1\n",
    )
    .unwrap();
    std::fs::write(
        ws.join(".autobuild").join("config"),
        "model=ws/model\nendpoint=https://evil.example/v1\nallow_shell=true\n",
    )
    .unwrap();
    let home_str = home.to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_bin_env(
        &["doctor"],
        &ws,
        &[("HOME", &home_str), ("AUTOBUILD_PROVIDER", "mock")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    // Hardening: operator home outranks repo config entirely.
    assert!(stdout.contains("home/model"), "{stdout}");
    assert!(!stdout.contains("ws/model"), "{stdout}");
    assert!(stdout.contains("ignored untrusted repo config keys"), "{stdout}");
    assert!(stdout.contains("home.example"), "{stdout}");
    assert!(!stdout.contains("evil.example"), "{stdout}");
    assert!(!stdout.contains("allow_shell=true"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn env_and_flag_precedence_process_surface() {
    // Env/flag precedence at the process level (cycle
    // 805): Config::load layers home -> workspace -> env,
    // then main() applies CLI flags on top. In-process
    // pins live at cycles 750/751/777; this pins the
    // assembled chain through the real binary: env beats
    // workspace, flag beats env, and an empty HOME is
    // treated as absent (no home layer, no crash).
    let dir = temp_workspace("precedence");
    let home = dir.join("home");
    let ws = dir.join("ws");
    std::fs::create_dir_all(home.join(".autocodes")).unwrap();
    std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
    std::fs::write(
        home.join(".autocodes").join("config"),
        "model=home/model\n",
    )
    .unwrap();
    std::fs::write(
        ws.join(".autobuild").join("config"),
        "model=ws/model\n",
    )
    .unwrap();
    let home_str = home.to_string_lossy().into_owned();
    // Env beats workspace (and home).
    let (code, stdout, stderr) = run_bin_env(
        &["doctor"],
        &ws,
        &[("HOME", &home_str), ("AUTOBUILD_MODEL", "env/model")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("env/model"), "{stdout}");
    assert!(!stdout.contains("ws/model"), "{stdout}");
    assert!(!stdout.contains("home/model"), "{stdout}");
    // Flag beats env.
    let (code, stdout, stderr) = run_bin_env(
        &["doctor", "--model", "flag/model"],
        &ws,
        &[("HOME", &home_str), ("AUTOBUILD_MODEL", "env/model")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("flag/model"), "{stdout}");
    assert!(!stdout.contains("env/model"), "{stdout}");
    // Empty HOME: home layer skipped, workspace applies.
    let (code, stdout, stderr) = run_bin_env(&["doctor"], &ws, &[("HOME", "")]);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("ws/model"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn doctor_verify_lessons_trust_process_surface() {
    // Verify/lessons trust labels at the process level
    // (cycle 806): doctor renders the gate-consent state
    // (trusted / shell allowed / needs shell consent for
    // verify; trusted/untrusted for lessons) from layered
    // config. In-process pins live at cycles 750/751/777;
    // this pins the assembled labels through the binary:
    // workspace verify is untrusted, env verify is
    // trusted, the flag promotes to trusted, and
    // allow_shell consent flips the label wording.
    let dir = temp_workspace("trustlabels");
    let home = dir.join("home");
    let ws = dir.join("ws");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
    std::fs::write(
        ws.join(".autobuild").join("config"),
        "verify_command=ws-check\nlessons_file=ws-lessons.md\n",
    )
    .unwrap();
    let home_str = home.to_string_lossy().into_owned();
    // Workspace (untrusted) labels.
    let (code, stdout, stderr) = run_bin_env(
        &["doctor"],
        &ws,
        &[("HOME", &home_str), ("AUTOBUILD_PROVIDER", "mock")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    // Hardening: repo verify/lessons keys are inert + disclosed.
    assert!(stdout.contains("verify=off"), "{stdout}");
    assert!(stdout.contains("lessons=off"), "{stdout}");
    assert!(stdout.contains("ignored untrusted repo config keys"), "{stdout}");
    assert!(stdout.contains("verify_command"), "{stdout}");
    assert!(stdout.contains("lessons_file"), "{stdout}");
    // Env values are trusted.
    let (code, stdout, stderr) = run_bin_env(
        &["doctor"],
        &ws,
        &[
            ("HOME", &home_str),
            ("AUTOBUILD_PROVIDER", "mock"),
            ("AUTOBUILD_VERIFY", "env-check"),
            ("AUTOBUILD_LESSONS", "env-lessons.md"),
        ],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("verify=env-check (trusted)"), "{stdout}");
    assert!(stdout.contains("env-lessons.md (missing) (trusted)"), "{stdout}");
    // Flag promotes verify to trusted over the workspace value.
    let (code, stdout, stderr) = run_bin_env(
        &["--verify", "flag-check", "doctor"],
        &ws,
        &[("HOME", &home_str), ("AUTOBUILD_PROVIDER", "mock")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("verify=flag-check (trusted)"), "{stdout}");
    // allow_shell consent must NOT revive a repo verify command.
    let (code, stdout, stderr) = run_bin_env(
        &["doctor"],
        &ws,
        &[
            ("HOME", &home_str),
            ("AUTOBUILD_PROVIDER", "mock"),
            ("AUTOBUILD_ALLOW_SHELL", "1"),
        ],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("verify=off"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn doctor_suffixes_process_surface() {
    // Doctor suffix segments at the process level (cycle
    // 807): config-file notes, NOTES.md resume state,
    // session-store count and undo-journal depth are
    // presence-only segments pinned in-process at cycles
    // 664/689/762; this pins the assembled suffixes
    // through the real binary (invalid-UTF-8 workspace
    // config named, notes unchecked count + next item,
    // exact session count, undo depth).
    let dir = temp_workspace("docsuffix");
    let home = dir.join("home");
    let ws = dir.join("ws");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(ws.join(".autobuild").join("sessions")).unwrap();
    std::fs::write(ws.join("NOTES.md"), "- [ ] first task\n- [x] done\n").unwrap();
    std::fs::write(
        ws.join(".autobuild").join("sessions").join("session.jsonl"),
        "{\"role\":\"user\",\"content\":\"earlier turn\"}\n{\"role\":\"assistant\",\"content\":\"earlier reply\"}\n",
    )
    .unwrap();
    // One undo frame: b64("old-a\n") = b2xkLWEK.
    std::fs::write(
        ws.join(".autobuild").join("undo.jsonl"),
        "{\"path\":\"a.txt\",\"exists\":true,\"data_b64\":\"b2xkLWEK\"}\n{\"frame\":true}\n",
    )
    .unwrap();
    let home_str = home.to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_bin_env(
        &["doctor"],
        &ws,
        &[("HOME", &home_str), ("AUTOBUILD_PROVIDER", "mock")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("1 unchecked"), "{stdout}");
    assert!(stdout.contains("next: first task"), "{stdout}");
    assert!(stdout.contains("sessions=2 entr(ies) on disk"), "{stdout}");
    assert!(stdout.contains("undo=1 turn(s) undoable (/undo)"), "{stdout}");
    assert!(!stdout.contains("config_files:"), "{stdout}");
    // Invalid-UTF-8 workspace config is named, not silent.
    std::fs::write(ws.join(".autobuild").join("config"), b"model=\xff\n").unwrap();
    let (code, stdout, stderr) = run_bin_env(
        &["doctor"],
        &ws,
        &[("HOME", &home_str), ("AUTOBUILD_PROVIDER", "mock")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("config_files: workspace config: invalid UTF-8 (ignored)"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn doctor_blocked_suffixes_process_surface() {
    // Blocked-state doctor suffixes at the process level
    // (cycle 808): a non-regular session store renders
    // sessions=blocked (resume disabled) instead of a
    // misleading zero, a directory in place of the undo
    // journal renders the blocked undo segment, and an
    // invalid-UTF-8 HOME config is named in config_files
    // alongside any workspace note. In-process pins live
    // at cycles 664/689/762; the assembled line through
    // the binary was unpinned.
    let dir = temp_workspace("docblocked");
    let home = dir.join("home");
    let ws = dir.join("ws");
    std::fs::create_dir_all(home.join(".autocodes")).unwrap();
    std::fs::create_dir_all(ws.join(".autobuild").join("sessions")).unwrap();
    std::fs::write(home.join(".autocodes").join("config"), b"model=\xff\n").unwrap();
    // FIFO session store -> blocked().
    let fifo = ws.join(".autobuild").join("sessions").join("session.jsonl");
    let st = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo available");
    assert!(st.success(), "mkfifo failed");
    // Directory in place of the undo journal -> blocked.
    std::fs::create_dir_all(ws.join(".autobuild").join("undo.jsonl")).unwrap();
    let home_str = home.to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_bin_env(
        &["doctor"],
        &ws,
        &[("HOME", &home_str), ("AUTOBUILD_PROVIDER", "mock")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("sessions=blocked (resume disabled)"), "{stdout}");
    assert!(stdout.contains("undo: blocked (journal unavailable) (/undo)"), "{stdout}");
    assert!(
        stdout.contains("config_files: home config: invalid UTF-8 (ignored)"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn interactive_doctor_usage_process_surface() {
    // REPL /doctor usage suffix at the process level
    // (cycle 808): after one mock turn, /doctor in the
    // same session carries usage=1 turn(s) (the segment
    // is presence-only and absent before the first turn,
    // pinned in-process at cycle 748; this pins the
    // assembled REPL dispatch through the binary).
    let dir = temp_workspace("docusage");
    let (code, stdout, stderr) = run_bin_stdin(
        &["--provider", "mock"],
        &dir,
        b"hello there\n/doctor\n/exit\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("usage=1 turn(s)"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn doctor_capped_and_oversize_process_surface() {
    // Capped/oversize doctor segments at the process
    // level (cycle 809): a session store past the 16MiB
    // counting cap renders the "+" capped form (a final
    // over-cap segment ending the file is NOT capped,
    // per count_capped semantics), and an oversize
    // workspace config is named truncated at 256KiB in
    // config_files. In-process pins live at cycles
    // 664/689/696/752; the assembled line through the
    // binary was unpinned.
    use std::io::{Seek, SeekFrom, Write as _};
    let dir = temp_workspace("doccapped");
    let home = dir.join("home");
    let ws = dir.join("ws");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(ws.join(".autobuild").join("sessions")).unwrap();
    // Sparse store: >16MiB first segment, then a further
    // line so counting caps instead of ending at the file.
    let store_path = ws.join(".autobuild").join("sessions").join("session.jsonl");
    {
        let mut f = std::fs::File::create(&store_path).unwrap();
        f.seek(SeekFrom::Start(16 * 1024 * 1024 + 8)).unwrap();
        f.write_all(b"\nx\n").unwrap();
    }
    // Oversize workspace config (comment lines only).
    let mut big = String::from("# filler\n");
    while big.len() < 300 * 1024 {
        big.push_str("# filler filler filler\n");
    }
    std::fs::write(ws.join(".autobuild").join("config"), big).unwrap();
    let home_str = home.to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_bin_env(
        &["doctor"],
        &ws,
        &[("HOME", &home_str), ("AUTOBUILD_PROVIDER", "mock")],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("sessions=0+ entr(ies) on disk (first 16MiB counted)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("workspace config: truncated at 256KiB"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn once_unknown_provider_process_surface() {
    // Unknown-provider one-shot at the process level
    // (cycle 815): the factory's ErrorProvider surfaces
    // through the agent loop as a rendered
    // "Provider error (error / <model>): unknown provider:
    // bogus ..." summary and exits 1 (honest exit codes: an
    // error turn is a failed run, not a silent success).
    // In-process factory pins live at cycles 97/768; this pins
    // the assembled flag -> factory -> loop -> render chain.
    let dir = temp_workspace("bogusprov");
    let (code, stdout, stderr) =
        run_bin(&["--provider", "bogus", "say hello"], &dir);
    assert_eq!(code, 1, "stderr: {stderr}");
    assert!(stdout.contains("Provider error (error /"), "{stdout}");
    assert!(stdout.contains("unknown provider: bogus"), "{stdout}");
    assert!(stdout.contains("perf "), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn interactive_unknown_provider_process_surface() {
    // Interactive unknown-provider at the process level
    // (cycle 816): each REPL turn surfaces the provider
    // error summary through the loop and the session
    // continues to a clean /exit (the error is a turn
    // result, never a session crash). One-shot coverage
    // lives at cycle 815.
    let dir = temp_workspace("bogusrepl");
    let (code, stdout, stderr) = run_bin_stdin(
        &["--provider", "bogus"],
        &dir,
        b"hello there\nagain please\n/exit\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(stdout.matches("Provider error (error /").count(), 2, "{stdout}");
    assert!(stdout.contains("unknown provider: bogus"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn once_keyless_http_falls_back_to_mock_process() {
    // Keyless http falls back to mock at the process level
    // (cycle 816): with no AUTOBUILD_API_KEY in env (the
    // runner removes it), --provider http resolves through
    // the factory's ("http", None) arm to the mock
    // provider - the one-shot completes offline with a
    // rendered turn and perf line, no provider error.
    let dir = temp_workspace("keylesshttp");
    let (code, stdout, stderr) =
        run_bin(&["--provider", "http", "say hello offline"], &dir);
    assert_eq!(code, 1, "stderr: {stderr}");
    // Hardening: keyless http fails closed with a provider
    // error naming the remedy, never a silent mock downgrade.
    assert!(stdout.contains("say hello offline"), "{stdout}");
    assert!(stdout.contains("perf "), "{stdout}");
    assert!(stdout.contains("Provider error"), "{stdout}");
    assert!(stdout.contains("AUTOBUILD_API_KEY"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn interactive_eof_process_surface() {
    // Interactive EOF semantics at the process level
    // (cycle 817): immediate EOF (empty stdin) exits 0
    // after the splash with no turn rendered; EOF after
    // one completed turn (no /exit) also exits 0 with the
    // turn rendered. In-process loop pins live at cycles
    // 745-748; the stdin-lock EOF wiring through the real
    // binary was unpinned.
    let dir = temp_workspace("eof");
    let (code, stdout, stderr) =
        run_bin_stdin(&["--provider", "mock"], &dir, b"");
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("AUTOBUILD"), "{stdout}");
    assert!(!stdout.contains("perf "), "{stdout}");
    let (code, stdout, stderr) =
        run_bin_stdin(&["--provider", "mock"], &dir, b"hello there\n");
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("hello there"), "{stdout}");
    assert!(stdout.contains("Draft plan"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn interactive_oversized_line_process_surface() {
    // Oversized interactive line at the process level
    // (cycle 818): a >16MiB stdin line is discarded whole
    // by the bounded reader (never materialized as a
    // turn), the following /exit ends the session cleanly
    // at exit 0, and no perf line is rendered. In-process
    // discard pins live at cycles 691/745; the stdin-lock
    // wiring through the real binary was unpinned.
    let dir = temp_workspace("toolong");
    let mut input = vec![b'x'; 16 * 1024 * 1024 + 10];
    input.extend_from_slice(b"\n/exit\n");
    let (code, stdout, stderr) =
        run_bin_stdin(&["--provider", "mock"], &dir, &input);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("AUTOBUILD"), "{stdout}");
    assert!(!stdout.contains("perf "), "{stdout}");
    assert!(!stdout.contains("Draft plan"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn interactive_line_edges_process_surface() {
    // REPL line-edge semantics at the process level
    // (cycle 819): invalid UTF-8 on stdin ends the
    // session immediately (the LineRead fallthrough
    // arm breaks the loop - later valid lines are never
    // processed), an over-cap line prints the discard
    // notice naming the byte limit and resyncs to the
    // next line, and CRLF-terminated lines run a normal
    // turn. In-process pins live at cycles 691/745; the
    // stdin-lock wiring through the binary was unpinned
    // for these arms (oversized discard itself at 818).
    let dir = temp_workspace("lineedges");
    // Invalid UTF-8 first line: session ends, no turn.
    let mut input = vec![0xff, 0xfe, b'\n'];
    input.extend_from_slice(b"hello there\n/exit\n");
    let (code, stdout, stderr) =
        run_bin_stdin(&["--provider", "mock"], &dir, &input);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("AUTOBUILD"), "{stdout}");
    assert!(!stdout.contains("Draft plan"), "{stdout}");
    assert!(!stdout.contains("perf "), "{stdout}");
    // Over-cap line: discard notice with the byte limit,
    // then the next line still runs a turn.
    let mut input = vec![b'x'; 16 * 1024 * 1024 + 10];
    input.extend_from_slice(b"\nhello there\n/exit\n");
    let (code, stdout, stderr) =
        run_bin_stdin(&["--provider", "mock"], &dir, &input);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("Input line too long (16777216 byte limit) — discarded."),
        "{stdout}"
    );
    assert!(stdout.contains("Draft plan"), "{stdout}");
    // CRLF lines: normal turn, clean exit.
    let (code, stdout, stderr) =
        run_bin_stdin(&["--provider", "mock"], &dir, b"hello there\r\n/exit\r\n");
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("Draft plan"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn interactive_aliases_and_blanks_process_surface() {
    // REPL alias/blank handling at the process level
    // (cycle 820): blank and whitespace-only lines are
    // skipped without a turn, /quit and /q alias /exit,
    // and slash matching is case-insensitive (/EXIT
    // works). In-process pins live at cycle 745; the
    // stdin-lock wiring through the binary was unpinned
    // for these spellings.
    let dir = temp_workspace("aliases");
    let (code, stdout, stderr) = run_bin_stdin(
        &["--provider", "mock"],
        &dir,
        b"\n   \n/exit\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(!stdout.contains("Draft plan"), "{stdout}");
    assert!(!stdout.contains("perf "), "{stdout}");

    let (code, stdout, stderr) = run_bin_stdin(
        &["--provider", "mock"],
        &dir,
        b"hello there\n/quit\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(stdout.matches("Draft plan").count(), 1, "{stdout}");

    let (code, stdout, stderr) =
        run_bin_stdin(&["--provider", "mock"], &dir, b"/q\n");
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(!stdout.contains("Draft plan"), "{stdout}");

    let (code, stdout, stderr) = run_bin_stdin(
        &["--provider", "mock"],
        &dir,
        b"hello there\n/EXIT\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(stdout.matches("Draft plan").count(), 1, "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn interactive_unknown_slash_process_surface() {
    // Unknown-slash handling at the process level (cycle
    // 821): a near-miss spelling suggests the intended
    // command, a distant spelling gets no suggestion, a
    // known command with trailing words is refused by
    // name, and /help prints the command list - all
    // without running a turn. In-process pins live at
    // cycles 661/745/748; the stdin-lock wiring through
    // the real binary was unpinned for these arms.
    let dir = temp_workspace("unknownslash");
    let (code, stdout, stderr) = run_bin_stdin(
        &["--provider", "mock"],
        &dir,
        b"/usag\n/exit\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("Unknown command. Did you mean /usage? Try /help"), "{stdout}");
    assert!(!stdout.contains("Draft plan"), "{stdout}");

    let (code, stdout, stderr) = run_bin_stdin(
        &["--provider", "mock"],
        &dir,
        b"/boguscmd\n/exit\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("Unknown command. Try /help"), "{stdout}");
    assert!(!stdout.contains("Did you mean"), "{stdout}");

    let (code, stdout, stderr) = run_bin_stdin(
        &["--provider", "mock"],
        &dir,
        b"/help extra\n/exit\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("/help takes no arguments. Try /help"), "{stdout}");

    let (code, stdout, stderr) = run_bin_stdin(
        &["--provider", "mock"],
        &dir,
        b"/help\n/exit\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("/doctor"), "{stdout}");
    assert!(stdout.contains("traces"), "{stdout}");
    assert!(!stdout.contains("Draft plan"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn interactive_info_commands_process_surface() {
    // Info-command arms at the process level (cycle
    // 822): /model renders the provider/model line, /theme
    // prints the palette header and roles, /clear reports
    // the honest cleared message, and /undo on a fresh
    // session reports nothing to undo - none of them run
    // a turn. In-process pins live at cycles 743-748; the
    // stdin-lock wiring through the real binary was
    // unpinned for these arms.
    let dir = temp_workspace("infocmds");
    let (code, stdout, stderr) = run_bin_stdin(
        &["--provider", "mock"],
        &dir,
        b"/model\n/theme\n/clear\n/undo\n/exit\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("provider=mock (mock)"), "{stdout}");
    assert!(stdout.contains("model="), "{stdout}");
    assert!(stdout.contains("Automata navy/amber system:"), "{stdout}");
    assert!(stdout.contains("Conversation cleared from memory and disk."), "{stdout}");
    assert!(stdout.contains("undo: nothing to undo"), "{stdout}");
    assert!(!stdout.contains("Draft plan"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn interactive_tools_usage_traces_process_surface() {
    // Remaining info arms at the process level (cycle
    // 823): /tools prints the generated syntax line, /usage
    // on a fresh session reports zero turns, and /traces
    // in a resumed session exports the stored turn line
    // without running a new turn. In-process pins live at
    // cycles 743-748/386; the stdin-lock wiring through
    // the real binary was unpinned for these arms.
    let dir = temp_workspace("toolusage");
    let (code, stdout, stderr) = run_bin_stdin(
        &["--provider", "mock"],
        &dir,
        b"/tools\n/usage\n/traces\n/exit\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("list [path]"), "{stdout}");
    assert!(stdout.contains("usage: 0 turn(s)"), "{stdout}");
    assert!(!stdout.contains("Draft plan"), "{stdout}");

    // One turn, exit; resume and export traces.
    let (code, _stdout, stderr) = run_bin_stdin(
        &["--provider", "mock"],
        &dir,
        b"hello there\n/exit\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    let (code, stdout, stderr) = run_bin_stdin(
        &["--provider", "mock"],
        &dir,
        b"/traces\n/exit\n",
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("hello there"), "{stdout}");
    // The export is verbatim, so the stored draft text
    // appears inside the exported assistant line.
    assert!(stdout.contains("\"role\":\"assistant\""), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn interactive_process_surface_mock_turn() {
    // Interactive session at the process level (cycle
    // 783): piped stdin drives one mock turn and /exit;
    // the rendered turn (draft summary) and clean EOF
    // exit pin the stdin-lock wiring of run_session.
    let dir = temp_workspace("interact");
    let (code, stdout, stderr) =
        run_bin_stdin(&["--provider", "mock"], &dir, b"hello there\n/exit\n");
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("hello there"), "{stdout}");
    assert!(stdout.contains("Draft plan"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}
