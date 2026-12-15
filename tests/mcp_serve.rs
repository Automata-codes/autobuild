//! Process-level pin for the `mcp-serve` subcommand
//! (cycle 781): the stdio server path (binary spawn,
//! stdin/stdout wiring, EOF shutdown, trace env) had only
//! in-process serve_io coverage (cycles 690/779/780).
//! These tests drive the real binary: initialize + ping +
//! tools/list are answered in order, the notification is
//! silent, EOF exits 0, and AUTOBUILD_MCP_TRACE=1 adds
//! stderr trace lines without changing stdout bytes.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

fn run_serve(input: &[u8], trace: bool) -> (String, String, bool) {
    // Unique per call: tests in this binary run in
    // parallel threads of one process (cycle 824 fix).
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ab-mcpserve-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_autobuild"));
    cmd.arg("mcp-serve")
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("AUTOBUILD_MCP_TRACE")
        .env_remove("AUTOBUILD_API_KEY");
    if trace {
        cmd.env("AUTOBUILD_MCP_TRACE", "1");
    }
    let mut child = cmd.spawn().expect("spawn autobuild mcp-serve");
    {
        let mut stdin = child.stdin.take().expect("stdin");
        stdin.write_all(input).expect("write requests");
    }
    // EOF on stdin must shut the server down promptly; poll
    // so a regression cannot hang the suite forever.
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
        panic!("mcp-serve did not exit on stdin EOF within 10s");
    });
    let output = child.wait_with_output().expect("wait_with_output");
    let _ = std::fs::remove_dir_all(&dir);
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        status.success(),
    )
}

const SESSION: &str = concat!(
    "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"t\",\"version\":\"1\"}}}\n",
    "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
    "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n",
    "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/list\",\"params\":{}}\n",
);

#[test]
fn mcp_serve_process_answers_in_order_and_exits_on_eof() {
    let (stdout, stderr, ok) = run_serve(SESSION.as_bytes(), false);
    assert!(ok, "exit status not success; stderr: {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 3, "stdout: {stdout}");
    assert!(lines[0].contains("\"id\":1"), "{}", lines[0]);
    assert!(lines[0].contains("Autobuild"), "{}", lines[0]);
    assert!(lines[1].contains("\"id\":2"), "{}", lines[1]);
    assert!(lines[2].contains("\"id\":3"), "{}", lines[2]);
    assert!(lines[2].contains("autobuild_list"), "{}", lines[2]);
    assert!(stderr.is_empty(), "untraced stderr must be empty: {stderr}");
}

#[test]
fn mcp_serve_parse_and_oversize_errors_process_surface() {
    // Malformed-input arms at the process level (cycle
    // 824): a non-JSON line and an invalid-UTF8 line each
    // earn a -32700 parse-error response, an over-cap line
    // earns the same with resync, and the following valid
    // ping is still answered. In-process pins live at
    // cycles 690/779; the stdin wiring through the real
    // binary was unpinned for these arms.
    let ping = "{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"ping\"}\n";

    let mut input = b"not json\n".to_vec();
    input.extend_from_slice(ping.as_bytes());
    let (stdout, _stderr, ok) = run_serve(&input, false);
    assert!(ok, "exit status not success");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2, "stdout: {stdout}");
    assert!(lines[0].contains("\"code\":-32700"), "{}", lines[0]);
    assert!(lines[1].contains("\"id\":9"), "{}", lines[1]);

    let mut input = vec![0xff, 0xfe, b'\n'];
    input.extend_from_slice(ping.as_bytes());
    let (stdout, _stderr, ok) = run_serve(&input, false);
    assert!(ok, "exit status not success");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2, "stdout: {stdout}");
    assert!(lines[0].contains("\"code\":-32700"), "{}", lines[0]);
    assert!(lines[1].contains("\"id\":9"), "{}", lines[1]);

    let mut input = vec![b'x'; 16 * 1024 * 1024 + 10];
    input.push(b'\n');
    input.extend_from_slice(ping.as_bytes());
    let (stdout, _stderr, ok) = run_serve(&input, false);
    assert!(ok, "exit status not success");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2, "stdout: {stdout}");
    assert!(lines[0].contains("\"code\":-32700"), "{}", lines[0]);
    assert!(lines[1].contains("\"id\":9"), "{}", lines[1]);
}

#[test]
fn mcp_serve_call_and_dispatch_errors_process_surface() {
    // Dispatch arms at the process level (cycle 825): a
    // tools/call for the list tool executes against the
    // spawn workspace, an unknown method earns -32601, a
    // batch payload earns -32600, and an unknown tool
    // earns -32602 - all through the real binary.
    // In-process pins live at cycles 692/779; the stdio
    // wiring for these arms was unpinned (happy-path
    // session pinned at cycle 781).
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"autobuild_list\",\"arguments\":{}}}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"bogus/method\",\"params\":{}}\n",
        "[{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}]\n",
        "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/call\",\"params\":{\"name\":\"autobuild_nope\",\"arguments\":{}}}\n",
    );
    let (stdout, _stderr, ok) = run_serve(input.as_bytes(), false);
    assert!(ok, "exit status not success");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 4, "stdout: {stdout}");
    assert!(lines[0].contains("\"id\":1"), "{}", lines[0]);
    assert!(lines[0].contains("\"result\""), "{}", lines[0]);
    assert!(lines[1].contains("\"code\":-32601"), "{}", lines[1]);
    assert!(lines[2].contains("\"code\":-32600"), "{}", lines[2]);
    assert!(lines[3].contains("\"code\":-32602"), "{}", lines[3]);
    assert!(lines[3].contains("unknown tool"), "{}", lines[3]);
}

#[test]
fn mcp_serve_cursor_and_call_arguments_process_surface() {
    // Cursor and call-argument arms at the process level
    // (cycle 826): tools/list with a cursor param earns
    // -32602 (this server does not paginate), and tools/call
    // with explicit arguments executes against the spawn
    // workspace. In-process pins live at cycles 692/779;
    // the stdio wiring for these arms was unpinned.
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\",\"params\":{\"cursor\":\"abc\"}}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"autobuild_list\",\"arguments\":{\"path\":\".\"}}}\n",
    );
    let (stdout, _stderr, ok) = run_serve(input.as_bytes(), false);
    assert!(ok, "exit status not success");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2, "stdout: {stdout}");
    assert!(lines[0].contains("\"code\":-32602"), "{}", lines[0]);
    assert!(lines[0].contains("invalid cursor"), "{}", lines[0]);
    assert!(lines[1].contains("\"id\":2"), "{}", lines[1]);
    assert!(lines[1].contains("\"result\""), "{}", lines[1]);
}

fn run_serve_keep(input: &[u8]) -> (String, String, bool, std::path::PathBuf) {
    // Like run_serve but keeps the workspace dir so the
    // caller can assert on filesystem side effects (cycle
    // 827 denial pin). Caller removes the dir.
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1000);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ab-mcpserve-keep-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_autobuild"));
    cmd.arg("mcp-serve")
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("AUTOBUILD_MCP_TRACE")
        .env_remove("AUTOBUILD_API_KEY");
    let mut child = cmd.spawn().expect("spawn autobuild mcp-serve");
    {
        let mut stdin = child.stdin.take().expect("stdin");
        stdin.write_all(input).expect("write requests");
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
        panic!("mcp-serve did not exit on stdin EOF within 10s");
    });
    let output = child.wait_with_output().expect("wait_with_output");
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        status.success(),
        dir,
    )
}

#[test]
fn mcp_serve_write_and_shell_denied_process_surface() {
    // Approval gating at the process level (cycle 827):
    // with no auto_approve/allow_shell config, a write call
    // is denied naming the gate and creates no file, and a
    // shell call is denied naming its gate. In-process
    // pins live at cycle 692; the stdio wiring through
    // the real binary was unpinned.
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"autobuild_write\",\"arguments\":{\"path\":\"note.txt\",\"content\":\"hi\"}}}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"autobuild_run\",\"arguments\":{\"command\":\"echo hi\"}}}\n",
    );
    let (stdout, stderr, ok, dir) = run_serve_keep(input.as_bytes());
    assert!(ok, "exit status not success; stderr: {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2, "stdout: {stdout}");
    assert!(
        lines[0].contains("denied: write requires approval"),
        "{}",
        lines[0]
    );
    assert!(lines[1].contains("allow_shell"), "{}", lines[1]);
    assert!(!dir.join("note.txt").exists(), "denied write created a file");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mcp_serve_trace_env_adds_stderr_only() {
    let (stdout, stderr, ok) = run_serve(SESSION.as_bytes(), true);
    assert!(ok, "exit status not success");
    assert_eq!(stdout.lines().count(), 3, "stdout: {stdout}");
    assert!(stderr.contains("mcp: method=ping id=2"), "stderr: {stderr}");
    assert!(
        stderr.contains("mcp: method=tools/list id=3"),
        "stderr: {stderr}"
    );
}
