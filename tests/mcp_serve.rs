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
    let dir = std::env::temp_dir().join(format!("ab-mcpserve-{}", std::process::id()));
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
