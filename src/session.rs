//! Interactive session: splash, prompt loop, slash commands, local
//! session persistence. `/clear` removes the conversation from memory
//! *and* deletes the on-disk JSONL — local-first, no telemetry.

use crate::agent::Agent;
use crate::config::Config;
use crate::session_store::SessionStore;
use crate::theme;
use crate::tui;
use std::io::Write;

/// Clip one metadata line (prompt echo, plan step) to
/// `max_chars` characters with an ellipsis mark. The summary is
/// deliberately not clipped this way — it is the requested
/// answer, not metadata.
pub fn clip_display_line(s: &str, max_chars: usize) -> String {
    // Display-bound metadata (doctor values, /model, prompt
    // echo): strip terminal controls first so crafted config
    // values cannot inject escape sequences either.
    let s = strip_terminal_controls(s);
    let count = s.chars().count();
    if count <= max_chars {
        s
    } else {
        let kept: String = s.chars().take(max_chars).collect();
        format!("{kept}… (+{} chars)", count - max_chars)
    }
}

/// Bound lines printed to the terminal: head+tail kept (failure
/// lines live at the end), middle elided with a count marker.
/// Tool output/preview strings can carry thousands of short
/// lines (direct reads, shell output) — printing them all floods
/// the REPL scrollback past any auditability.
pub fn bounded_display_lines(text: &str, max: usize) -> Vec<String> {
    let max = max.max(3);
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= max {
        return lines.iter().map(|s| s.to_string()).collect();
    }
    let head = max / 2;
    let tail = max - head - 1;
    let omitted = lines.len() - head - tail;
    let mut out: Vec<String> = lines[..head].iter().map(|s| s.to_string()).collect();
    out.push(format!("… ({omitted} lines elided in display)"));
    out.extend(lines[lines.len() - tail..].iter().map(|s| s.to_string()));
    out
}

/// Strip terminal control characters (ESC, OSC/C1 controls,
/// CR, BEL; keeping \n and \t) from untrusted text before it
/// reaches the terminal: file/shell/model content must never
/// execute as escape sequences (CWE-150).
fn strip_terminal_controls(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect()
}

fn render_prompt_line_to<W: std::io::Write + ?Sized>(
    writer: &mut W,
    prompt: &str,
) -> std::io::Result<()> {
    writeln!(
        writer,
        "{}",
        theme::paint(
            theme::TEXT_DIM,
            &format!("› {}", clip_display_line(&strip_terminal_controls(prompt), 200)),
        )
    )
}

/// Model-loop summary text left once the answer body was already
/// streamed live via `on_text`: appended disclosure lines
/// (verification, pending plan, provider stop) still need to be
/// shown, since only the answer itself was streamed. Returns None
/// for direct-grammar outcomes, cancellations and errors (render
/// the full summary) and for the empty-final-answer sentinel,
/// which was never streamed and must stay visible.
fn streamed_summary_tail(summary: &str) -> Option<&str> {
    if !(summary.starts_with("Provider (") || summary.starts_with("Local provider (")) {
        return None;
    }
    if summary.contains("Provider returned an empty final answer.") {
        return None;
    }
    let mut cut = summary.len();
    for marker in ["\nVerified:", "\nPlan incomplete:", "\n[provider stopped:"] {
        if let Some(i) = summary.find(marker) {
            if i < cut {
                cut = i;
            }
        }
    }
    Some(&summary[cut..])
}

fn render_turn_body_to<W: std::io::Write + ?Sized>(
    writer: &mut W,
    result: &crate::agent::TurnResult,
    streamed_answer: bool,
    quiet: bool,
) -> std::io::Result<()> {
    // /quiet focus (Claude Code `/focus` analog): hide plan,
    // diff-preview and tool-output chatter; the final answer
    // and perf line below always render in full.
    for (i, step) in result.plan.iter().enumerate().filter(|_| !quiet) {
        writeln!(
            writer,
            "  {} {}",
            theme::paint(theme::ACCENT, &format!("[{}/{}]", i + 1, result.plan.len())),
            clip_display_line(&strip_terminal_controls(step), 200)
        )?;
    }
    if let Some(preview) = result.preview.as_ref().filter(|_| !quiet) {
        writeln!(writer, "  {}", theme::paint(theme::ACCENT, "diff preview:"))?;
        for line in bounded_display_lines(preview, 40) {
            let cleaned = strip_terminal_controls(&line);
            let line = cleaned.as_str();
            let hex = if line.starts_with('+') {
                theme::OK
            } else if line.starts_with('-') {
                theme::ERR
            } else {
                theme::TEXT_DIM
            };
            writeln!(writer, "    {}", theme::paint(hex, line))?;
        }
    }
    if let Some(out) = result.tool_output.as_ref().filter(|_| !quiet) {
        for line in bounded_display_lines(out, 40) {
            writeln!(writer, "    {}", strip_terminal_controls(&line))?;
        }
    }
    match streamed_answer
        .then(|| streamed_summary_tail(&result.summary))
        .flatten()
    {
        Some(tail) => {
            for line in tail.lines() {
                if !line.trim().is_empty() {
                    writeln!(
                        writer,
                        "  {}",
                        theme::paint(theme::ACCENT_STRONG, &strip_terminal_controls(line))
                    )?;
                }
            }
        }
        None => {
            writeln!(
                writer,
                "  {}",
                theme::paint(theme::ACCENT_STRONG, &strip_terminal_controls(&result.summary))
            )?;
        }
    }
    // Reasoning tokens are a billed subset of completion tokens;
    // name them only when the provider reported any, so the
    // zero case keeps the long-standing perf-line shape.
    let perf = format!(
        "perf {}ms · tools {} · provider {} · tok {}+{} ${:.4} cached {}",
        result.elapsed_ms,
        result.tool_calls,
        result.provider_name,
        result.prompt_tokens,
        result.completion_tokens,
        result.cost_usd,
        result.cached_tokens
    );
    let perf = if result.reasoning_tokens > 0 {
        format!("{perf} reasoning {}", result.reasoning_tokens)
    } else {
        perf
    };
    // Dropped-state mark (cycle 592): appended after the
    // optional reasoning count; the benchmark PERF_RE is
    // unanchored at the end, so records parse unchanged.
    let perf = if result.reasoning_dropped {
        format!("{perf} · reasoning=dropped")
    } else {
        perf
    };
    writeln!(writer, "  {}", theme::paint(theme::TEXT_FAINT, &perf))
}

/// Render one turn to any writer (checked writes: a broken pipe
/// returns Err instead of panicking via println!).
pub fn render_turn_to<W: std::io::Write + ?Sized>(
    writer: &mut W,
    prompt: &str,
    result: &crate::agent::TurnResult,
) -> std::io::Result<()> {
    render_prompt_line_to(writer, prompt)?;
    render_turn_body_to(writer, result, false, false)
}

pub fn render_turn(prompt: &str, result: &crate::agent::TurnResult) {
    let mut out = std::io::stdout().lock();
    let _ = render_turn_to(&mut out, prompt, result);
}

/// Render a turn as one JSON object for `--json` headless mode.
/// Hand-built (serde_json is optional behind the http feature)
/// using the shared JSON string encoder, so quotes, newlines and
/// control chars in prompts/summaries/tool output can never break
/// the single-line-envelope contract.
pub fn turn_result_json(
    prompt: &str,
    result: &crate::agent::TurnResult,
    undo_depth: usize,
) -> String {
    let status = result.status();
    let esc = crate::mcp::json_escape;
    let opt = |v: &Option<String>| match v {
        Some(s) => format!("\"{}\"", esc(s)),
        None => "null".to_string(),
    };
    let plan = result
        .plan
        .iter()
        .map(|s| format!("\"{}\"", esc(s)))
        .collect::<Vec<_>>()
        .join(",");
    let cost = if result.cost_usd.is_finite() {
        if result.cost_usd.abs() < 1e15 {
            format!("{:.6}", result.cost_usd)
        } else {
            format!("{:e}", result.cost_usd)
        }
    } else {
        "null".to_string()
    };
    format!(
        "{{\"status\":\"{}\",\"exit_code\":{},\"prompt\":\"{}\",\"summary\":\"{}\",\"plan\":[{}],\"tool_calls\":{},\"elapsed_ms\":{},\"provider\":\"{}\",\"prompt_tokens\":{},\"completion_tokens\":{},\"cached_tokens\":{},\"reasoning_tokens\":{},\"reasoning_dropped\":{},\"cost_usd\":{},\"tool_output\":{},\"preview\":{},\"undo_depth\":{}}}",
        status.as_str(),
        status.exit_code(),
        esc(prompt),
        esc(&result.summary),
        plan,
        result.tool_calls,
        result.elapsed_ms,
        esc(&result.provider_name),
        result.prompt_tokens,
        result.completion_tokens,
        result.cached_tokens,
        result.reasoning_tokens,
        result.reasoning_dropped,
        cost,
        opt(&result.tool_output),
        opt(&result.preview),
        undo_depth
    )
}

/// Read one REPL input line through the shared bounded reader
/// (cycle 63): over-cap pastes are discarded without being
/// materialized, and reading resyncs at the next newline.
pub fn read_repl_line(
    reader: &mut impl std::io::BufRead,
) -> std::io::Result<crate::mcp::LineRead> {
    crate::mcp::read_bounded_line(reader, crate::mcp::MAX_LINE_BYTES)
}

/// Interactive Ctrl-C support: a SIGINT handler stores into a
/// process-static flag and the REPL hands every turn a
/// `CancelToken::from_static` view of it (cooperative
/// cancellation: active HTTP streams and shell waits stop at
/// their next checkpoint, then the REPL continues normally).
#[cfg(unix)]
mod sigint {
    use std::sync::atomic::{AtomicBool, Ordering};

    static SIGINT_FLAG: AtomicBool = AtomicBool::new(false);
    static INSTALLED: AtomicBool = AtomicBool::new(false);

    extern "C" fn handler(_sig: libc::c_int) {
        // Async-signal-safe: a single relaxed atomic store.
        SIGINT_FLAG.store(true, Ordering::Relaxed);
    }

    pub fn install_once() {
        if !INSTALLED.swap(true, Ordering::SeqCst) {
            let h: extern "C" fn(libc::c_int) = handler;
            unsafe {
                libc::signal(
                    libc::SIGINT,
                    h as *const () as libc::sighandler_t,
                );
            }
        }
    }

    pub fn token() -> crate::provider::CancelToken {
        crate::provider::CancelToken::from_static(&SIGINT_FLAG)
    }

    pub fn reset() {
        SIGINT_FLAG.store(false, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub fn simulate() {
        handler(libc::SIGINT);
    }
}

#[cfg(not(unix))]
mod sigint {
    pub fn install_once() {}
    pub fn token() -> crate::provider::CancelToken {
        crate::provider::CancelToken::new()
    }
    pub fn reset() {}
}

pub fn interactive(cfg: &Config) {
    interactive_named(cfg, None);
}

pub fn interactive_named(cfg: &Config, session: Option<&str>) {
    run_session(cfg, false, session);
}

pub fn interactive_tui(cfg: &Config) {
    interactive_tui_named(cfg, None);
}

pub fn interactive_tui_named(cfg: &Config, session: Option<&str>) {
    run_session(cfg, true, session);
}

fn run_session(cfg: &Config, tui_mode: bool, session: Option<&str>) {
    use std::io::IsTerminal as _;
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut out = std::io::stdout().lock();
    // Live approval prompts only on a real terminal: piped
    // stdin must never have its lines eaten as answers.
    run_session_io_inner(
        &mut input,
        &mut out,
        cfg,
        tui_mode,
        stdin.is_terminal(),
        session,
    );
}

/// Parse one live-approval answer line: y/yes/empty = once,
/// a/always = always this session, anything else (incl. EOF
/// handled by the caller) = never.
fn parse_approval_answer(line: &str) -> crate::agent::ApprovalAnswer {
    let t = line.trim().to_ascii_lowercase();
    match t.as_str() {
        "a" | "always" => crate::agent::ApprovalAnswer::Always,
        "y" | "yes" | "" => crate::agent::ApprovalAnswer::Once,
        _ if t.starts_with('n') => crate::agent::ApprovalAnswer::Never,
        _ => crate::agent::ApprovalAnswer::Never,
    }
}

/// Closest known slash command within edit distance 2 of the
/// (already lowercased) first token, for "Did you mean …?"
/// recovery on typos. Bounded: tokens over 32 chars never
/// suggest (a pasted blob starting with '/' must stay cheap).
const SLASH_COMMANDS: [&str; 21] = [
    "/help", "/model", "/tools", "/doctor", "/traces", "/undo", "/usage", "/theme", "/clear",
    "/sessions", "/session", "/deep", "/swarm", "/full", "/copy", "/find", "/quiet", "/open",
    "/exit", "/quit", "/q",
];

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

fn suggest_command(command_key: &str) -> Option<&'static str> {
    let token = command_key.split_whitespace().next()?;
    if token.len() > 32 {
        return None;
    }
    SLASH_COMMANDS
        .iter()
        .map(|c| (edit_distance(token, c), *c))
        .filter(|(d, _)| *d <= 2)
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| c)
}

/// Session loop over generic IO: every write is checked, so a
/// closed stdout (EPIPE) ends the session gracefully instead of
/// panicking via println!/print! (cycle 75 fixed render_turn;
/// this covers the loop's own splash/prompt/slash/frame prints).
/// Splash-frame tool summary generated from the canonical
/// tool definitions (single source of truth): a hardcoded
/// string here previously enumerated the surface by hand and
/// would silently drift when a tool is added or renamed.
fn splash_tools_line() -> String {
    let short = |name: &str| -> String {
        match name {
            "list_files" => "list".to_string(),
            "read_file" => "read".to_string(),
            "write_file" => "write".to_string(),
            "append_file" => "append".to_string(),
            "edit_file" => "edit".to_string(),
            "grep" => "grep".to_string(),
            "run_shell" => "run".to_string(),
            other => other.to_string(),
        }
    };
    let names: Vec<String> = crate::provider::tool_definitions()
        .iter()
        .map(|d| short(&d.name))
        .collect();
    format!("tools: {}", names.join(" · "))
}

/// `/tools` syntax summary generated from the canonical tool
/// definitions (single source of truth, like the splash line):
/// per-tool surface syntax fragments joined in definition
/// order, so the help surface cannot drift from the real
/// toolset or disagree with the splash enumeration.
fn tools_syntax_line() -> String {
    let syntax = |name: &str| -> String {
        match name {
            "list_files" => "list [path] [depth=<n>] [include=<glob>] [exclude=<glob>] [exclude_dir=<glob>] [sort=<key>] [reverse] [min_size=<bytes>] [max_size=<bytes>] [files_only] [dirs_only] [min_mtime=<sec>] [max_mtime=<sec>] [empty_only] [executable_only] [min_links=<n>] [mode=<octal>] [mode_any=<octal>] [mode_all=<octal>] [newer_than=<path>] [user=<uid>] [group=<gid>] [inum=<n>] [readable_only] [writable_only] [samefile=<path>] [min_depth=<n>] [lname=<glob>] [symlinks_only] [iname=<glob>] [relpath=<glob>] [ipath=<glob>] [ilname=<glob>] [anewer=<path>] [cnewer=<path>] [min_atime=<sec>] [max_atime=<sec>] [min_ctime=<sec>] [max_ctime=<sec>] [bnewer=<path>] [min_btime=<sec>] [max_btime=<sec>] [min_used_days=<n>] [max_used_days=<n>] [max_links=<n>] (read)".to_string(),
            "read_file" => "read <path> [offset=<n>|line=<n>]".to_string(),
            "stat_file" => "stat <path> (read)".to_string(),
            "write_file" => "write <path>: <text> --yes".to_string(),
            "append_file" => "append <path>: <text> --yes".to_string(),
            "edit_file" => "edit <path>: a => b --yes".to_string(),
            "grep" => "grep [-e <pat>]... [-f <file>]... [include=<glob>] [exclude=<glob>] [exclude_dir=<glob>] [-i] [-w] [-x] [-a] [-q] [-b] [-h] [-v] [-l] [-L] [-c] [-o] [-m<n>] [-B<n>] [-A<n>] [-C<n>] <term> [in <path>]".to_string(),
            "run_shell" => "run <cmd> (shell opt-in)".to_string(),
            "spawn_subagent" => "spawn_subagent <task> [max_turns=<n>]".to_string(),
            "git" => "git <status|diff|log> [path] (read)".to_string(),
            "run_tests" => "run_tests (shell opt-in)".to_string(),
            "web_fetch" => "web_fetch <url>".to_string(),
            "web_search" => "web_search <query>".to_string(),
            "apply_patch" => "apply_patch <patch> --yes".to_string(),
            "delete_file" => "delete <path> --yes".to_string(),
            "move_file" => "move <from> => <to> --yes".to_string(),
            other => other.to_string(),
        }
    };
    crate::provider::tool_definitions()
        .iter()
        .map(|d| syntax(&d.name))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Real terminal width for the TUI frame (T2): winsize ioctl on
/// stdout/stdin (unix), then `COLUMNS`, else the historical 72.
/// Clamped so a bogus size cannot mean unbounded allocation or
/// an unreadable slit. In pipes (tests/scripts) this is 72.
fn terminal_width() -> usize {
    #[cfg(unix)]
    unsafe {
        for fd in [1i32, 0i32] {
            let mut ws: libc::winsize = std::mem::zeroed();
            if libc::ioctl(fd, libc::TIOCGWINSZ, &mut ws) == 0 && ws.ws_col > 0 {
                return (ws.ws_col as usize).clamp(40, 300);
            }
        }
    }
    if let Ok(c) = std::env::var("COLUMNS") {
        if let Ok(n) = c.trim().parse::<usize>() {
            if n > 0 {
                return n.clamp(40, 300);
            }
        }
    }
    72
}

/// UTC clock time (`HH:MM:SS`) from a Unix timestamp, for the
/// `/full` header. Date is left to the transcript ordering;
/// time-of-day is what a user scans for in scrollback.
fn utc_hms(unix_secs: u64) -> String {
    let s = unix_secs % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
}

fn now_utc_hms() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    utc_hms(secs)
}

/// Standard base64 encoding (for the OSC 52 clipboard write in
/// `/copy`); no dependency, input is the sanitized response text.
fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { ALPHABET[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { ALPHABET[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
fn run_session_io<R: std::io::BufRead, W: Write>(
    input_reader: &mut R,
    out: &mut W,
    cfg: &Config,
    tui_mode: bool,
) {
    run_session_io_inner(input_reader, out, cfg, tui_mode, false, None);
}

fn run_session_io_inner<R: std::io::BufRead, W: Write>(
    input_reader: &mut R,
    out: &mut W,
    cfg: &Config,
    tui_mode: bool,
    live_approval: bool,
    session_name: Option<&str>,
) {
    if write!(out, "{}", theme::splash()).is_err() {
        return;
    }
    let mut store = match session_name {
        Some(name) => match SessionStore::named(&cfg.workspace, name) {
            Ok(s) => s,
            Err(e) => {
                let _ = writeln!(out, "  session: {e}");
                return;
            }
        },
        None => SessionStore::new(&cfg.workspace),
    };
    // Ctrl-C ownership belongs to a real interactive terminal
    // only: piped sessions and in-process tests keep the default
    // signal disposition.
    if live_approval {
        sigint::install_once();
    }
    let sigint_token = if live_approval {
        sigint::token()
    } else {
        crate::provider::CancelToken::new()
    };
    if cfg.workspace.join(".autobuild").exists() {
        // Blocked stores (symlinked/non-regular/unreadable
        // session path) count as 0 - say blocked, not empty
        // (honest splash). Named sessions name themselves so
        // the operator sees which transcript is active.
        let prefix = if store.name == "session" {
            "session store".to_string()
        } else {
            format!("session '{}'", store.name)
        };
        let label = if store.blocked() {
            format!("{prefix}: blocked (symlinked, non-regular, or unreadable path); resume disabled")
        } else {
            // Capped count: a huge transcript must not tax every
            // startup with a full scan just for the splash line.
            let (n, capped) = store.count_capped(16 * 1024 * 1024);
            if capped {
                format!("{prefix}: {n}+ entr(ies) on disk (first 16MiB counted)")
            } else {
                format!("{prefix}: {n} entr(ies) on disk")
            }
        };
        if writeln!(out, "  {}", theme::paint(theme::TEXT_FAINT, &label)).is_err() {
            return;
        }
    }
    // Notes/checklist state (doctor parity, cycles 342-343):
    // presence-only, wording shared via notes_suffix_for.
    let notes_label = notes_suffix_for(&cfg.workspace);
    if !notes_label.is_empty() {
        let label = notes_label.trim_start();
        if writeln!(out, "  {}", theme::paint(theme::TEXT_FAINT, label)).is_err() {
            return;
        }
    }
    // Undo-journal state (doctor parity): a persisted journal
    // means the previous process's last turn can still be
    // rewound — say so at startup, presence-only.
    let undo_depth = crate::agent::load_undo_frames(&cfg.workspace).len();
    if undo_depth > 0
        && writeln!(
            out,
            "  {}",
            theme::paint(
                theme::TEXT_FAINT,
                &format!("undo: {undo_depth} turn(s) undoable — /undo restores the last turn's edits")
            )
        )
        .is_err()
    {
        return;
    }
    if undo_depth == 0
        && crate::agent::undo_journal_blocked(&cfg.workspace)
        && writeln!(
            out,
            "  {}",
            theme::paint(
                theme::TEXT_FAINT,
                "undo: blocked (journal unavailable) — /undo disabled"
            )
        )
        .is_err()
    {
        return;
    }
    let mut agent = Agent::new(cfg);
    let mut persist_warned = false;
    // Display state (T3/T6/T8): last completed turn's full summary
    // for /full + /copy + /open, and the /quiet focus toggle.
    let mut last_summary: Option<String> = None;
    let mut last_turn_label = String::new();
    let mut quiet_mode = false;
    // Resume: turns persisted by earlier processes re-enter history
    // (bounded to the last 6) instead of starting with amnesia.
    let resumed = seed_from_store(&mut agent, &store);
    if resumed > 0
        && writeln!(
            out,
            "  {}",
            theme::paint(
                theme::TEXT_FAINT,
                &format!("resumed {resumed} previous turn(s) from disk")
            )
        )
        .is_err()
    {
        return;
    }

    if tui_mode {
        let width = terminal_width();
        if writeln!(
            out,
            "{}",
            tui::frame(
                "AUTOBUILD — Automata",
                &format!("splash above · type below\n{}", splash_tools_line()),
                &tui::status_bar(&cfg.provider, &cfg.model, agent.session_turns()),
                width,
            )
        )
        .is_err()
        {
            return;
        }
    }

    loop {
        if write!(out, "{}", theme::paint(theme::ACCENT_STRONG, "\nautobuild › ")).is_err() {
            return;
        }
        let _ = out.flush();
        let line = match read_repl_line(input_reader) {
            Ok(crate::mcp::LineRead::Line(l)) => l,
            Ok(crate::mcp::LineRead::TooLong) => {
                if writeln!(
                    out,
                    "  Input line too long ({} byte limit) — discarded.",
                    crate::mcp::MAX_LINE_BYTES
                )
                .is_err()
                {
                    return;
                }
                continue;
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => {
                // Ctrl-C at an idle prompt: clear the pending
                // cancel flag and reprompt instead of exiting.
                if live_approval {
                    sigint::reset();
                }
                if writeln!(out).is_err() {
                    return;
                }
                continue;
            }
            _ => {
                let _ = writeln!(out);
                break;
            }
        };
        let mut input_owned = line.trim().to_string();
        // `/deep <question> [--effort t] [--out dir]`: initialize
        // the on-disk KB, print its location, and rewrite the
        // line into the research procedure prompt so the normal
        // turn path (streaming, approvals, persistence) runs it
        // unchanged. `deep_kb` carries the folder to the
        // post-turn citation check below.
        let mut deep_kb: Option<String> = None;
        {
            let lower = input_owned.to_ascii_lowercase();
            if lower == "/deep" || lower.starts_with("/deep ") || lower.starts_with("/deep\t") {
                let rest = input_owned[5..].trim_start();
                match crate::research::parse_deep_args(rest) {
                    Err(e) => {
                        if writeln!(out, "  deep: {e}").is_err() {
                            return;
                        }
                        continue;
                    }
                    Ok((question, effort, out_dir)) => {
                        let kb = match &out_dir {
                            Some(d) => crate::research::init_kb_at(&cfg.workspace, d, &question, effort),
                            None => crate::research::init_kb(&cfg.workspace, &question, effort),
                        };
                        match kb {
                            Err(e) => {
                                if writeln!(out, "  deep: {e}").is_err() {
                                    return;
                                }
                                continue;
                            }
                            Ok(rel) => {
                                if writeln!(
                                    out,
                                    "  deep research (effort {}): {}",
                                    effort.name(),
                                    strip_terminal_controls(&rel)
                                )
                                .is_err()
                                {
                                    return;
                                }
                                input_owned = crate::research::deep_prompt(&question, effort, &rel);
                                deep_kb = Some(rel);
                            }
                        }
                    }
                }
            }
        }
        // `/swarm <task> [--workers N] [--effort t]`: same
        // prompt-rewrite shape as /deep - the procedure prompt
        // drives the normal turn, and the spawn_swarm tool
        // enforces contracts/caps/artifacts deterministically.
        {
            let lower = input_owned.to_ascii_lowercase();
            if lower == "/swarm" || lower.starts_with("/swarm ") || lower.starts_with("/swarm\t") {
                let rest = input_owned[6..].trim_start();
                match crate::swarm::parse_swarm_args(rest) {
                    Err(e) => {
                        if writeln!(out, "  swarm: {e}").is_err() {
                            return;
                        }
                        continue;
                    }
                    Ok((task, workers, mode, resume)) => {
                        if writeln!(out, "  swarm: parallel workers -> .autobuild/swarm/<run>/").is_err() {
                            return;
                        }
                        input_owned = crate::swarm::swarm_prompt_v2(&task, workers, &mode, resume.as_deref());
                    }
                }
            }
        }
        let input = input_owned.as_str();
        if input.is_empty() {
            continue;
        }
        // Slash commands are case-insensitive (/MODEL works);
        // they take no arguments, and prompt text below keeps
        // its original casing via `input`.
        let command_key = input.to_ascii_lowercase();
        match command_key.as_str() {
            "/exit" | "/quit" | "/q" => break,
            "/help" => {
                if writeln!(out, "{}", help_text()).is_err() {
                    return;
                }
            }
            "/clear" => {
                agent.clear();
                // Honest outcome: a refused disk clear (e.g.
                // symlinked session path) must not claim the
                // on-disk transcript is gone - it would
                // resurrect on the next resume.
                let msg = match store.clear() {
                    Ok(()) => "  Conversation cleared from memory and disk.".to_string(),
                    Err(e) => format!(
                        "  Conversation cleared from memory; session file could not be removed ({e})."
                    ),
                };
                if writeln!(out, "{}", strip_terminal_controls(&msg)).is_err() {
                    return;
                }
            }
            "/sessions" => {
                match SessionStore::list(&cfg.workspace) {
                    Err(_) => {
                        if writeln!(
                            out,
                            "  sessions: blocked (symlinked, non-regular, or unreadable session store)"
                        )
                        .is_err()
                        {
                            return;
                        }
                    }
                    Ok(list) if list.is_empty() => {
                        if writeln!(
                            out,
                            "  sessions: none saved (current: {})",
                            strip_terminal_controls(&store.name)
                        )
                        .is_err()
                        {
                            return;
                        }
                    }
                    Ok(list) => {
                        if writeln!(
                            out,
                            "  sessions (current: {}):",
                            strip_terminal_controls(&store.name)
                        )
                        .is_err()
                        {
                            return;
                        }
                        for (name, n) in list {
                            let marker = if name == store.name { "*" } else { " " };
                            if writeln!(
                                out,
                                "    {} {} ({} entr(ies))",
                                marker,
                                strip_terminal_controls(&name),
                                n
                            )
                            .is_err()
                            {
                                return;
                            }
                        }
                    }
                }
            }
            "/session" => {
                if writeln!(out, "  session: usage: /session <name>").is_err() {
                    return;
                }
            }
            _ if command_key.starts_with("/session ") => {
                let parts: Vec<&str> = input.split_whitespace().collect();
                if parts.len() != 2 {
                    if writeln!(out, "  session: usage: /session <name>").is_err() {
                        return;
                    }
                    continue;
                }
                match SessionStore::named(&cfg.workspace, parts[1]) {
                    Err(e) => {
                        if writeln!(out, "  session: {}", strip_terminal_controls(&e)).is_err() {
                            return;
                        }
                    }
                    Ok(new_store) => {
                        store = new_store;
                        agent.clear();
                        let resumed = seed_from_store(&mut agent, &store);
                        let msg = if resumed > 0 {
                            format!(
                                "Switched to session '{}' (resumed {resumed} previous turn(s) from disk).",
                                strip_terminal_controls(&store.name)
                            )
                        } else {
                            format!(
                                "Switched to session '{}' (empty).",
                                strip_terminal_controls(&store.name)
                            )
                        };
                        if writeln!(out, "  {msg}").is_err() {
                            return;
                        }
                    }
                }
            }
            "/theme" => {
                if writeln!(out, "  Automata navy/amber system:").is_err() {
                    return;
                }
                for (role, hex) in theme::palette() {
                    if writeln!(out, "    {:16} {}", role, hex).is_err() {
                        return;
                    }
                }
            }
            "/model" => {
                if writeln!(
                    out,
                    "  {}",
                    model_line(cfg, agent.provider_name(), agent.provider_reasoning_dropped())
                )
                .is_err()
                {
                    return;
                }
            }
            "/tools" => {
                if writeln!(out, "  {}", tools_syntax_line()).is_err() {
                    return;
                }
                let mcp_names = agent.mcp_tool_names();
                if !mcp_names.is_empty() {
                    let joined = mcp_names
                        .iter()
                        .map(|n| strip_terminal_controls(n))
                        .collect::<Vec<_>>()
                        .join(", ");
                    if writeln!(out, "  MCP external tools (approval-gated): {joined}").is_err() {
                        return;
                    }
                }
            }
            "/doctor" => {
                let (p, c, _cached, _reasoning, cost) = agent.usage_totals();
                let line = doctor_with_usage(
                    cfg,
                    Some((agent.usage_turns(), p, c, cost)),
                    agent.provider_reasoning_dropped(),
                );
                if writeln!(out, "  {line}").is_err() {
                    return;
                }
            }
            "/undo" => {
                // Checkpoint-style rewind of the last turn's
                // tool edits (exact prior bytes; creations
                // removed). Shell-command changes are not
                // journaled — nothing to restore is reported
                // honestly instead of a silent no-op.
                match agent.undo_last_turn_report() {
                    Some((restored, skipped)) => {
                        for path in &restored {
                            if writeln!(out, "  undo: restored {path}").is_err() {
                                return;
                            }
                        }
                        if !skipped.is_empty() {
                            let names = clip_display_line(&skipped.join(", "), 200);
                            if writeln!(
                                out,
                                "  undo: restored the turn, but skipped {} file(s): {names}",
                                skipped.len()
                            )
                            .is_err()
                            {
                                return;
                            }
                        } else if restored.is_empty() {
                            if writeln!(out, "  undo: nothing to undo").is_err() {
                                return;
                            }
                        }
                    }
                    None => {
                        if writeln!(out, "  undo: nothing to undo").is_err() {
                            return;
                        }
                    }
                }
            }
            "/usage" => {
                // Session totals (per-turn perf lines scroll
                // away): accumulated across every run() turn,
                // cache share included. Resets on /clear.
                let (p, c, cached, reasoning, cost) = agent.usage_totals();
                let pct = if p > 0 { cached * 100 / p } else { 0 };
                if writeln!(
                    out,
                    "  usage: {} turn(s) · tok {}+{} · cached {} ({pct}% of prompt) · reasoning {} · ${:.4}",
                    agent.usage_turns(),
                    p,
                    c,
                    cached,
                    reasoning,
                    cost
                )
                .is_err()
                {
                    return;
                }
            }
            _ if command_key.starts_with("/undo ") => {
                // Counted rewind: /undo N pops up to N journal
                // frames (bounded 1..20). Invalid counts are
                // refused by name instead of falling through to
                // the generic takes-no-arguments branch.
                let arg = command_key.split_whitespace().nth(1).unwrap_or("");
                let count = arg
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=20).contains(n));
                match count {
                    None => {
                        if writeln!(out, "  undo: invalid count (expected 1..20)").is_err() {
                            return;
                        }
                    }
                    Some(n) => {
                        let mut any = false;
                        let mut skipped_all: Vec<String> = Vec::new();
                        for _ in 0..n {
                            match agent.undo_last_turn_report() {
                                Some((restored, skipped)) => {
                                    any = true;
                                    for path in &restored {
                                        if writeln!(out, "  undo: restored {path}").is_err() {
                                            return;
                                        }
                                    }
                                    skipped_all.extend(skipped);
                                }
                                None => break,
                            }
                        }
                        if !skipped_all.is_empty() {
                            let names = clip_display_line(&skipped_all.join(", "), 200);
                            if writeln!(
                                out,
                                "  undo: restored, but skipped {} file(s): {names}",
                                skipped_all.len()
                            )
                            .is_err()
                            {
                                return;
                            }
                        }
                        if !any && writeln!(out, "  undo: nothing to undo").is_err() {
                            return;
                        }
                    }
                }
            }
            "/traces" => {
                // Same bounded export as `autobuild traces`
                // (cycle 386), via the shared store helper:
                // refusals are named, never partial exports.
                match store.export_lines() {
                    Ok(lines) => {
                        for line in &lines {
                            if writeln!(out, "  {line}").is_err() {
                                return;
                            }
                        }
                    }
                    Err("blocked") => {
                        if writeln!(
                            out,
                            "  traces: session store blocked (symlinked, non-regular, or unreadable path); nothing exported"
                        )
                        .is_err()
                        {
                            return;
                        }
                    }
                    Err(_) => {
                        if writeln!(
                            out,
                            "  traces: session store exceeds the 64MiB export cap; nothing exported"
                        )
                        .is_err()
                        {
                            return;
                        }
                    }
                }
            }
            "/full" => {
                // T3: labeled scrollback reprint of the last full
                // response (Claude Code's `[` dump analog): the
                // header label makes browser find jump turn to
                // turn; wrapping at the real terminal width keeps
                // it readable without a box.
                match &last_summary {
                    None => {
                        if writeln!(out, "  full: no completed turn yet").is_err() {
                            return;
                        }
                    }
                    Some(text) => {
                        let header = format!(
                            "autobuild:{}",
                            if last_turn_label.is_empty() {
                                String::new()
                            } else {
                                format!(" {last_turn_label}")
                            }
                        );
                        if writeln!(out, "  {header}").is_err() {
                            return;
                        }
                        let wrapped = tui::wrap_plain(
                            &strip_terminal_controls(text),
                            terminal_width(),
                        );
                        for line in wrapped.lines() {
                            if writeln!(out, "  {line}").is_err() {
                                return;
                            }
                        }
                    }
                }
            }
            "/copy" => {
                // T6: OSC 52 clipboard write of the last full
                // (raw, unwrapped) response. Works through
                // ttyd/xterm.js and SSH in terminals that allow
                // it; elsewhere it's a harmless no-op sequence.
                match &last_summary {
                    None => {
                        if writeln!(out, "  copy: no completed turn yet").is_err() {
                            return;
                        }
                    }
                    Some(text) => {
                        let clean = strip_terminal_controls(text);
                        let seq = format!("\x1b]52;c;{}\x07", base64_encode(clean.as_bytes()));
                        let _ = write!(out, "{seq}");
                        let _ = out.flush();
                        if writeln!(
                            out,
                            "  copy: last response ({} chars) sent to clipboard via OSC 52 (if unchanged, /open writes a file)",
                            clean.chars().count()
                        )
                        .is_err()
                        {
                            return;
                        }
                    }
                }
            }
            "/quiet" => {
                quiet_mode = !quiet_mode;
                let msg = if quiet_mode {
                    "quiet: on — live tool chatter hidden, final answers still shown in full"
                } else {
                    "quiet: off — live tool chatter shown"
                };
                if writeln!(out, "  {msg}").is_err() {
                    return;
                }
            }
            "/open" => {
                // T5: editor handoff (Claude Code's `v` analog):
                // persist the last response where an editor (or
                // the user) can reach it; spawn $VISUAL/$EDITOR
                // only in a genuinely interactive terminal.
                match &last_summary {
                    None => {
                        if writeln!(out, "  open: no completed turn yet").is_err() {
                            return;
                        }
                    }
                    Some(text) => {
                        let clean = strip_terminal_controls(text);
                        let dir = cfg.workspace.join(".autobuild");
                        let path = dir.join("last-response.md");
                        let written = std::fs::create_dir_all(&dir)
                            .and_then(|()| std::fs::write(&path, &clean));
                        match written {
                            Err(e) => {
                                if writeln!(out, "  open: cannot write {}: {e}", path.display())
                                    .is_err()
                                {
                                    return;
                                }
                            }
                            Ok(()) => {
                                if writeln!(
                                    out,
                                    "  open: wrote {} chars to {}",
                                    clean.chars().count(),
                                    strip_terminal_controls(&path.display().to_string())
                                )
                                .is_err()
                                {
                                    return;
                                }
                                if live_approval {
                                    if let Ok(editor) =
                                        std::env::var("VISUAL").or_else(|_| std::env::var("EDITOR"))
                                    {
                                        let mut parts = editor.split_whitespace();
                                        if let Some(prog) = parts.next() {
                                            let mut cmd = std::process::Command::new(prog);
                                            for a in parts {
                                                cmd.arg(a);
                                            }
                                            cmd.arg(&path);
                                            match cmd.status() {
                                                Ok(st) => {
                                                    let _ = writeln!(
                                                        out,
                                                        "  open: editor exited {st}"
                                                    );
                                                }
                                                Err(e) => {
                                                    let _ = writeln!(
                                                        out,
                                                        "  open: editor failed: {e}"
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "/find" => {
                if writeln!(out, "  find: usage: /find <text>").is_err() {
                    return;
                }
            }
            _ if command_key.starts_with("/find ") => {
                // T7: search the persisted transcript. Role labels
                // (`user:`/`assistant:`) prefix matches so browser
                // find and this agree on turn boundaries.
                let needle_raw = input[5..].trim();
                let needle = needle_raw.to_ascii_lowercase();
                if needle.is_empty() {
                    if writeln!(out, "  find: usage: /find <text>").is_err() {
                        return;
                    }
                    continue;
                }
                let mut matches = 0usize;
                for (role, content) in store.load_recent(100) {
                    for line in content.lines() {
                        if line.to_ascii_lowercase().contains(&needle) {
                            matches += 1;
                            if matches <= 50 {
                                let shown = clip_display_line(
                                    &strip_terminal_controls(line),
                                    200,
                                );
                                if writeln!(out, "  {role}: {shown}").is_err() {
                                    return;
                                }
                            }
                        }
                    }
                }
                let msg = if matches == 0 {
                    format!("  find: no matches for {needle_raw:?} in this session")
                } else {
                    format!("  find: {matches} match(es) for {needle_raw:?}")
                };
                if writeln!(out, "{}", strip_terminal_controls(&msg)).is_err() {
                    return;
                }
            }
            _ if input.starts_with('/') => {
                // A known command with trailing words: name the
                // stray arguments instead of suggesting the very
                // command that was typed.
                let first = command_key.split_whitespace().next().unwrap_or("");
                let msg = if SLASH_COMMANDS.contains(&first) {
                    format!("  {first} takes no arguments. Try /help")
                } else {
                    match suggest_command(&command_key) {
                        Some(cmd) => format!("  Unknown command. Did you mean {cmd}? Try /help"),
                        None => "  Unknown command. Try /help".to_string(),
                    }
                };
                if writeln!(out, "{msg}").is_err() {
                    return;
                }
            }
            _ => {
                let (clean, yes_token) = strip_yes_token(input);
                let approved = yes_token || cfg.auto_approve;
                // Fresh cancellation state per turn: a Ctrl-C that
                // arrived while idle must not poison this turn.
                if live_approval {
                    sigint::reset();
                }
                let tok = sigint_token.clone();
                let turn_started = std::time::Instant::now();
                // OSC 133 prompt markers (T9): terminals with
                // jump-to-prompt support (iTerm2, VS Code, Kitty,
                // Ghostty) can hop turn to turn. Interactive
                // terminals only — never into pipes/test buffers.
                if live_approval {
                    let _ = write!(out, "\x1b]133;A\x07");
                    let _ = out.flush();
                }
                // Prompt line renders up front so streamed answer
                // deltas appear beneath it as they arrive.
                if render_prompt_line_to(out, &clean).is_err() {
                    return;
                }
                let mut streamed_any = false;
                let mut at_line_start = true;
                let result = {
                    let out_cell = std::cell::RefCell::new(&mut *out);
                    let mut approver_closure =
                        |brief: &str| -> crate::agent::ApprovalAnswer {
                            {
                                let mut o = out_cell.borrow_mut();
                                // T9: ring the terminal bell so a
                                // waiting approval is noticed.
                                let _ = write!(o, "\x07");
                                let _ = writeln!(o, "  Approval needed: {brief}");
                                let _ = write!(
                                    o,
                                    "  [y]es once / [a]lways this session / [n]o: "
                                );
                                let _ = o.flush();
                            }
                            match crate::mcp::read_bounded_line(
                                &mut *input_reader,
                                crate::mcp::MAX_LINE_BYTES,
                            ) {
                                Ok(crate::mcp::LineRead::Line(ans)) => {
                                    parse_approval_answer(&ans)
                                }
                                _ => crate::agent::ApprovalAnswer::Never,
                            }
                        };
                    let approver: Option<
                        &mut dyn FnMut(&str) -> crate::agent::ApprovalAnswer,
                    > = if live_approval {
                        Some(&mut approver_closure)
                    } else {
                        None
                    };
                    // Stream sanitized reply deltas live (TUI keeps
                    // the framed final view instead). Control chars
                    // are stripped per chunk; ESC/C1 bytes never
                    // survive even when an escape sequence is split
                    // across chunks, so model text cannot inject
                    // terminal sequences (CWE-150).
                    let mut sink = |delta: &str| {
                        // T8 /quiet focus: suppress live chatter;
                        // the final full answer still renders.
                        if tui_mode || quiet_mode || delta.is_empty() {
                            return;
                        }
                        let clean_delta = strip_terminal_controls(delta);
                        if clean_delta.is_empty() {
                            return;
                        }
                        let mut o = out_cell.borrow_mut();
                        if write!(o, "{}", clean_delta).is_err() {
                            return;
                        }
                        let _ = o.flush();
                        streamed_any = true;
                        at_line_start = clean_delta.ends_with('\n');
                    };
                    agent.run_cancellable(&clean, approved, &tok, &mut sink, approver)
                };
                if streamed_any && !at_line_start && writeln!(out).is_err() {
                    return;
                }
                // Remember the full response for /full, /copy, /open.
                last_summary = Some(result.summary.clone());
                last_turn_label = format!(
                    "{} · {} · turn {} · {} UTC · {}ms",
                    agent.provider_name(),
                    cfg.model,
                    agent.session_turns(),
                    now_utc_hms(),
                    result.elapsed_ms
                );
                // T9: bell after a long turn so the user knows it
                // finished while they were away.
                if live_approval && turn_started.elapsed().as_secs() >= 5 {
                    let _ = write!(out, "\x07");
                    let _ = out.flush();
                }
                let persist_err = store
                    .append("user", &clean)
                    .and_then(|()| store.append("assistant", &result.summary))
                    .err();
                if let Some(e) = persist_err {
                    if !persist_warned {
                        persist_warned = true;
                        if writeln!(out, "  (session not persisted: {e})").is_err() {
                            return;
                        }
                    }
                }
                if render_turn_body_to(out, &result, streamed_any, quiet_mode).is_err() {
                    return;
                }
                if live_approval {
                    let _ = write!(out, "\x1b]133;D;0\x07");
                    let _ = out.flush();
                }
                if let Some(kb_rel) = &deep_kb {
                    // FACT-lite citation check (D2): every URL in
                    // report.md must be in evidence.jsonl. Absence
                    // of either file is reported as NOT RUN, never
                    // silently passed.
                    let report = crate::research::read_kb_file(&cfg.workspace, kb_rel, "report.md");
                    let evidence =
                        crate::research::read_kb_file(&cfg.workspace, kb_rel, "evidence.jsonl");
                    let msg = match (report, evidence) {
                        (Some(r), Some(e)) => {
                            let (cited, orphans) = crate::research::verify_citations(&r, &e);
                            if orphans.is_empty() {
                                format!(
                                    "  deep: citations verified ({}/{} URLs in evidence) - report at {kb_rel}/report.md",
                                    cited.len(),
                                    cited.len()
                                )
                            } else {
                                format!(
                                    "  deep: CITATION CHECK FAILED - {} orphan URL(s) not in evidence: {}",
                                    orphans.len(),
                                    strip_terminal_controls(&orphans.join(", "))
                                )
                            }
                        }
                        _ => format!(
                            "  deep: citation check NOT RUN (report.md/evidence.jsonl missing under {kb_rel})"
                        ),
                    };
                    if writeln!(out, "{}", strip_terminal_controls(&msg)).is_err() {
                        return;
                    }
                }
                if tui_mode {
                    let (p, c, _cached, _reasoning, cost) = agent.usage_totals();
                    let usage = if agent.usage_turns() > 0 {
                        Some((p, c, cost))
                    } else {
                        None
                    };
                    if writeln!(
                        out,
                        "{}",
                        tui::frame(
                            "AUTOBUILD",
                            &result.summary,
                            &tui::status_bar_with_usage(
                                &cfg.provider,
                                &cfg.model,
                                agent.session_turns(),
                                usage,
                                agent.provider_reasoning_dropped(),
                            ),
                            terminal_width(),
                        )
                    )
                    .is_err()
                    {
                        return;
                    }
                }
            }
        }
    }
    let _ = writeln!(
        out,
        "{}",
        theme::paint(theme::TEXT_DIM, "  Autobuild session ended. Work local, ship proud.")
    );
}

/// Seed agent history from the on-disk session store, but only
/// when a store already exists. One-shot/benchmark runs in fresh
/// workspaces must not create state (or pollute patch captures);
/// workspaces with a prior interactive session resume continuity.
pub fn seed_from_store(agent: &mut Agent, store: &SessionStore) -> usize {
    if !store.path.exists() {
        return 0;
    }
    let turns = store.load_recent(12);
    let loaded = turns.len();
    let seeded = agent.seed_history(turns);
    // Window disclosure: a full window (12 loaded) may omit
    // earlier entries; count the store (16MiB-capped scan,
    // splash precedent) only then - a non-full window already
    // proves the whole parseable store was loaded.
    if loaded >= 12 {
        let (total, capped) = store.count_capped(16 * 1024 * 1024);
        agent.note_resume_omitted(total.saturating_sub(loaded), capped);
    }
    seeded
}

/// Approval consent is an exact trailing `--yes` token (its own
/// whitespace-delimited word at end of line), stripped once.
/// A mere mention of `--yes` inside the text never approves, and
/// content occurrences are never deleted.
pub fn strip_yes_token(input: &str) -> (String, bool) {
    let trimmed = input.trim_end();
    if let Some(rest) = trimmed.strip_suffix("--yes") {
        if rest.is_empty() || rest.ends_with(char::is_whitespace) {
            return (rest.trim().to_string(), true);
        }
    }
    (trimmed.to_string(), false)
}

/// Doctor's api-key segment: present-but-unused keys (mock,
/// unknown, or feature-less configurations never build an
/// HttpProvider) are marked unused instead of implying an
/// active credential. Pure for testability (env-free).
/// Classify one config file the way `merge_file` silently treats
/// it: absent (None, normal) vs present-but-ignored states.
/// Doctor surfaces these so a corrupt config cannot masquerade
/// as healthy defaults.
fn config_file_note(path: &std::path::Path) -> Option<&'static str> {
    const MAX_CONFIG_BYTES: u64 = 256 * 1024;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return Some("not a regular file");
    }
    use std::io::Read as _;
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return Some("unreadable"),
    };
    let mut bytes = Vec::new();
    if file.take(MAX_CONFIG_BYTES + 1).read_to_end(&mut bytes).is_err() {
        return Some("unreadable");
    }
    if bytes.len() as u64 > MAX_CONFIG_BYTES {
        return Some("truncated at 256KiB");
    }
    if std::str::from_utf8(&bytes).is_err() {
        return Some("invalid UTF-8 (ignored)");
    }
    None
}

fn doctor_key_line(has_key: bool, effective_http: bool, key_sendable: bool) -> String {
    if !has_key {
        "api key: none — local provider active".to_string()
    } else if effective_http && key_sendable {
        "api key: present (env, never stored)".to_string()
    } else if effective_http {
        // http_chat refuses whitespace/control keys pre-send
        // (cycles 258/269): present but unusable, say so.
        "api key: present (env, never stored; malformed: whitespace or control characters)"
            .to_string()
    } else {
        "api key: present (env, never stored; unused: not an http provider)".to_string()
    }
}

/// Redact credentials embedded in a display URL: userinfo
/// password (`scheme://user:***@host`) and sensitive query
/// values (`?api_key=***`). Doctor output is pasted into
/// bug reports/logs, where URL credentials must not survive
/// (OWASP Logging Cheat Sheet). Display-only; the dialed
/// endpoint itself is untouched.
fn redact_url_credentials(url: &str) -> String {
    let mut out = url.to_string();
    if let Some(scheme_end) = out.find("://") {
        let auth_start = scheme_end + 3;
        let auth_end = out[auth_start..]
            .find(|c| c == '/' || c == '?' || c == '#')
            .map(|i| auth_start + i)
            .unwrap_or(out.len());
        if let Some(at) = out[auth_start..auth_end].rfind('@') {
            let at = auth_start + at;
            if let Some(colon) = out[auth_start..at].find(':') {
                out.replace_range(auth_start + colon + 1..at, "***");
            }
        }
    }
    if let Some(q) = out.find('?') {
        let (head, rest) = out.split_at(q + 1);
        let (query, frag) = match rest.find('#') {
            Some(h) => (&rest[..h], &rest[h..]),
            None => (rest, ""),
        };
        let redacted: Vec<String> = query
            .split('&')
            .map(|pair| {
                let key = pair.split('=').next().unwrap_or(pair);
                let lk = key.to_ascii_lowercase();
                if pair.contains('=')
                    && matches!(
                        lk.as_str(),
                        "api_key"
                            | "apikey"
                            | "key"
                            | "token"
                            | "access_token"
                            | "password"
                            | "passwd"
                            | "secret"
                            | "auth"
                            | "authorization"
                    )
                {
                    format!("{key}=***")
                } else {
                    pair.to_string()
                }
            })
            .collect();
        out = format!("{head}{}{frag}", redacted.join("&"));
    }
    out
}

/// Doctor//model endpoint segment: an endpoint that is never
/// dialed is marked "(unused)"; one that IS dialed over
/// cleartext http:// is marked "(plaintext)" because the
/// API key travels unencrypted. Pure for testability.
/// Workspace display for doctor: a path that does not exist is
/// marked `(missing)` and an existing non-directory
/// `(not a directory)` (lessons-line parity), instead of
/// printing bare; stat-only, nothing is created.
/// Doctor suffix for the NOTES.md resume injection (cycle 301):
/// empty when absent (the norm), otherwise the loaded excerpt
/// size exactly as the loop will inject it, or why nothing
/// loads. Stat-first so a FIFO at NOTES.md is reported, not read.
fn notes_suffix_for(workspace: &std::path::Path) -> String {
    let path = workspace.join("NOTES.md");
    let Ok(meta) = std::fs::metadata(&path) else {
        return String::new();
    };
    if !meta.is_file() {
        return " notes: NOTES.md (not a regular file)".to_string();
    }
    match crate::agent::load_notes(workspace) {
        Some(loaded) => {
            let ex = &loaded.excerpt;
            // Parity with the checklist deferral (cycle 341):
            // an operator must see the unchecked count the
            // finish gate keys on, counted on the full capped
            // read (not the excerpt, whose elided middle hides
            // items); a capped read is a lower bound ("N+").
            let unchecked = loaded.unchecked;
            if unchecked > 0 {
                // Name the next unchecked item (parity with the
                // resume plan line): the count alone does not say
                // which feature a fresh session should pick up.
                let next = loaded.first_unchecked.clone().unwrap_or_default();
                let next_shown = if next.is_empty() {
                    "(empty item)".to_string()
                } else {
                    clip_display_line(&next, 60)
                };
                let unchecked_shown = if loaded.unchecked_at_least {
                    format!("{unchecked}+")
                } else {
                    unchecked.to_string()
                };
                format!(
                    " notes: NOTES.md ({} chars loaded, {unchecked_shown} unchecked) next: {next_shown}",
                    ex.chars().count()
                )
            } else {
                format!(" notes: NOTES.md ({} chars loaded)", ex.chars().count())
            }
        }
        None => " notes: NOTES.md (present, nothing loaded)".to_string(),
    }
}

fn workspace_display_for(path: &std::path::Path) -> String {
    let shown = clip_display_line(&path.display().to_string(), 120);
    if path.is_dir() {
        shown
    } else if path.exists() {
        format!("{shown} (not a directory)")
    } else {
        format!("{shown} (missing)")
    }
}

/// Provider display for doctor//model: an empty/whitespace
/// provider name (factory default = http) renders as
/// `(default)` instead of a blank.
fn provider_display_for(provider: &str) -> String {
    if provider.trim().is_empty() {
        "(default)".to_string()
    } else {
        clip_display_line(provider, 120)
    }
}

/// Model display for doctor//model: an empty/whitespace model
/// renders as `(empty)` instead of a blank (endpoint parity).
/// /model one-line rendering (cycles 126/121 marks plus
/// the cycle-588 sticky reasoning-drop mark, presence-
/// only like doctor's segments).
fn model_line(cfg: &Config, effective_name: &str, reasoning_dropped: bool) -> String {
    // Endpoint is only dialed by an actual http provider
    // (the effective name in parens); mark it unused for
    // mock/error alike, as doctor does (cycle 126).
    let endpoint_display = endpoint_display_for(&cfg.endpoint, effective_name == "http");
    // Configured-name unknown mark, parity with doctor
    // (cycle 121): "(error)" alone does not say which
    // values are expected.
    let provider_display = provider_display_for(&cfg.provider);
    let provider_display = if matches!(
        crate::provider::normalize_provider_name(&cfg.provider).as_str(),
        "http" | "mock" | ""
    ) {
        provider_display
    } else {
        format!("{provider_display} (unknown: expected http or mock)")
    };
    let reasoning_suffix = if reasoning_dropped {
        " reasoning=dropped (sticky after empty replies)"
    } else {
        ""
    };
    format!(
        "provider={} ({}) model={} endpoint={}{}",
        provider_display,
        clip_display_line(effective_name, 120),
        model_display_for(&cfg.model),
        endpoint_display,
        reasoning_suffix
    )
}

fn model_display_for(model: &str) -> String {
    if model.trim().is_empty() {
        "(empty)".to_string()
    } else {
        clip_display_line(model, 120)
    }
}

fn endpoint_display_for(endpoint: &str, dialed: bool) -> String {
    // An empty/whitespace endpoint must not render as a blank
    // (indistinguishable from a rendering bug); mark it so the
    // existing (unused)/(plaintext) suffixes still read sensibly.
    let shown = if endpoint.trim().is_empty() {
        "(empty)".to_string()
    } else {
        clip_display_line(&redact_url_credentials(endpoint), 120)
    };
    if !dialed {
        format!("{shown} (unused)")
    } else if endpoint
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("http://")
    {
        format!("{shown} (plaintext)")
    } else {
        shown
    }
}

/// Doctor segment for operator permission policy (only when
/// any list is non-empty; empty policy renders nothing).
fn permission_policy_suffix(cfg: &Config) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !cfg.deny_tools.is_empty() {
        parts.push(format!("deny:{}", cfg.deny_tools.join(",")));
    }
    if !cfg.allow_tools.is_empty() {
        parts.push(format!("allow:{}", cfg.allow_tools.join(",")));
    }
    if !cfg.allow_shell_prefixes.is_empty() {
        parts.push(format!("shellpfx:{}", cfg.allow_shell_prefixes.join(",")));
    }
    if cfg.sandbox_shell {
        parts.push("sandbox:1".to_string());
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" policy={}", parts.join(" "))
    }
}

/// Doctor segment for external MCP servers (presence-only:
/// shown only when the operator configured servers).
fn mcp_servers_suffix(cfg: &Config) -> String {
    if cfg.mcp_servers.is_empty() {
        String::new()
    } else {
        let names: Vec<&str> = cfg.mcp_servers.iter().map(|s| s.name.as_str()).collect();
        format!(
            " mcp={} ({} server(s), operator-configured)",
            names.join(","),
            names.len()
        )
    }
}

pub fn doctor(cfg: &Config) -> String {
    doctor_with_usage(cfg, None, false)
}

/// Doctor line with an optional session-usage segment (turns,
/// prompt+completion tokens, cost) for the REPL dispatch, which
/// owns the accumulating Agent. Presence-only like undo=: no
/// segment before the first turn.
fn doctor_with_usage(
    cfg: &Config,
    usage: Option<(usize, u64, u64, f64)>,
    reasoning_dropped: bool,
) -> String {
    let api_key = cfg.api_key();
    let has_key = api_key.is_some();
    let key_sendable = api_key
        .as_deref()
        .map(crate::provider::api_key_sendable)
        .unwrap_or(false);
    // Effective http path, mirroring the factory arms: an
    // http-family provider name with the feature compiled in
    // (the key itself only matters when present).
    let effective_http = matches!(
        crate::provider::normalize_provider_name(&cfg.provider).as_str(),
        "http" | ""
    ) && cfg!(feature = "http");
    let key = doctor_key_line(has_key, effective_http, key_sendable);
    // Capability transparency: surface the configured runtime state
    // (effort, verification gate, episodic memory, tool surface,
    // compiled-in http support) instead of making users guess.
    let verify_cmds = cfg.effective_verify_commands();
    let verify = if verify_cmds.is_empty() {
        "off".to_string()
    } else {
        // Marked clip (was a silent 60-char take): transparency
        // values must not flood one line, nor hide truncation.
        let cmd = clip_display_line(&verify_cmds.join(" | "), 60);
        // Mirror the gate's consent predicate (allow_shell ||
        // verify_trusted): a shell-allowed command is consented.
        if cfg.verify_trusted {
            format!("{cmd} (trusted)")
        } else if cfg.allow_shell {
            format!("{cmd} (shell allowed)")
        } else {
            format!("{cmd} (needs shell consent)")
        }
    };
    let lessons_path = clip_display_line(&cfg.lessons_file, 120);
    let lessons_trust = if cfg.lessons_trusted { "trusted" } else { "untrusted" };
    let lessons = if cfg.lessons_file.trim().is_empty() {
        "off".to_string()
    } else {
        match crate::agent::load_lessons_excerpt(&cfg.workspace, &cfg.lessons_file, cfg.lessons_trusted) {
            Some(ex) => format!(
                "{} ({} chars loaded) ({})",
                lessons_path,
                ex.chars().count(),
                lessons_trust
            ),
            None => {
                // Distinguish why nothing loaded: jailed-out
                // (untrusted resolution refused), absent, or
                // present-but-empty/unreadable. "(missing)" for
                // all three hid real configuration problems.
                // Shared with the resume plan line (cycle 496).
                let state = crate::agent::lessons_unloaded_state(
                    &cfg.workspace,
                    &cfg.lessons_file,
                    cfg.lessons_trusted,
                )
                .unwrap_or("missing");
                format!("{lessons_path} ({state}) ({lessons_trust})")
            }
        }
    };
    // Unknown providers (factory ErrorProvider since cycle 97)
    // must be marked here, not discovered at first chat.
    let provider_display = provider_display_for(&cfg.provider);
    let provider = if matches!(
        crate::provider::normalize_provider_name(&cfg.provider).as_str(),
        "http" | "mock" | ""
    ) {
        provider_display
    } else {
        format!("{provider_display} (unknown: expected http or mock)")
    };
    // Effort is only sent on a real HttpProvider request:
    // http-family provider + key + http feature compiled in
    // (the factory's exact HttpProvider arm). Mock, no-key
    // fallback, unknown provider, and feature-less builds
    // never send it; don't claim it.
    let effort = crate::provider::reasoning_effort_for(&cfg.model);
    // Mirror http_chat's pre-send guards: a blank model, an
    // unsendable endpoint, or an unsendable key refuses before
    // any request, so the effort cannot claim to be sent in
    // those configurations.
    let effort_sent = effective_http
        && key_sendable
        && crate::provider::model_sendable(&cfg.model)
        && crate::provider::endpoint_sendable(&cfg.endpoint);
    let effort_display = if effort_sent {
        effort.to_string()
    } else {
        format!("{effort} (not sent)")
    };
    // The endpoint is only dialed on the same HttpProvider arm
    // effort is sent on; mark it unused everywhere else (and
    // plaintext when dialed over cleartext http://).
    let endpoint_display = endpoint_display_for(&cfg.endpoint, effort_sent);
    // Config files merge_file would silently ignore (invalid
    // UTF-8, non-regular, oversized) must not read as healthy
    // defaults; absent files are normal and stay unmentioned.
    let mut config_notes: Vec<String> = Vec::new();
    if let Some(home) = crate::config::home_dir() {
        if let Some(reason) = config_file_note(&home.join(".autocodes").join("config")) {
            config_notes.push(format!("home config: {reason}"));
        }
    }
    if let Some(reason) =
        config_file_note(&cfg.workspace.join(".autobuild").join("config"))
    {
        config_notes.push(format!("workspace config: {reason}"));
    }
    if !cfg.ignored_untrusted.is_empty() {
        config_notes.push(format!(
            "ignored untrusted repo config keys (operator-only): {}",
            cfg.ignored_untrusted.join(", ")
        ));
    }
    let config_suffix = if config_notes.is_empty() {
        String::new()
    } else {
        format!(" config_files: {}", config_notes.join("; "))
    };
    // NOTES.md resume injection (cycle 301) must be visible here:
    // an operator should see that ~6k chars of workspace notes
    // will enter every run's context. Presence-only segment
    // (absent is the norm, like config_files).
    let notes_suffix = notes_suffix_for(&cfg.workspace);
    // Session-store state (splash parity, cycle 336): absent
    // .autobuild stays silent (the norm); a present store
    // shows its exact capped count, and a blocked store
    // (symlinked/non-regular/unreadable session path) says blocked -
    // never a misleading zero indistinguishable from empty.
    let sessions_suffix = if cfg.workspace.join(".autobuild").exists() {
        let store = crate::session_store::SessionStore::new(&cfg.workspace);
        if store.blocked() {
            " sessions=blocked (resume disabled)".to_string()
        } else {
            let (n, capped) = store.count_capped(16 * 1024 * 1024);
            if capped {
                format!(" sessions={n}+ entr(ies) on disk (first 16MiB counted)")
            } else {
                format!(" sessions={n} entr(ies) on disk")
            }
        }
    } else {
        String::new()
    };
    // Undo-journal state (presence-only, like notes/sessions):
    // a persisted journal means the last turn can still be
    // rewound after a restart — recovery state should be
    // visible before it is needed. Bounded tail load.
    let undo_depth = crate::agent::load_undo_frames(&cfg.workspace).len();
    let undo_suffix = if undo_depth > 0 {
        format!(" undo={undo_depth} turn(s) undoable (/undo)")
    } else if crate::agent::undo_journal_blocked(&cfg.workspace) {
        " undo: blocked (journal unavailable) (/undo)".to_string()
    } else {
        String::new()
    };
    let usage_suffix = match usage {
        Some((turns, p, c, cost)) if turns > 0 => {
            format!(" usage={turns} turn(s) tok {p}+{c} (${cost:.4}) (/usage)")
        }
        _ => String::new(),
    };
    // Sticky reasoning-drop state (cycle 587, presence-
    // only like undo=/usage=): after empty-reply traps the
    // http provider stops requesting reasoning for the
    // rest of the session (cycle 584); that degraded mode
    // must be visible instead of silent.
    let reasoning_suffix = if reasoning_dropped {
        " reasoning=dropped (sticky after empty replies)".to_string()
    } else {
        String::new()
    };
    let prof = cfg.model_profile();
    let profile_suffix = format!(
        " context={}tok max_out={}tok temp={} swarm_worker={}",
        prof.context_window_tokens, prof.max_output_tokens, cfg.temperature,
        if cfg.swarm_worker_model.is_empty() { "inherit" } else { cfg.swarm_worker_model.as_str() }
    );
    let policy_suffix = permission_policy_suffix(cfg);
    let mcp_suffix = mcp_servers_suffix(cfg);
    let budget_suffix = if cfg.max_wall_seconds > 0 || cfg.max_total_tokens > 0 || cfg.max_cost_usd > 0.0 {
        format!(
            " budgets=wall:{}s tok:{} cost:${:.2}",
            cfg.max_wall_seconds, cfg.max_total_tokens, cfg.max_cost_usd
        )
    } else {
        String::new()
    };
    format!(
        "workspace={} provider={} model={} endpoint={} max_turns={} auto_approve={} shell={} {key} | effort={} verify={} lessons={} tools={} http_feature={} shell_timeout={}s{config_suffix}{notes_suffix}{sessions_suffix}{undo_suffix}{usage_suffix}{reasoning_suffix}{profile_suffix}{budget_suffix}{policy_suffix}{mcp_suffix}",
        workspace_display_for(&cfg.workspace),
        provider,
        model_display_for(&cfg.model),
        endpoint_display,
        cfg.max_turns,
        cfg.auto_approve,
        if cfg.allow_shell { "allowed" } else { "disabled" },
        effort_display,
        verify,
        lessons,
        crate::provider::tool_definitions().len(),
        if cfg!(feature = "http") { "on" } else { "off" },
        cfg.shell_timeout
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_turn_strips_terminal_escape_sequences() {
        // File/shell content flows into tool_output/preview
        // verbatim; raw ESC/control bytes would execute as
        // terminal commands (clear screen, fake prompts, OSC
        // hyperlinks — CWE-150). Rendering must strip control
        // chars (keeping \n and \t) from every untrusted field.
        let result = crate::agent::TurnResult {
            plan: vec!["step \u{1b}[2Jone".to_string()],
            summary: "done\u{1b}[31mred".to_string(),
            tool_output: Some("output \u{1b}]8;;http://evil\u{7}link\n".to_string()),
            preview: Some("+ added\u{1b}[2Jline\n".to_string()),
            elapsed_ms: 3,
            tool_calls: 1,
            provider_name: "mock".to_string(),
            prompt_tokens: 10,
            completion_tokens: 5,
            cached_tokens: 0,
            reasoning_tokens: 0,
            reasoning_dropped: false,
            cost_usd: 0.0,
        };
        let mut buf: Vec<u8> = Vec::new();
        render_turn_to(&mut buf, "prompt\u{1b}[2Jx", &result).unwrap();
        assert!(
            !buf.contains(&0x1b),
            "raw ESC reached the terminal: {:?}",
            String::from_utf8_lossy(&buf)
        );
        assert!(!buf.contains(&0x07), "BEL reached the terminal");
        let text = String::from_utf8_lossy(&buf);
        assert!(text.contains("evil") && text.contains("link"), "text content lost: {text}");
    }

    #[test]
    fn render_turn_perf_line_marks_reasoning_dropped() {
        // Perf-line dropped mark (cycle 592): a turn ending
        // with the provider's sticky reasoning drop set
        // (cycle 584) names it in the perf line; normal
        // turns keep the long-standing shape. The suffix
        // sits after the optional reasoning count, which
        // the benchmark PERF_RE tolerates (unanchored end).
        let mk = |dropped: bool| crate::agent::TurnResult {
            plan: vec![],
            summary: "done".to_string(),
            tool_output: None,
            preview: None,
            elapsed_ms: 3,
            tool_calls: 1,
            provider_name: "http".to_string(),
            prompt_tokens: 10,
            completion_tokens: 5,
            cached_tokens: 0,
            reasoning_tokens: 7,
            cost_usd: 0.0,
            reasoning_dropped: dropped,
        };
        let mut buf: Vec<u8> = Vec::new();
        render_turn_to(&mut buf, "p", &mk(true)).unwrap();
        let text = String::from_utf8_lossy(&buf).into_owned();
        assert!(text.contains("reasoning=dropped"), "dropped unmarked in perf line: {text}");
        assert!(text.contains("reasoning 7"), "reasoning count lost: {text}");
        let mut buf: Vec<u8> = Vec::new();
        render_turn_to(&mut buf, "p", &mk(false)).unwrap();
        let text = String::from_utf8_lossy(&buf).into_owned();
        assert!(!text.contains("reasoning=dropped"), "phantom mark: {text}");
    }

    #[test]
    fn render_turn_to_survives_broken_writer() {
        // render_turn used println! (panics on EPIPE): piping
        // one-shot/REPL output to `head` crashed the process
        // instead of stopping rendering gracefully.
        struct BrokenWriter;
        impl std::io::Write for BrokenWriter {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let result = crate::agent::TurnResult {
            plan: vec!["step one".to_string()],
            summary: "done".to_string(),
            tool_output: Some("output line\n".to_string()),
            preview: None,
            elapsed_ms: 3,
            tool_calls: 1,
            provider_name: "mock".to_string(),
            prompt_tokens: 10,
            completion_tokens: 5,
            cached_tokens: 0,
            reasoning_tokens: 0,
            reasoning_dropped: false,
            cost_usd: 0.0,
        };
        let mut sink = BrokenWriter;
        assert!(render_turn_to(&mut sink, "hello", &result).is_err());
        let mut buf: Vec<u8> = Vec::new();
        render_turn_to(&mut buf, "hello", &result).unwrap();
        let text = String::from_utf8_lossy(&buf);
        assert!(text.contains("done") && text.contains("perf 3ms"), "{text}");
    }

    #[test]
    fn edit_distance_pins() {
        // Direct pins (cycle 880) over the extracted pure
        // core: classic Levenshtein over chars (no
        // transposition discount), symmetric, empty-string
        // edges, and multibyte counted per char.
        assert_eq!(edit_distance("", ""), 0);
        assert_eq!(edit_distance("abc", "abc"), 0);
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("abc", ""), 3);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        assert_eq!(edit_distance("flaw", "lawn"), 2);
        assert_eq!(edit_distance("ab", "ba"), 2);
        assert_eq!(edit_distance("/usag", "/usage"), 1);
        assert_eq!(edit_distance("/boguscmd", "/usage"), edit_distance("/usage", "/boguscmd"));
        assert_eq!(edit_distance("caf\u{e9}", "cafe"), 1);
        assert_eq!(edit_distance("\u{1f600}a", "\u{1f600}b"), 1);
        assert_eq!(edit_distance("aaaa", "bbbb"), 4);
    }

    #[test]
    fn doctor_key_line_pins() {
        // Direct pins (cycle 879): the api-key doctor segment
        // had composed coverage. Truth table: no key always
        // reads none/local regardless of the other flags;
        // http+sendable reads present; http+unsendable reads
        // malformed; non-http reads unused even when sendable.
        for (h, e, s) in [
            (false, false, false),
            (false, true, true),
            (false, true, false),
        ] {
            assert_eq!(
                doctor_key_line(h, e, s),
                "api key: none — local provider active",
                "{h} {e} {s}"
            );
        }
        assert_eq!(
            doctor_key_line(true, true, true),
            "api key: present (env, never stored)"
        );
        assert_eq!(
            doctor_key_line(true, true, false),
            "api key: present (env, never stored; malformed: whitespace or control characters)"
        );
        for s in [true, false] {
            assert_eq!(
                doctor_key_line(true, false, s),
                "api key: present (env, never stored; unused: not an http provider)",
                "sendable={s}"
            );
        }
    }

    #[test]
    fn notes_suffix_pins() {
        // Direct pins (cycle 877): the doctor notes segment
        // had composed coverage. Semantics: absent is silent,
        // non-regular is named, present-but-unloadable says
        // so, loaded notes report the exact excerpt size the
        // loop injects plus the unchecked count and next
        // item with doctor/loop parity.
        let dir = std::env::temp_dir().join(format!("ab-notessfx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        assert_eq!(notes_suffix_for(&dir), "");

        std::fs::create_dir(dir.join("NOTES.md")).unwrap();
        assert_eq!(
            notes_suffix_for(&dir),
            " notes: NOTES.md (not a regular file)"
        );
        std::fs::remove_dir(dir.join("NOTES.md")).unwrap();

        std::fs::write(dir.join("NOTES.md"), "").unwrap();
        assert_eq!(
            notes_suffix_for(&dir),
            " notes: NOTES.md (present, nothing loaded)"
        );

        std::fs::write(dir.join("NOTES.md"), "plain notes here\n").unwrap();
        let loaded = crate::agent::load_notes(&dir).expect("loads");
        assert_eq!(
            notes_suffix_for(&dir),
            format!(" notes: NOTES.md ({} chars loaded)", loaded.excerpt.chars().count())
        );

        std::fs::write(
            dir.join("NOTES.md"),
            "plan\n- [ ] task one\n- [x] done\n- [ ] task two\n",
        )
        .unwrap();
        let loaded = crate::agent::load_notes(&dir).expect("loads");
        assert_eq!(
            notes_suffix_for(&dir),
            format!(
                " notes: NOTES.md ({} chars loaded, 2 unchecked) next: task one",
                loaded.excerpt.chars().count()
            )
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn provider_and_model_display_pins() {
        // Direct pins (cycle 876): provider/model display
        // segments had composed doctor/model coverage.
        // Empty provider renders (default), empty model
        // renders (empty), values pass through clipped at
        // 120 chars with controls stripped.
        assert_eq!(provider_display_for(""), "(default)");
        assert_eq!(provider_display_for("   "), "(default)");
        assert_eq!(provider_display_for("mock"), "mock");
        assert_eq!(provider_display_for("HtTp-X"), "HtTp-X");
        assert_eq!(provider_display_for("mo\u{1b}ck"), "mock");
        let long_p = "p".repeat(150);
        assert_eq!(
            provider_display_for(&long_p),
            format!("{}… (+30 chars)", "p".repeat(120))
        );

        assert_eq!(model_display_for(""), "(empty)");
        assert_eq!(model_display_for("  "), "(empty)");
        assert_eq!(model_display_for("gpt-x"), "gpt-x");
        assert_eq!(model_display_for("a\u{7}b"), "ab");
        let long_m = "m".repeat(130);
        assert_eq!(
            model_display_for(&long_m),
            format!("{}… (+10 chars)", "m".repeat(120))
        );
    }

    #[test]
    fn endpoint_and_workspace_display_pins() {
        // Direct pins (cycle 875): doctor/model display
        // segments had composed coverage. Endpoint: undialed
        // endpoints marked (unused), dialed cleartext marked
        // (plaintext) case-insensitively after leading space,
        // empty renders (empty), credentials redacted inside.
        // Workspace: missing/not-a-directory marked, existing
        // dirs bare.
        assert_eq!(
            endpoint_display_for("https://api.example.com", true),
            "https://api.example.com"
        );
        assert_eq!(
            endpoint_display_for("http://localhost:9/x", true),
            "http://localhost:9/x (plaintext)"
        );
        assert_eq!(
            endpoint_display_for("HTTP://LOCALHOST/x", true),
            "HTTP://LOCALHOST/x (plaintext)"
        );
        assert_eq!(
            endpoint_display_for("  http://x", true),
            "  http://x (plaintext)"
        );
        assert_eq!(
            endpoint_display_for("http://x", false),
            "http://x (unused)"
        );
        assert_eq!(endpoint_display_for("https://x", false), "https://x (unused)");
        assert_eq!(endpoint_display_for("", true), "(empty)");
        assert_eq!(endpoint_display_for("   ", false), "(empty) (unused)");
        assert_eq!(
            endpoint_display_for("https://user:pw@h.example/", true),
            "https://user:***@h.example/"
        );
        let long_ep = format!("https://{}.example/", "a".repeat(140));
        let shown = endpoint_display_for(&long_ep, true);
        assert!(shown.contains("… (+"), "long endpoint not clipped: {shown}");
        assert!(shown.starts_with("https://aaaa"), "{shown}");

        let dir = std::env::temp_dir().join(format!("ab-wsdisp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("f.txt");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(workspace_display_for(&dir), dir.display().to_string());
        assert_eq!(
            workspace_display_for(&file),
            format!("{} (not a directory)", file.display())
        );
        let missing = dir.join("missing");
        assert_eq!(
            workspace_display_for(&missing),
            format!("{} (missing)", missing.display())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn strip_and_redact_pins() {
        // Direct pins (cycle 874): terminal-control stripping
        // and URL credential redaction had composed coverage
        // through display/doctor paths. Semantics: C0/C1/DEL
        // controls drop except tab/newline; userinfo password
        // and secret query values mask to *** with keys and
        // fragments preserved.
        assert_eq!(strip_terminal_controls("a\u{1b}[31mb\u{7}c"), "a[31mbc");
        assert_eq!(strip_terminal_controls("x\u{7f}y\u{85}z"), "xyz");
        assert_eq!(strip_terminal_controls("tab\tnewline\nkept"), "tab\tnewline\nkept");
        assert_eq!(strip_terminal_controls(""), "");
        assert_eq!(strip_terminal_controls("plain"), "plain");

        assert_eq!(
            redact_url_credentials("https://user:s3cret@example.com/path?x=1"),
            "https://user:***@example.com/path?x=1"
        );
        assert_eq!(
            redact_url_credentials("https://user@example.com/"),
            "https://user@example.com/"
        );
        assert_eq!(
            redact_url_credentials("https://user:@example.com/"),
            "https://user:***@example.com/"
        );
        assert_eq!(
            redact_url_credentials("https://a:b@c@d.example/"),
            "https://a:***@d.example/"
        );
        assert_eq!(
            redact_url_credentials("https://example.com/?api_key=zzz&ok=1&Token=abc#frag"),
            "https://example.com/?api_key=***&ok=1&Token=***#frag"
        );
        assert_eq!(
            redact_url_credentials("https://example.com/?password"),
            "https://example.com/?password"
        );
        assert_eq!(
            redact_url_credentials("http://host/p?secret=1&secret=2"),
            "http://host/p?secret=***&secret=***"
        );
        assert_eq!(redact_url_credentials("no-query"), "no-query");
        assert_eq!(redact_url_credentials(""), "");
    }

    #[test]
    fn display_line_helpers_pins() {
        // Direct pins (cycle 873): clip/bound display helpers
        // had composed display-net coverage. Semantics:
        // controls stripped before counting, char-counted
        // clip with quantified remainder, head+tail keep
        // with exact elision count, max clamped to >= 3.
        assert_eq!(clip_display_line("abc", 3), "abc");
        assert_eq!(clip_display_line("abcd", 3), "abc… (+1 chars)");
        assert_eq!(clip_display_line("", 5), "");
        assert_eq!(
            clip_display_line("\u{e9}".repeat(10).as_str(), 4),
            format!("{}… (+6 chars)", "\u{e9}".repeat(4))
        );
        assert_eq!(clip_display_line("a\u{1b}[31mb", 80), "a[31mb");
        assert_eq!(clip_display_line("tab\tnewline\nkept", 80), "tab\tnewline\nkept");

        let ten: Vec<String> = (0..10).map(|i| format!("L{i}")).collect();
        let text = ten.join("\n");
        let five = bounded_display_lines(&text, 5);
        assert_eq!(
            five,
            vec![
                "L0".to_string(),
                "L1".to_string(),
                "… (6 lines elided in display)".to_string(),
                "L8".to_string(),
                "L9".to_string(),
            ]
        );
        let three = bounded_display_lines(&text, 3);
        assert_eq!(three, vec!["L0", "… (8 lines elided in display)", "L9"]);
        // max below 3 clamps to 3.
        assert_eq!(bounded_display_lines(&text, 0), three);
        assert_eq!(bounded_display_lines(&text, 1), three);
        // At/under cap: identity.
        assert_eq!(bounded_display_lines("a\nb", 5), vec!["a", "b"]);
        assert!(bounded_display_lines("", 5).is_empty());
        assert_eq!(bounded_display_lines("only", 3), vec!["only"]);
    }

    #[test]
    fn doctor_display_helpers_pin_net() {
        // Doctor display-helper pins (cycle 762): the
        // workspace/provider/model/endpoint/notes display
        // helpers were exercised only through composed
        // doctor() output (cycles 663/689); their own edge
        // semantics are pinned directly here: missing and
        // non-directory workspace marks, blank provider/
        // model fallbacks, endpoint (empty)/(unused)/
        // (plaintext) marks with credential redaction in
        // userinfo and query values, and the notes suffix
        // branches (absent, non-regular, unchecked count
        // with next item, all-checked, long-item clipping).
        let base = std::env::temp_dir().join(format!("ab-docdisp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        assert_eq!(workspace_display_for(&base), base.display().to_string());
        let file = base.join("f.txt");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(
            workspace_display_for(&file),
            format!("{} (not a directory)", file.display())
        );
        let missing = base.join("nope");
        assert_eq!(
            workspace_display_for(&missing),
            format!("{} (missing)", missing.display())
        );
        assert_eq!(provider_display_for(""), "(default)");
        assert_eq!(provider_display_for("   "), "(default)");
        assert_eq!(provider_display_for("mock"), "mock");
        assert_eq!(model_display_for(""), "(empty)");
        assert_eq!(model_display_for("  "), "(empty)");
        assert_eq!(model_display_for("some/model"), "some/model");
        assert_eq!(endpoint_display_for("", true), "(empty)");
        assert_eq!(endpoint_display_for("", false), "(empty) (unused)");
        assert_eq!(endpoint_display_for("https://h/v1", true), "https://h/v1");
        assert_eq!(
            endpoint_display_for("https://h/v1", false),
            "https://h/v1 (unused)"
        );
        assert_eq!(
            endpoint_display_for("http://h/v1", true),
            "http://h/v1 (plaintext)"
        );
        assert_eq!(
            endpoint_display_for("HTTP://h/v1", true),
            "HTTP://h/v1 (plaintext)"
        );
        assert!(endpoint_display_for(" http://h/v1", true).ends_with("(plaintext)"));
        assert_eq!(
            endpoint_display_for("https://user:pass@h/v1", true),
            "https://user:***@h/v1"
        );
        assert_eq!(
            endpoint_display_for("https://h/v1?api_key=sekrit&x=1", true),
            "https://h/v1?api_key=***&x=1"
        );
        assert_eq!(
            endpoint_display_for("https://h/v1?TOKEN=sekrit", true),
            "https://h/v1?TOKEN=***"
        );
        assert_eq!(
            endpoint_display_for("https://h/v1?token", true),
            "https://h/v1?token"
        );
        // Notes suffix branches.
        assert_eq!(notes_suffix_for(&base), "");
        std::fs::create_dir_all(base.join("NOTES.md")).unwrap();
        assert_eq!(
            notes_suffix_for(&base),
            " notes: NOTES.md (not a regular file)"
        );
        std::fs::remove_dir_all(base.join("NOTES.md")).unwrap();
        std::fs::write(base.join("NOTES.md"), "").unwrap();
        let s = notes_suffix_for(&base);
        assert!(
            s == " notes: NOTES.md (0 chars loaded)"
                || s == " notes: NOTES.md (present, nothing loaded)",
            "empty-file suffix: {s}"
        );
        std::fs::write(base.join("NOTES.md"), "- [ ] first task\n- [x] done\n").unwrap();
        let s = notes_suffix_for(&base);
        assert!(s.contains("1 unchecked"), "{s}");
        assert!(s.contains("next: first task"), "{s}");
        assert!(s.contains("chars loaded"), "{s}");
        std::fs::write(base.join("NOTES.md"), "- [x] done\n").unwrap();
        let s = notes_suffix_for(&base);
        assert!(s.contains("chars loaded"), "{s}");
        assert!(!s.contains("unchecked"), "{s}");
        let long = format!("- [ ] {}\n", "y".repeat(200));
        std::fs::write(base.join("NOTES.md"), long).unwrap();
        let s = notes_suffix_for(&base);
        assert!(!s.contains(&"y".repeat(200)), "{s}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn repl_loop_turn_usage_tui_help_pins() {
        // Turn-render/usage/help pins (cycle 748): a plain
        // mock turn renders its plan/summary, persists, and
        // /usage afterwards reports the accumulated turn
        // count; tui_mode frames the turn with a usage
        // status bar; /help lists the slash surface.
        fn run_input_tui(
            workspace: &std::path::Path,
            input: &[u8],
            tui: bool,
        ) -> String {
            let mut cfg = Config::default();
            cfg.workspace = workspace.to_path_buf();
            cfg.provider = "mock".to_string();
            cfg.model = "test-model".to_string();
            let mut cursor = std::io::Cursor::new(input.to_vec());
            let mut out: Vec<u8> = Vec::new();
            run_session_io(&mut cursor, &mut out, &cfg, tui);
            String::from_utf8_lossy(&out).into_owned()
        }
        let base = std::env::temp_dir().join(format!("ab-replturn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        // One mock turn, then /usage and /doctor.
        let text = run_input_tui(&base, b"hello there\n/usage\n/doctor\n/exit\n", false);
        assert!(text.contains("Draft plan"), "{text}");
        assert!(
            text.contains("usage: 1 turn(s) · tok 0+0 · cached 0 (0% of prompt) · reasoning 0 · $0.0000"),
            "{text}");
        assert!(text.contains("provider=mock"), "{text}");
        // Mock turns report zero tokens, so /usage after two
        // turns still reads tok 0+0 but counts both turns.
        let text = run_input_tui(&base, b"one\ntwo\n/usage\n/exit\n", false);
        assert!(text.contains("usage: 2 turn(s)"), "{text}");
        // TUI mode: turn renders inside a frame whose status
        // bar carries provider, model and usage after a turn.
        let text = run_input_tui(&base, b"hello there\n/exit\n", true);
        assert!(text.contains("AUTOBUILD"), "{text}");
        assert!(text.contains("mock"), "{text}");
        assert!(text.contains("test-model"), "{text}");
        // /help lists the slash surface.
        let mut cfg = Config::default();
        cfg.workspace = base.to_path_buf();
        cfg.provider = "mock".to_string();
        let mut cursor = std::io::Cursor::new(b"/help\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut cursor, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out).into_owned();
        for needle in ["/help", "/doctor", "/model", "/usage", "/undo", "/traces", "/clear", "/theme", "/tools", "/exit"] {
            assert!(text.contains(needle), "help missing {needle}: {text}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn repl_loop_counted_undo_theme_tui_pins() {
        // Counted-undo/theme/TUI pins (cycle 747): /undo N
        // pops up to N frames aggregating skipped names,
        // /theme lists the palette roles, and tui_mode
        // prints the framed splash with the status bar.
        fn run_input_tui(
            workspace: &std::path::Path,
            input: &[u8],
            tui: bool,
        ) -> String {
            let mut cfg = Config::default();
            cfg.workspace = workspace.to_path_buf();
            cfg.provider = "mock".to_string();
            cfg.model = "test-model".to_string();
            let mut cursor = std::io::Cursor::new(input.to_vec());
            let mut out: Vec<u8> = Vec::new();
            run_session_io(&mut cursor, &mut out, &cfg, tui);
            String::from_utf8_lossy(&out).into_owned()
        }
        let base = std::env::temp_dir().join(format!("ab-replcnt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join(".autobuild")).unwrap();
        std::fs::write(base.join("a.txt"), "new-a\n").unwrap();
        std::fs::write(base.join("b.txt"), "new-b\n").unwrap();
        // b64("old-a\n") = b2xkLWEK ; b64("old-b\n") = b2xkLWI=
        let journal = concat!(
            "{\"path\":\"a.txt\",\"exists\":true,\"data_b64\":\"b2xkLWEK\"}\n{\"frame\":true}\n",
            "{\"path\":\"b.txt\",\"exists\":true,\"data_b64\":\"b2xkLWIK\"}\n{\"frame\":true}\n",
        );
        std::fs::write(base.join(".autobuild").join("undo.jsonl"), journal).unwrap();
        let text = run_input_tui(&base, b"/undo 2\n/exit\n", false);
        assert!(text.contains("undo: restored b.txt"), "{text}");
        assert!(text.contains("undo: restored a.txt"), "{text}");
        assert_eq!(std::fs::read_to_string(base.join("a.txt")).unwrap(), "old-a\n");
        assert_eq!(std::fs::read_to_string(base.join("b.txt")).unwrap(), "old-b\n");
        // Count larger than depth: pops what exists, no error
        // line and no nothing-to-undo line.
        std::fs::write(base.join("a.txt"), "new-a2\n").unwrap();
        std::fs::write(
            base.join(".autobuild").join("undo.jsonl"),
            "{\"path\":\"a.txt\",\"exists\":true,\"data_b64\":\"b2xkLWEK\"}\n{\"frame\":true}\n",
        )
        .unwrap();
        let text = run_input_tui(&base, b"/undo 20\n/exit\n", false);
        assert!(text.contains("undo: restored a.txt"), "{text}");
        assert!(!text.contains("undo: nothing to undo"), "{text}");
        assert!(!text.contains("invalid count"), "{text}");
        assert_eq!(std::fs::read_to_string(base.join("a.txt")).unwrap(), "old-a\n");
        // /theme lists the palette header and a role row.
        let text = run_input_tui(&base, b"/theme\n/exit\n", false);
        assert!(text.contains("Automata navy/amber system:"), "{text}");
        assert!(text.contains("accent"), "{text}");
        // TUI splash frame with status bar.
        let text = run_input_tui(&base, b"/exit\n", true);
        assert!(text.contains("AUTOBUILD — Automata"), "{text}");
        assert!(text.contains("mock"), "{text}");
        assert!(text.contains("test-model"), "{text}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn repl_loop_undo_traces_persistence_pins() {
        // Loop undo/traces/persistence pins (cycle 746):
        // /undo restores journaled frames in LIFO order with
        // skipped files named (jail-escaping snapshots),
        // /traces exports through the loop (blocked variant
        // named), and a plain mock turn persists user +
        // assistant entries to the store.
        fn run_input(workspace: &std::path::Path, input: &[u8]) -> String {
            let mut cfg = Config::default();
            cfg.workspace = workspace.to_path_buf();
            cfg.provider = "mock".to_string();
            let mut cursor = std::io::Cursor::new(input.to_vec());
            let mut out: Vec<u8> = Vec::new();
            run_session_io(&mut cursor, &mut out, &cfg, false);
            String::from_utf8_lossy(&out).into_owned()
        }
        let base = std::env::temp_dir().join(format!("ab-replundo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join(".autobuild")).unwrap();
        // Frame A (bottom): a.txt did not exist before the turn.
        // Frame B (top): escaping path snapshot (skipped).
        let journal = concat!(
            "{\"path\":\"a.txt\",\"exists\":false}\n{\"frame\":true}\n",
            "{\"path\":\"../evil.txt\",\"exists\":true,\"data_b64\":\"eA==\"}\n{\"frame\":true}\n",
        );
        std::fs::write(base.join(".autobuild").join("undo.jsonl"), journal).unwrap();
        std::fs::write(base.join("a.txt"), "created by turn\n").unwrap();
        let text = run_input(&base, b"/undo\n/undo\n/exit\n");
        assert!(
            text.contains("undo: restored the turn, but skipped 1 file(s): ../evil.txt"),
            "{text}");
        assert!(text.contains("undo: restored a.txt"), "{text}");
        assert!(!base.join("a.txt").exists(), "undo of creation must delete");
        // /traces blocked (symlinked session file).
        let store = crate::session_store::SessionStore::new(&base);
        store.append("user", "hi").unwrap();
        #[cfg(unix)]
        {
            let sdir = base.join(".autobuild").join("sessions");
            let file = sdir.join("session.jsonl");
            std::fs::write(sdir.join("real.jsonl"), "{}\n").unwrap();
            let _ = std::fs::remove_file(&file);
            std::os::unix::fs::symlink(sdir.join("real.jsonl"), &file).unwrap();
            let text = run_input(&base, b"/traces\n/exit\n");
            assert!(
                text.contains("traces: session store blocked (symlinked, non-regular, or unreadable path); nothing exported"),
                "{text}");
            let _ = std::fs::remove_file(&file);
            store.append("user", "hi").unwrap();
        }
        // /traces normal: exported lines carry the two-space
        // prefix.
        let text = run_input(&base, b"/traces\n/exit\n");
        assert!(text.contains("  {\"role\":\"user\",\"content\":\"hi\"}"), "{text}");
        // Plain mock turn persists user + assistant entries.
        let _ = store.clear();
        let text = run_input(&base, b"hello there\n/exit\n");
        let loaded = store.load();
        assert_eq!(loaded.len(), 2, "{loaded:?} out={text}");
        assert_eq!(loaded[0], ("user".to_string(), "hello there".to_string()));
        assert_eq!(loaded[1].0, "assistant");
        assert!(loaded[1].1.contains("Draft plan"), "{loaded:?}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn repl_loop_flow_pins() {
        // REPL loop-flow pins (cycle 745): prompt/EOF/exit
        // spellings, empty-line reprompting, /usage fresh
        // line, /undo refusals (nothing-to-undo and invalid
        // counts), unknown-slash suggestions vs takes-no-
        // arguments naming, /clear disk honesty, and the
        // too-long-line discard - all end-to-end through
        // run_session_io on scripted stdin.
        fn run_input(workspace: &std::path::Path, input: &[u8]) -> String {
            let mut cfg = Config::default();
            cfg.workspace = workspace.to_path_buf();
            cfg.provider = "mock".to_string();
            let mut cursor = std::io::Cursor::new(input.to_vec());
            let mut out: Vec<u8> = Vec::new();
            run_session_io(&mut cursor, &mut out, &cfg, false);
            String::from_utf8_lossy(&out).into_owned()
        }
        let base = std::env::temp_dir().join(format!("ab-replflow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        // EOF on empty input: one prompt, farewell line.
        let text = run_input(&base, b"");
        assert_eq!(text.matches("autobuild ›").count(), 1, "{text}");
        assert!(text.contains("Autobuild session ended. Work local, ship proud."), "{text}");
        // Empty lines reprompt without executing anything.
        let text = run_input(&base, b"\n\n/exit\n");
        assert_eq!(text.matches("autobuild ›").count(), 3, "{text}");
        // Exit spellings are case-insensitive and stop input.
        for spelling in ["/exit", "/quit", "/q", "/EXIT", "/Quit", "/Q"] {
            let text = run_input(&base, format!("{spelling}\n/model\n").as_bytes());
            assert!(!text.contains("provider="), "{spelling}: {text}");
            assert!(text.contains("session ended"), "{spelling}: {text}");
        }
        // Fresh usage line.
        let text = run_input(&base, b"/usage\n/exit\n");
        assert!(
            text.contains("usage: 0 turn(s) · tok 0+0 · cached 0 (0% of prompt) · reasoning 0 · $0.0000"),
            "{text}");
        // Undo refusals.
        let text = run_input(&base, b"/undo\n/exit\n");
        assert!(text.contains("undo: nothing to undo"), "{text}");
        for bad in ["/undo 0", "/undo 21", "/undo x", "/undo -1", "/undo 2.5"] {
            let text = run_input(&base, format!("{bad}\n/exit\n").as_bytes());
            assert!(
                text.contains("undo: invalid count (expected 1..20)"),
                "{bad}: {text}");
        }
        // Unknown slash: suggestion vs plain, and stray args.
        let text = run_input(&base, b"/hel\n/exit\n");
        assert!(text.contains("Unknown command. Did you mean /help? Try /help"), "{text}");
        let text = run_input(&base, b"/boguszz\n/exit\n");
        assert!(text.contains("Unknown command. Try /help"), "{text}");
        assert!(!text.contains("Did you mean"), "{text}");
        let text = run_input(&base, b"/model extra\n/exit\n");
        assert!(text.contains("/model takes no arguments. Try /help"), "{text}");
        // /clear removes the persisted transcript.
        let store = crate::session_store::SessionStore::new(&base);
        store.append("user", "secret turn").unwrap();
        let text = run_input(&base, b"/clear\n/exit\n");
        assert!(
            text.contains("Conversation cleared from memory and disk."),
            "{text}");
        assert!(store.load().is_empty());
        // Over-long input line is discarded by name, then the
        // loop continues to the next line.
        let mut big = vec![b'x'; crate::mcp::MAX_LINE_BYTES + 1];
        big.extend_from_slice(b"\n/exit\n");
        let text = run_input(&base, &big);
        assert!(
            text.contains(&format!(
                "Input line too long ({} byte limit) — discarded.",
                crate::mcp::MAX_LINE_BYTES)),
            "{text}");
        assert!(text.contains("session ended"), "{text}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn repl_splash_undo_notes_resumed_pins() {
        // Splash undo/notes/resumed pins (cycle 744): the
        // startup lines beyond the store label - undo depth
        // from the on-disk journal (or its blocked variant),
        // the NOTES.md checklist suffix, and the resumed-
        // turns line - pinned end-to-end through
        // run_session_io on an empty cursor.
        fn splash_output(workspace: &std::path::Path) -> String {
            let mut cfg = Config::default();
            cfg.workspace = workspace.to_path_buf();
            let mut input = std::io::Cursor::new(Vec::new());
            let mut out: Vec<u8> = Vec::new();
            run_session_io(&mut input, &mut out, &cfg, false);
            String::from_utf8_lossy(&out).into_owned()
        }
        let base = std::env::temp_dir().join(format!("ab-splash2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join(".autobuild")).unwrap();
        // No journal, no notes, no sessions: no undo line.
        let text = splash_output(&base);
        assert!(!text.contains("undo:"), "{text}");
        assert!(!text.contains("resumed"), "{text}");
        // Two journal frames -> depth line.
        let frame = "{\"path\":\"a.txt\",\"exists\":false}\n{\"frame\":true}\n";
        std::fs::write(
            base.join(".autobuild").join("undo.jsonl"),
            format!("{frame}{frame}"),
        )
        .unwrap();
        let text = splash_output(&base);
        assert!(
            text.contains("undo: 2 turn(s) undoable — /undo restores the last turn's edits"),
            "{text}");
        // NOTES.md with unchecked items: notes suffix names
        // the next unchecked item.
        std::fs::write(
            base.join("NOTES.md"),
            "# NOTES\n\n- [ ] task one\n- [x] done\n- [ ] task two\n",
        )
        .unwrap();
        let text = splash_output(&base);
        assert!(text.contains("notes:"), "{text}");
        assert!(text.contains("task one"), "{text}");
        // Resumed turns: one user/assistant pair in the store.
        let store = crate::session_store::SessionStore::new(&base);
        store.append("user", "hello").unwrap();
        store.append("assistant", "hi").unwrap();
        let text = splash_output(&base);
        assert!(text.contains("resumed 1 previous turn(s) from disk"), "{text}");
        // Blocked journal (.autobuild symlinked away): the
        // blocked undo line replaces the depth line.
        #[cfg(unix)]
        {
            let elsewhere = base.join("ab-elsewhere");
            std::fs::create_dir_all(&elsewhere).unwrap();
            let ab = base.join(".autobuild");
            let _ = std::fs::remove_dir_all(&ab);
            std::os::unix::fs::symlink(&elsewhere, &ab).unwrap();
            let text = splash_output(&base);
            assert!(
                text.contains("undo: blocked (journal unavailable) — /undo disabled"),
                "{text}");
            assert!(!text.contains("turn(s) undoable"), "{text}");
            let _ = std::fs::remove_file(&ab);
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn repl_splash_store_label_pins() {
        // Splash store-label pins (cycle 743): the startup
        // session line appears only when .autobuild exists;
        // a blocked store says blocked (not a misleading 0),
        // a normal store shows the capped-scan count, and a
        // store past the 16MiB counting cap shows the lower
        // bound with the first-16MiB-counted disclosure.
        fn splash_output(workspace: &std::path::Path) -> String {
            let mut cfg = Config::default();
            cfg.workspace = workspace.to_path_buf();
            let mut input = std::io::Cursor::new(Vec::new());
            let mut out: Vec<u8> = Vec::new();
            run_session_io(&mut input, &mut out, &cfg, false);
            String::from_utf8_lossy(&out).into_owned()
        }
        let base = std::env::temp_dir().join(format!("ab-splash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        // No .autobuild: no store label at all.
        let text = splash_output(&base);
        assert!(!text.contains("session store:"), "{text}");
        // .autobuild present, empty store: zero count.
        std::fs::create_dir_all(base.join(".autobuild")).unwrap();
        let text = splash_output(&base);
        assert!(text.contains("session store: 0 entr(ies) on disk"), "{text}");
        // Three entries.
        let store = crate::session_store::SessionStore::new(&base);
        store.append("user", "one").unwrap();
        store.append("assistant", "two").unwrap();
        store.append("user", "three").unwrap();
        let text = splash_output(&base);
        assert!(text.contains("session store: 3 entr(ies) on disk"), "{text}");
        // Blocked store (symlinked session file): blocked
        // label, never a zero count.
        #[cfg(unix)]
        {
            let sdir = base.join(".autobuild").join("sessions");
            let file = sdir.join("session.jsonl");
            std::fs::write(sdir.join("real.jsonl"), "{}\n").unwrap();
            let _ = std::fs::remove_file(&file);
            std::os::unix::fs::symlink(sdir.join("real.jsonl"), &file).unwrap();
            let text = splash_output(&base);
            assert!(
                text.contains("session store: blocked (symlinked, non-regular, or unreadable path); resume disabled"),
                "{text}");
            let _ = std::fs::remove_file(&file);
        }
        // Capped count: >16MiB of valid entries; label shows
        // the capped lower bound with its disclosure.
        let big_dir = base.join(".autobuild").join("sessions");
        std::fs::create_dir_all(&big_dir).unwrap();
        let line = "{\"role\":\"user\",\"content\":\"0123456789abcdef\"}\n";
        let mut content = String::new();
        while content.len() <= 16 * 1024 * 1024 + 1024 {
            content.push_str(line);
        }
        std::fs::write(big_dir.join("session.jsonl"), &content).unwrap();
        let (n, capped) = store.count_capped(16 * 1024 * 1024);
        assert!(capped, "fixture must exceed the counting cap");
        let text = splash_output(&base);
        assert!(
            text.contains(&format!(
                "session store: {n}+ entr(ies) on disk (first 16MiB counted)")),
            "{text}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn run_session_io_survives_broken_writer() {
        // The REPL loop's own println!/print! sites (splash,
        // prompt, slash commands, frames) panicked on EPIPE like
        // render_turn did (cycle 75): stdout closed mid-session
        // must end the session gracefully, not crash it.
        struct BrokenWriter;
        impl std::io::Write for BrokenWriter {
            fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut cfg = Config::default();
        cfg.workspace =
            std::env::temp_dir().join(format!("ab-sessionio-{}", std::process::id()));
        std::fs::create_dir_all(&cfg.workspace).unwrap();
        let mut input = std::io::Cursor::new(b"/help\n".to_vec());
        let mut sink = BrokenWriter;
        run_session_io(&mut input, &mut sink, &cfg, false); // must return, not panic
        let mut input = std::io::Cursor::new(b"/doctor\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("provider="), "doctor output lost: {text}");
        let _ = std::fs::remove_dir_all(&cfg.workspace);
    }

    #[test]
    fn model_line_marks_reasoning_dropped() {
        // /model parity for the sticky reasoning drop
        // (cycle 588): doctor marks it since cycle 587;
        // /model must say so too, presence-only.
        let cfg = Config::default();
        let line = model_line(&cfg, "http", true);
        assert!(line.contains("reasoning=dropped"), "dropped unmarked in /model line: {line}");
        assert!(line.contains("sticky"), "context unnamed: {line}");
        let line = model_line(&cfg, "http", false);
        assert!(!line.contains("reasoning="), "phantom reasoning mark: {line}");
    }

    #[test]
    fn model_command_marks_unused_endpoint() {
        // /model printed the configured endpoint bare even when
        // the effective provider (shown in parens) is mock and
        // never dials it - doctor marks this since cycle 126,
        // the REPL surface must agree, keyed on the actual
        // built provider name.
        let mut cfg = Config::default();
        cfg.workspace =
            std::env::temp_dir().join(format!("ab-modelcmd-{}", std::process::id()));
        std::fs::create_dir_all(&cfg.workspace).unwrap();
        cfg.provider = "mock".to_string();
        let mut input = std::io::Cursor::new(b"/model\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("provider=mock (mock)"), "/model line lost: {text}");
        assert!(
            text.contains("endpoint=https://openrouter.ai/api/v1/chat/completions (unused)"),
            "unused endpoint unmarked in /model: {text}"
        );
        // Unknown configured provider: doctor marks it (cycle
        // 121); /model must say so too, not just "(error)".
        cfg.provider = "htpt".to_string();
        let mut input = std::io::Cursor::new(b"/model\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out);
        assert!(
            text.contains("provider=htpt (unknown: expected http or mock) (error)"),
            "unknown provider unmarked in /model: {text}"
        );
        let _ = std::fs::remove_dir_all(&cfg.workspace);
    }

    #[test]
    fn splash_tools_line_covers_canonical_surface() {
        // The splash tools line was a hardcoded string: adding
        // or renaming a canonical tool would silently drift it.
        // Generated from tool_definitions, every tool's short
        // name must appear exactly once.
        let line = splash_tools_line();
        assert!(line.starts_with("tools: "), "{line}");
        for short in ["list", "read", "grep", "edit", "write", "append", "run", "update_plan", "delete", "move", "git", "run_tests", "web_fetch", "web_search", "apply_patch", "spawn_subagent"] {
            assert!(line.contains(short), "missing {short}: {line}");
        }
        assert_eq!(line.matches(" · ").count(), 17, "{line}");
    }

    #[test]
    fn tools_syntax_line_covers_canonical_surface() {
        // /tools help was a hand-enumerated literal (same drift
        // class as the splash line, cycle 319) and its order
        // disagreed with the generated splash surface. The
        // syntax line is generated from tool_definitions: every
        // canonical tool's fragment appears exactly once.
        let line = tools_syntax_line();
        for frag in [
            "list [path] [depth=<n>] [include=<glob>] [exclude=<glob>] [exclude_dir=<glob>] [sort=<key>] [reverse] [min_size=<bytes>] [max_size=<bytes>] [files_only] [dirs_only] [min_mtime=<sec>] [max_mtime=<sec>] [empty_only] [executable_only] [min_links=<n>] [mode=<octal>] [mode_any=<octal>] [mode_all=<octal>] [newer_than=<path>] [user=<uid>] [group=<gid>] [inum=<n>] [readable_only] [writable_only] [samefile=<path>] [min_depth=<n>] [lname=<glob>] [symlinks_only] [iname=<glob>] [relpath=<glob>] [ipath=<glob>] [ilname=<glob>] [anewer=<path>] [cnewer=<path>] [min_atime=<sec>] [max_atime=<sec>] [min_ctime=<sec>] [max_ctime=<sec>] [bnewer=<path>] [min_btime=<sec>] [max_btime=<sec>] [min_used_days=<n>] [max_used_days=<n>] [max_links=<n>] (read)",
            "read <path> [offset=<n>|line=<n>]",
            "stat <path> (read)",
            "write <path>: <text> --yes",
            "append <path>: <text> --yes",
            "edit <path>: a => b --yes",
            "grep [-e <pat>]... [-f <file>]... [include=<glob>] [exclude=<glob>] [exclude_dir=<glob>] [-i] [-w] [-x] [-a] [-q] [-b] [-h] [-v] [-l] [-L] [-c] [-o] [-m<n>] [-B<n>] [-A<n>] [-C<n>] <term> [in <path>]",
            "run <cmd> (shell opt-in)",
            "update_plan",
            "git <status|diff|log> [path] (read)",
            "run_tests (shell opt-in)",
            "web_fetch <url>",
            "web_search <query>",
            "apply_patch <patch> --yes",
            "delete <path> --yes",
            "move <from> => <to> --yes",
            "spawn_subagent <task> [max_turns=<n>]",
        ] {
            assert!(line.contains(frag), "missing {frag}: {line}");
        }
        assert_eq!(line.matches(" · ").count(), 17, "{line}");
    }

    #[test]
    fn seed_from_store_composition_differential_fuzz() {
        // seed_from_store composition net (cycle 707):
        // missing store seeds 0 with no disclosure; otherwise
        // load_recent(12) feeds seed_history, and only a full
        // window (12 loaded) triggers the capped count +
        // omitted-entries disclosure (total - loaded). Each
        // planted store (missing, <12, ==12, >12 entries,
        // garbage interleaves, blocked symlink) is checked
        // against a manual composition on a twin agent:
        // identical return value and identical resume_omitted
        // disclosure.
        fn twin<'a>(cfg: &'a crate::config::Config) -> Agent<'a> {
            Agent::with_provider(
                Box::new(crate::provider::MockProvider { model: "t".to_string() }),
                cfg,
            )
        }
        fn manual(store: &crate::session_store::SessionStore, agent: &mut Agent) -> usize {
            if !store.path.exists() {
                return 0;
            }
            let turns = store.load_recent(12);
            let loaded = turns.len();
            let seeded = agent.seed_history(turns);
            if loaded >= 12 {
                let (total, capped) = store.count_capped(16 * 1024 * 1024);
                agent.note_resume_omitted(total.saturating_sub(loaded), capped);
            }
            seeded
        }
        let base = std::env::temp_dir().join(format!("ab-seed707-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let sdir = base.join(".autobuild").join("sessions");
        std::fs::create_dir_all(&sdir).unwrap();
        let file = sdir.join("session.jsonl");
        let store = crate::session_store::SessionStore::new(&base);
        let line_of = |role: &str, content: &str| {
            format!(
                "{{\"role\":\"{}\",\"content\":\"{}\"}}",
                crate::mcp::json_escape(role),
                crate::mcp::json_escape(content)
            )
        };
        let cfg = crate::config::Config::default();
        let check = |label: &str| {
            let mut a = twin(&cfg);
            let mut b = twin(&cfg);
            let got = seed_from_store(&mut a, &store);
            let want = manual(&store, &mut b);
            assert_eq!(got, want, "{label} return");
            assert_eq!(a.resume_omitted(), b.resume_omitted(), "{label} disclosure");
        };
        // Missing store.
        check("missing");
        // Empty file.
        std::fs::write(&file, "").unwrap();
        check("empty");
        // 11 entries: below window, no disclosure.
        let mut c = String::new();
        for i in 0..11 {
            c.push_str(&line_of(if i % 2 == 0 { "user" } else { "assistant" }, &format!("m{i}")));
            c.push('\n');
        }
        std::fs::write(&file, &c).unwrap();
        check("eleven");
        {
            let mut a = twin(&cfg);
            assert_eq!(seed_from_store(&mut a, &store), 5);
            assert_eq!(a.resume_omitted(), (0, false));
        }
        // Exactly 12: disclosure fires with omitted = 0.
        let mut c12 = c.clone();
        c12.push_str(&line_of("assistant", "m11"));
        c12.push('\n');
        std::fs::write(&file, &c12).unwrap();
        check("twelve");
        {
            let mut a = twin(&cfg);
            let _ = seed_from_store(&mut a, &store);
            assert_eq!(a.resume_omitted(), (0, false));
        }
        // 30 entries: omitted = 18.
        let mut c30 = String::new();
        for i in 0..30 {
            c30.push_str(&line_of(if i % 2 == 0 { "user" } else { "assistant" }, &format!("n{i}")));
            c30.push('\n');
        }
        std::fs::write(&file, &c30).unwrap();
        check("thirty");
        {
            let mut a = twin(&cfg);
            let _ = seed_from_store(&mut a, &store);
            assert_eq!(a.resume_omitted(), (18, false));
        }
        // Garbage interleaves do not count as entries.
        let mut cg = String::from("garbage\n");
        for i in 0..15 {
            cg.push_str(&line_of(if i % 2 == 0 { "user" } else { "assistant" }, &format!("g{i}")));
            cg.push_str("\nnot json\n");
        }
        std::fs::write(&file, &cg).unwrap();
        check("garbage_mix");
        {
            let mut a = twin(&cfg);
            let _ = seed_from_store(&mut a, &store);
            assert_eq!(a.resume_omitted(), (3, false));
        }
        // Randomized entry counts across the window seam.
        let mut state: u64 = 0x7365_6564_7073_7073;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        for _ in 0..24 {
            let n = (next() % 40) as usize;
            let mut c = String::new();
            for i in 0..n {
                if next() % 4 == 0 {
                    c.push_str("junk line\n");
                }
                c.push_str(&line_of(if i % 2 == 0 { "user" } else { "assistant" }, &format!("r{i}")));
                c.push('\n');
            }
            std::fs::write(&file, &c).unwrap();
            check("randomized");
        }
        // Blocked (symlinked) store file: exists() true but
        // load_recent refuses -> seeds 0, no disclosure.
        #[cfg(unix)]
        {
            std::fs::write(sdir.join("real.jsonl"), "{}\n").unwrap();
            let _ = std::fs::remove_file(&file);
            std::os::unix::fs::symlink(sdir.join("real.jsonl"), &file).unwrap();
            check("blocked_symlink");
            let mut a = twin(&cfg);
            assert_eq!(seed_from_store(&mut a, &store), 0);
            assert_eq!(a.resume_omitted(), (0, false));
            let _ = std::fs::remove_file(&file);
            // Dangling symlink: exists() false -> fast path 0.
            std::os::unix::fs::symlink(sdir.join("missing-target"), &file).unwrap();
            check("dangling_symlink");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn doctor_file_notes_differential_fuzz() {
        // Doctor file-notes differential net (cycle 664):
        // config_file_note (absent vs not-regular vs
        // unreadable vs truncated-at-256KiB vs invalid-UTF-8
        // classification) and notes_suffix_for (absent /
        // not-regular / nothing-loaded / loaded-with-
        // unchecked-count composition over load_notes) are
        // cross-checked over generated filesystem shapes
        // against reference restatements, with load_notes
        // itself as the oracle for the loaded branch (the
        // suffix formatter is the unit under test).
        fn strip_ref(s: &str) -> String {
            s.chars()
                .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
                .collect()
        }
        fn clip_ref(s: &str, max_chars: usize) -> String {
            let s = strip_ref(s);
            let count = s.chars().count();
            if count <= max_chars {
                s
            } else {
                let kept: String = s.chars().take(max_chars).collect();
                format!("{kept}… (+{} chars)", count - max_chars)
            }
        }
        fn config_note_ref(path: &std::path::Path) -> Option<&'static str> {
            const MAX: u64 = 256 * 1024;
            let meta = std::fs::metadata(path).ok()?;
            if !meta.is_file() {
                return Some("not a regular file");
            }
            use std::io::Read as _;
            let file = match std::fs::File::open(path) {
                Ok(f) => f,
                Err(_) => return Some("unreadable"),
            };
            let mut bytes = Vec::new();
            if file.take(MAX + 1).read_to_end(&mut bytes).is_err() {
                return Some("unreadable");
            }
            if bytes.len() as u64 > MAX {
                return Some("truncated at 256KiB");
            }
            if std::str::from_utf8(&bytes).is_err() {
                return Some("invalid UTF-8 (ignored)");
            }
            None
        }
        const CAP: usize = 256 * 1024;
        let base = std::env::temp_dir().join(format!("ab-docnotes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let check = |path: &std::path::Path| {
            assert_eq!(
                config_file_note(path),
                config_note_ref(path),
                "path={path:?}"
            );
        };
        check(&base.join("absent"));
        std::fs::create_dir_all(base.join("adir")).unwrap();
        check(&base.join("adir"));
        let write = |name: &str, bytes: &[u8]| {
            let p = base.join(name);
            std::fs::write(&p, bytes).unwrap();
            p
        };
        check(&write("empty", b""));
        check(&write("valid", b"model=x\n"));
        check(&write("invalid", &[0xff, 0xfe, b'a']));
        check(&write("nul", b"a\0b"));
        check(&write("atcap", &vec![b'a'; CAP]));
        check(&write("overcap", &vec![b'a'; CAP + 1]));
        let mut over_invalid = vec![b'a'; CAP];
        over_invalid.push(0xff);
        check(&write("overcapinvalid", &over_invalid));
        let mut invalid_early = vec![0xffu8];
        invalid_early.extend(vec![b'a'; 100]);
        check(&write("invalidearly", &invalid_early));
        check(&write("bigvalid", &vec![b'b'; CAP - 10]));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let p = write("noperm", b"model=x\n");
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o000)).unwrap();
            check(&p);
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
            std::os::unix::fs::symlink(base.join("valid"), base.join("linkvalid")).unwrap();
            check(&base.join("linkvalid"));
            std::os::unix::fs::symlink(base.join("missing-target"), base.join("linkdangling")).unwrap();
            check(&base.join("linkdangling"));
            let fifo = base.join("afifo");
            if std::process::Command::new("mkfifo").arg(&fifo).status().map(|s| s.success()).unwrap_or(false) {
                check(&fifo);
            }
        }
        // notes_suffix_for over generated workspace shapes,
        // expected composed from load_notes as oracle.
        fn notes_ref(ws: &std::path::Path) -> String {
            let path = ws.join("NOTES.md");
            let Ok(meta) = std::fs::metadata(&path) else {
                return String::new();
            };
            if !meta.is_file() {
                return " notes: NOTES.md (not a regular file)".to_string();
            }
            match crate::agent::load_notes(ws) {
                Some(loaded) => {
                    let ex = &loaded.excerpt;
                    let unchecked = loaded.unchecked;
                    if unchecked > 0 {
                        let next = loaded.first_unchecked.clone().unwrap_or_default();
                        let next_shown = if next.is_empty() {
                            "(empty item)".to_string()
                        } else {
                            clip_ref(&next, 60)
                        };
                        let unchecked_shown = if loaded.unchecked_at_least {
                            format!("{unchecked}+")
                        } else {
                            unchecked.to_string()
                        };
                        format!(
                            " notes: NOTES.md ({} chars loaded, {unchecked_shown} unchecked) next: {next_shown}",
                            ex.chars().count()
                        )
                    } else {
                        format!(" notes: NOTES.md ({} chars loaded)", ex.chars().count())
                    }
                }
                None => " notes: NOTES.md (present, nothing loaded)".to_string(),
            }
        }
        let ws_base = base.join("wsx");
        std::fs::create_dir_all(&ws_base).unwrap();
        let mk_ws = |name: &str, setup: &dyn Fn(&std::path::Path)| {
            let ws = ws_base.join(name);
            std::fs::create_dir_all(&ws).unwrap();
            setup(&ws);
            assert_eq!(notes_suffix_for(&ws), notes_ref(&ws), "ws={name}");
            ws
        };
        mk_ws("absent", &|_| {});
        mk_ws("dirnotes", &|ws| {
            std::fs::create_dir_all(ws.join("NOTES.md")).unwrap();
        });
        mk_ws("empty", &|ws| {
            std::fs::write(ws.join("NOTES.md"), "").unwrap();
        });
        mk_ws("ws_only", &|ws| {
            std::fs::write(ws.join("NOTES.md"), "  \n\n").unwrap();
        });
        mk_ws("plain", &|ws| {
            std::fs::write(ws.join("NOTES.md"), "hello notes\n").unwrap();
        });
        mk_ws("binary", &|ws| {
            std::fs::write(ws.join("NOTES.md"), b"a\0b").unwrap();
        });
        mk_ws("checklist", &|ws| {
            std::fs::write(
                ws.join("NOTES.md"),
                "- [ ] first task\n- [x] done\n- [ ] second task here\ntext\n",
            )
            .unwrap();
        });
        mk_ws("checklist_empty_item", &|ws| {
            std::fs::write(ws.join("NOTES.md"), "- [ ]\n- [ ] later\n").unwrap();
        });
        mk_ws("lossy", &|ws| {
            std::fs::write(ws.join("NOTES.md"), [0xffu8, b'a']).unwrap();
        });
        mk_ws("huge", &|ws| {
            let mut s = "head\n".repeat(2000);
            s.push_str("- [ ] buried task\n");
            s.push_str(&"filler line\n".repeat(30000));
            std::fs::write(ws.join("NOTES.md"), s).unwrap();
        });
        #[cfg(unix)]
        mk_ws("symlink_notes", &|ws| {
            std::fs::write(ws.join("real.md"), "- [ ] via link\n").unwrap();
            std::os::unix::fs::symlink(ws.join("real.md"), ws.join("NOTES.md")).unwrap();
        });
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn doctor_display_differential_fuzz() {
        // Doctor display differential net (cycle 663):
        // provider/model/endpoint/workspace display lines
        // and doctor_key_line compose clipping, credential
        // redaction and blank/unknown/plaintext marks.
        // Hand tests pin a few shapes; generated values
        // (blank, whitespace, long, control-bearing,
        // credentialed, scheme variants) are cross-checked
        // against reference restatements incl. the exact
        // model_line format and unknown-provider mark.
        fn strip_ref(s: &str) -> String {
            s.chars()
                .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
                .collect()
        }
        fn clip_ref(s: &str, max_chars: usize) -> String {
            let s = strip_ref(s);
            let count = s.chars().count();
            if count <= max_chars {
                s
            } else {
                let kept: String = s.chars().take(max_chars).collect();
                format!("{kept}… (+{} chars)", count - max_chars)
            }
        }
        const SENSITIVE: [&str; 10] = [
            "api_key", "apikey", "key", "token", "access_token", "password",
            "passwd", "secret", "auth", "authorization",
        ];
        fn redact_ref(url: &str) -> String {
            let mut out = url.to_string();
            if let Some(scheme_end) = out.find("://") {
                let auth_start = scheme_end + 3;
                let auth_end = out[auth_start..]
                    .find(|c| c == '/' || c == '?' || c == '#')
                    .map(|i| auth_start + i)
                    .unwrap_or(out.len());
                if let Some(at) = out[auth_start..auth_end].rfind('@') {
                    let at = auth_start + at;
                    if let Some(colon) = out[auth_start..at].find(':') {
                        out.replace_range(auth_start + colon + 1..at, "***");
                    }
                }
            }
            if let Some(q) = out.find('?') {
                let (head, rest) = out.split_at(q + 1);
                let (query, frag) = match rest.find('#') {
                    Some(h) => (&rest[..h], &rest[h..]),
                    None => (rest, ""),
                };
                let redacted: Vec<String> = query
                    .split('&')
                    .map(|pair| {
                        let key = pair.split('=').next().unwrap_or(pair);
                        let lk = key.to_ascii_lowercase();
                        if pair.contains('=') && SENSITIVE.contains(&lk.as_str()) {
                            format!("{key}=***")
                        } else {
                            pair.to_string()
                        }
                    })
                    .collect();
                out = format!("{head}{}{frag}", redacted.join("&"));
            }
            out
        }
        fn endpoint_ref(endpoint: &str, dialed: bool) -> String {
            let shown = if endpoint.trim().is_empty() {
                "(empty)".to_string()
            } else {
                clip_ref(&redact_ref(endpoint), 120)
            };
            if !dialed {
                format!("{shown} (unused)")
            } else if endpoint
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("http://")
            {
                format!("{shown} (plaintext)")
            } else {
                shown
            }
        }
        fn provider_ref(provider: &str) -> String {
            if provider.trim().is_empty() {
                "(default)".to_string()
            } else {
                clip_ref(provider, 120)
            }
        }
        fn model_ref(model: &str) -> String {
            if model.trim().is_empty() {
                "(empty)".to_string()
            } else {
                clip_ref(model, 120)
            }
        }
        let names: Vec<String> = vec![
            String::new(),
            " ".to_string(),
            "http".to_string(),
            "HTTP".to_string(),
            " Http ".to_string(),
            "mock".to_string(),
            "bogus".to_string(),
            "x".repeat(200),
            "a\u{1b}[31mb".to_string(),
            "é".repeat(130),
            "https://user:s3cr3tpass@h/api?token=TOPSECRET&x=1".to_string(),
            "http://h".to_string(),
            "https://h".to_string(),
            "HTTP://H".to_string(),
            " http://h".to_string(),
            "ftp://h".to_string(),
            "h".repeat(200),
        ];
        for n in &names {
            assert_eq!(provider_display_for(n), provider_ref(n), "provider {n:?}");
            assert_eq!(model_display_for(n), model_ref(n), "model {n:?}");
            for dialed in [true, false] {
                assert_eq!(
                    endpoint_display_for(n, dialed),
                    endpoint_ref(n, dialed),
                    "endpoint {n:?} dialed={dialed}"
                );
            }
        }
        // model_line full-format cross-check over combos.
        let effectives = ["http", "mock", "error", "eff-name"];
        let mut combos = 0usize;
        for provider in &names {
            for effective in effectives {
                for endpoint in &names {
                    for model in &names[..6] {
                        for dropped in [false, true] {
                            let mut cfg = Config::default();
                            cfg.provider = provider.clone();
                            cfg.endpoint = endpoint.clone();
                            cfg.model = model.clone();
                            let endpoint_display =
                                endpoint_ref(endpoint, effective == "http");
                            let mut pd = provider_ref(provider);
                            let norm = provider.trim().to_ascii_lowercase();
                            if !matches!(norm.as_str(), "http" | "mock" | "") {
                                pd = format!("{pd} (unknown: expected http or mock)");
                            }
                            let suffix = if dropped {
                                " reasoning=dropped (sticky after empty replies)"
                            } else {
                                ""
                            };
                            let want = format!(
                                "provider={} ({}) model={} endpoint={}{}",
                                pd,
                                clip_ref(effective, 120),
                                model_ref(model),
                                endpoint_display,
                                suffix
                            );
                            assert_eq!(
                                model_line(&cfg, effective, dropped),
                                want,
                                "provider={provider:?} eff={effective} ep={endpoint:?} model={model:?} dropped={dropped}"
                            );
                            combos += 1;
                        }
                    }
                }
            }
        }
        assert!(combos > 2000, "barely combos: {combos}");
        // doctor_key_line full boolean matrix.
        for has_key in [false, true] {
            for effective_http in [false, true] {
                for sendable in [false, true] {
                    let want = if !has_key {
                        "api key: none — local provider active"
                    } else if effective_http && sendable {
                        "api key: present (env, never stored)"
                    } else if effective_http {
                        "api key: present (env, never stored; malformed: whitespace or control characters)"
                    } else {
                        "api key: present (env, never stored; unused: not an http provider)"
                    };
                    assert_eq!(
                        doctor_key_line(has_key, effective_http, sendable),
                        want,
                        "keyline {has_key} {effective_http} {sendable}"
                    );
                }
            }
        }
        // workspace_display_for over generated fs shapes.
        let base = std::env::temp_dir().join(format!("ab-docdisp2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("dir1")).unwrap();
        std::fs::write(base.join("file.txt"), "x").unwrap();
        std::fs::create_dir_all(base.join("esc\u{1b}[31mRED")).unwrap();
        let paths: Vec<std::path::PathBuf> = vec![
            base.join("dir1"),
            base.join("file.txt"),
            base.join("missing"),
            base.join("esc\u{1b}[31mRED"),
            base.join("x".repeat(150)),
            base.clone(),
        ];
        for p in &paths {
            let shown = clip_ref(&p.display().to_string(), 120);
            let want = if p.is_dir() {
                shown
            } else if p.exists() {
                format!("{shown} (not a directory)")
            } else {
                format!("{shown} (missing)")
            };
            assert_eq!(workspace_display_for(p), want, "path={p:?}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn display_helpers_differential_fuzz() {
        // Display-helper differential net (cycle 662):
        // clip_display_line, bounded_display_lines,
        // strip_terminal_controls and redact_url_credentials
        // were hand-spot-checked; generated shapes (control
        // characters, boundary line counts, credentialed
        // URLs with sensitive and benign query keys) are
        // cross-checked against reference restatements of
        // the documented rules, plus the invariant that no
        // sensitive value survives redaction.
        fn strip_ref(s: &str) -> String {
            s.chars()
                .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
                .collect()
        }
        fn clip_ref(s: &str, max_chars: usize) -> String {
            let s = strip_ref(s);
            let count = s.chars().count();
            if count <= max_chars {
                s
            } else {
                let kept: String = s.chars().take(max_chars).collect();
                format!("{kept}… (+{} chars)", count - max_chars)
            }
        }
        fn bounded_ref(text: &str, max: usize) -> Vec<String> {
            let max = max.max(3);
            let lines: Vec<&str> = text.lines().collect();
            if lines.len() <= max {
                return lines.iter().map(|s| s.to_string()).collect();
            }
            let head = max / 2;
            let tail = max - head - 1;
            let omitted = lines.len() - head - tail;
            let mut out: Vec<String> =
                lines[..head].iter().map(|s| s.to_string()).collect();
            out.push(format!("… ({omitted} lines elided in display)"));
            out.extend(lines[lines.len() - tail..].iter().map(|s| s.to_string()));
            out
        }
        const SENSITIVE: [&str; 10] = [
            "api_key", "apikey", "key", "token", "access_token", "password",
            "passwd", "secret", "auth", "authorization",
        ];
        fn redact_ref(url: &str) -> String {
            let mut out = url.to_string();
            if let Some(scheme_end) = out.find("://") {
                let auth_start = scheme_end + 3;
                let auth_end = out[auth_start..]
                    .find(|c| c == '/' || c == '?' || c == '#')
                    .map(|i| auth_start + i)
                    .unwrap_or(out.len());
                if let Some(at) = out[auth_start..auth_end].rfind('@') {
                    let at = auth_start + at;
                    if let Some(colon) = out[auth_start..at].find(':') {
                        out.replace_range(auth_start + colon + 1..at, "***");
                    }
                }
            }
            if let Some(q) = out.find('?') {
                let (head, rest) = out.split_at(q + 1);
                let (query, frag) = match rest.find('#') {
                    Some(h) => (&rest[..h], &rest[h..]),
                    None => (rest, ""),
                };
                let redacted: Vec<String> = query
                    .split('&')
                    .map(|pair| {
                        let key = pair.split('=').next().unwrap_or(pair);
                        let lk = key.to_ascii_lowercase();
                        if pair.contains('=') && SENSITIVE.contains(&lk.as_str()) {
                            format!("{key}=***")
                        } else {
                            pair.to_string()
                        }
                    })
                    .collect();
                out = format!("{head}{}{frag}", redacted.join("&"));
            }
            out
        }
        let mut state: u64 = 0x6469_7370_6c61_7931;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let char_pool: Vec<char> = {
            let mut v: Vec<char> = "abé𝄞 \t\n".chars().collect();
            v.extend((0u8..32).map(char::from));
            v.push('\u{7f}');
            v.push('\u{85}');
            v.push('\u{9b}');
            v
        };
        for _ in 0..2000 {
            let n = (next() % 300) as usize;
            let s: String = (0..n)
                .map(|_| char_pool[(next() as usize) % char_pool.len()])
                .collect();
            assert_eq!(strip_terminal_controls(&s), strip_ref(&s), "strip len={n}");
            let maxc = [0usize, 1, 5, 200][(next() as usize) % 4];
            assert_eq!(clip_display_line(&s, maxc), clip_ref(&s, maxc), "clip max={maxc}");
            let maxl = (next() % 12) as usize;
            assert_eq!(
                bounded_display_lines(&s, maxl),
                bounded_ref(&s, maxl),
                "bounded max={maxl}"
            );
        }
        // Structured line counts around every small bound.
        for total in 0..40usize {
            let text: Vec<String> = (0..total).map(|i| format!("line{i}")).collect();
            let joined = text.join("\n");
            for maxl in 0..10usize {
                assert_eq!(bounded_display_lines(&joined, maxl), bounded_ref(&joined, maxl));
            }
            let with_nl = format!("{joined}\n");
            assert_eq!(bounded_display_lines(&with_nl, 3), bounded_ref(&with_nl, 3));
        }
        // URL redaction over generated shapes + invariant.
        let schemes = ["https://", "http://", "", "ftp://"];
        let userinfos = [
            "user:s3cr3tpass@", "user@", "user:@", ":s3cr3tpass@",
            "us@er:s3cr3tpass@", "user:p:ss@", "",
        ];
        let hosts = ["example.com", "h:8080"];
        let queries = [
            "api_key=TOPSECRET&x=1",
            "x=1&Token=TOPSECRET&y=2",
            "password=TOPSECRET",
            "key=TOPSECRET&ok=visible",
            "auth=TOPSECRET#frag",
            "noequals&api_key",
            "api_key=",
            "a=1&&secret=TOPSECRET&",
            "",
        ];
        let mut redacted_cases = 0usize;
        for _ in 0..1500 {
            let mut url = String::new();
            url.push_str(schemes[(next() as usize) % schemes.len()]);
            url.push_str(userinfos[(next() as usize) % userinfos.len()]);
            url.push_str(hosts[(next() as usize) % hosts.len()]);
            if next() % 3 != 0 {
                url.push_str("/path");
            }
            if next() % 4 != 0 {
                url.push('?');
                url.push_str(queries[(next() as usize) % queries.len()]);
            }
            let got = redact_url_credentials(&url);
            assert_eq!(got, redact_ref(&url), "url={url:?}");
            if url.contains("://") {
                assert!(!got.contains("s3cr3tpass"), "password survived: {url:?} -> {got:?}");
            }
            assert!(!got.contains("TOPSECRET"), "secret survived: {url:?} -> {got:?}");
            if got != url {
                redacted_cases += 1;
            }
        }
        assert!(redacted_cases > 300, "barely redacted: {redacted_cases}");
    }

    #[test]
    fn tools_syntax_and_splash_parity() {
        // Generated-surface parity net (cycle 687):
        // tools_syntax_line and splash_tools_line are
        // generated from the canonical tool definitions so
        // help cannot drift from the real toolset. The
        // fragment tables are pinned exactly here (any
        // definition add/remove/reorder or fragment edit
        // must update this test deliberately), and both
        // lines are recomputed from tool_definitions().
        let syntax_table: [(&str, &str); 18] = [
            ("list_files", "list [path] [depth=<n>] [include=<glob>] [exclude=<glob>] [exclude_dir=<glob>] [sort=<key>] [reverse] [min_size=<bytes>] [max_size=<bytes>] [files_only] [dirs_only] [min_mtime=<sec>] [max_mtime=<sec>] [empty_only] [executable_only] [min_links=<n>] [mode=<octal>] [mode_any=<octal>] [mode_all=<octal>] [newer_than=<path>] [user=<uid>] [group=<gid>] [inum=<n>] [readable_only] [writable_only] [samefile=<path>] [min_depth=<n>] [lname=<glob>] [symlinks_only] [iname=<glob>] [relpath=<glob>] [ipath=<glob>] [ilname=<glob>] [anewer=<path>] [cnewer=<path>] [min_atime=<sec>] [max_atime=<sec>] [min_ctime=<sec>] [max_ctime=<sec>] [bnewer=<path>] [min_btime=<sec>] [max_btime=<sec>] [min_used_days=<n>] [max_used_days=<n>] [max_links=<n>] (read)"),
            ("read_file", "read <path> [offset=<n>|line=<n>]"),
            ("stat_file", "stat <path> (read)"),
            ("write_file", "write <path>: <text> --yes"),
            ("append_file", "append <path>: <text> --yes"),
            ("edit_file", "edit <path>: a => b --yes"),
            ("grep", "grep [-e <pat>]... [-f <file>]... [include=<glob>] [exclude=<glob>] [exclude_dir=<glob>] [-i] [-w] [-x] [-a] [-q] [-b] [-h] [-v] [-l] [-L] [-c] [-o] [-m<n>] [-B<n>] [-A<n>] [-C<n>] <term> [in <path>]"),
            ("run_shell", "run <cmd> (shell opt-in)"),
            ("git", "git <status|diff|log> [path] (read)"),
            ("run_tests", "run_tests (shell opt-in)"),
            ("web_fetch", "web_fetch <url>"),
            ("web_search", "web_search <query>"),
            ("apply_patch", "apply_patch <patch> --yes"),
            ("delete_file", "delete <path> --yes"),
            ("move_file", "move <from> => <to> --yes"),
            ("update_plan", "update_plan"),
            ("spawn_subagent", "spawn_subagent <task> [max_turns=<n>]"),
            ("spawn_swarm", "spawn_swarm"),
        ];
        let short_table: [(&str, &str); 6] = [
            ("list_files", "list"),
            ("read_file", "read"),
            ("write_file", "write"),
            ("append_file", "append"),
            ("edit_file", "edit"),
            ("run_shell", "run"),
        ];
        let defs = crate::provider::tool_definitions();
        assert_eq!(defs.len(), 18, "tool count drifted: {:?}", defs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>());
        let def_names: Vec<&str> = defs.iter().map(|d| d.name.as_str()).collect();
        let table_names: Vec<&str> = syntax_table.iter().map(|(n, _)| *n).collect();
        assert_eq!(def_names, table_names, "definition order drifted");
        let want_syntax = defs
            .iter()
            .map(|d| {
                syntax_table
                    .iter()
                    .find(|(n, _)| *n == d.name)
                    .map(|(_, f)| *f)
                    .unwrap_or(&d.name)
            })
            .collect::<Vec<_>>()
            .join(" · ");
        assert_eq!(tools_syntax_line(), want_syntax);
        let want_splash = format!(
            "tools: {}",
            defs.iter()
                .map(|d| {
                    short_table
                        .iter()
                        .find(|(n, _)| *n == d.name)
                        .map(|(_, s)| *s)
                        .unwrap_or(&d.name)
                })
                .collect::<Vec<_>>()
                .join(" · ")
        );
        assert_eq!(splash_tools_line(), want_splash);
        // Every definition name is unique.
        let mut sorted = def_names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), def_names.len(), "duplicate tool names");
    }

    #[test]
    fn render_turn_differential_fuzz() {
        // Turn-render differential net (cycle 686):
        // render_turn_to composes prompt echo (control-
        // stripped, clipped 200), plan steps, bounded diff
        // preview (40 lines, +- coloring by first char),
        // bounded tool output, summary, and the perf line
        // (optional reasoning count, optional dropped mark)
        // whose shape the benchmark parsers ground on.
        // Generated TurnResults are cross-checked against a
        // reference composition after stripping ANSI paint
        // (paint is a no-op without a TTY; stripping keeps
        // the comparison environment-independent).
        fn strip_ref(s: &str) -> String {
            s.chars()
                .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
                .collect()
        }
        fn clip_ref(s: &str, max_chars: usize) -> String {
            let s = strip_ref(s);
            let count = s.chars().count();
            if count <= max_chars {
                s
            } else {
                let kept: String = s.chars().take(max_chars).collect();
                format!("{kept}… (+{} chars)", count - max_chars)
            }
        }
        fn bounded_ref(text: &str, max: usize) -> Vec<String> {
            let max = max.max(3);
            let lines: Vec<&str> = text.lines().collect();
            if lines.len() <= max {
                return lines.iter().map(|s| s.to_string()).collect();
            }
            let head = max / 2;
            let tail = max - head - 1;
            let omitted = lines.len() - head - tail;
            let mut out: Vec<String> =
                lines[..head].iter().map(|s| s.to_string()).collect();
            out.push(format!("… ({omitted} lines elided in display)"));
            out.extend(lines[lines.len() - tail..].iter().map(|s| s.to_string()));
            out
        }
        fn strip_ansi(s: &str) -> String {
            let mut out = String::new();
            let mut chars = s.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '\x1b' {
                    if chars.peek() == Some(&'[') {
                        chars.next();
                        for c2 in chars.by_ref() {
                            if c2 == 'm' {
                                break;
                            }
                        }
                    }
                } else {
                    out.push(c);
                }
            }
            out
        }
        fn render_ref(prompt: &str, r: &crate::agent::TurnResult) -> String {
            let mut lines: Vec<String> = Vec::new();
            lines.push(format!(
                "› {}",
                clip_ref(&strip_ref(prompt), 200)
            ));
            for (i, step) in r.plan.iter().enumerate() {
                lines.push(format!(
                    "  [{}/{}] {}",
                    i + 1,
                    r.plan.len(),
                    clip_ref(&strip_ref(step), 200)
                ));
            }
            if let Some(preview) = &r.preview {
                lines.push("  diff preview:".to_string());
                for line in bounded_ref(preview, 40) {
                    lines.push(format!("    {}", strip_ref(&line)));
                }
            }
            if let Some(out) = &r.tool_output {
                for line in bounded_ref(out, 40) {
                    lines.push(format!("    {}", strip_ref(&line)));
                }
            }
            lines.push(format!("  {}", strip_ref(&r.summary)));
            let mut perf = format!(
                "perf {}ms · tools {} · provider {} · tok {}+{} ${:.4} cached {}",
                r.elapsed_ms,
                r.tool_calls,
                r.provider_name,
                r.prompt_tokens,
                r.completion_tokens,
                r.cost_usd,
                r.cached_tokens
            );
            if r.reasoning_tokens > 0 {
                perf = format!("{perf} reasoning {}", r.reasoning_tokens);
            }
            if r.reasoning_dropped {
                perf = format!("{perf} · reasoning=dropped");
            }
            lines.push(format!("  {perf}"));
            format!("{}\n", lines.join("\n"))
        }
        let mut state: u64 = 0x7265_6e64_6572_7475;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let frags_owned: Vec<String> = vec![
            "text".into(), "é𝄞".into(), "\u{1b}[31mred".into(),
            "a".repeat(150), "line\nbreak".into(), "  pad  ".into(),
        ];
        let gen = |next: &mut dyn FnMut() -> u64, frags: &Vec<String>, maxn: usize| -> String {
            let n = (next() % (maxn as u64 + 1)) as usize;
            let mut s = String::new();
            for _ in 0..n {
                s.push_str(&frags[(next() as usize) % frags.len()]);
                if next() % 3 == 0 {
                    s.push(' ');
                }
            }
            s
        };
        let costs = [0.0f64, 0.25, 1.5, 1234.56789, f64::NAN, f64::INFINITY, 1e20];
        let mut clean_provider_cases = 0usize;
        for _ in 0..1200 {
            let plan: Vec<String> = (0..(next() % 5) as usize)
                .map(|_| gen(&mut next, &frags_owned, 4))
                .collect();
            let preview = match next() % 3 {
                0 => None,
                1 => Some(gen(&mut next, &frags_owned, 10)),
                _ => Some(
                    (0..(next() % 70) as usize)
                        .map(|i| format!("{}line{i}", if i % 3 == 0 { "+" } else if i % 3 == 1 { "-" } else { " " }))
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
            };
            let tool_output = match next() % 3 {
                0 => None,
                _ => Some(gen(&mut next, &frags_owned, 60)),
            };
            let reasoning_tokens = if next() % 2 == 0 { 0 } else { (next() % 1000) as u64 };
            let provider_name = gen(&mut next, &frags_owned, 2);
            let result = crate::agent::TurnResult {
                plan,
                summary: gen(&mut next, &frags_owned, 6),
                tool_output,
                preview,
                elapsed_ms: next() % 200000,
                tool_calls: (next() % 50) as usize,
                provider_name: provider_name.clone(),
                prompt_tokens: next() % 1_000_000,
                completion_tokens: next() % 1_000_000,
                cached_tokens: next() % 1_000_000,
                reasoning_tokens,
                reasoning_dropped: next() % 3 == 0,
                cost_usd: costs[(next() as usize) % costs.len()],
            };
            let prompt = gen(&mut next, &frags_owned, 6);
            let mut out: Vec<u8> = Vec::new();
            render_turn_to(&mut out, &prompt, &result).unwrap();
            let got_raw = String::from_utf8_lossy(&out).into_owned();
            assert_eq!(
                strip_ansi(&got_raw),
                strip_ansi(&render_ref(&prompt, &result)),
                "render prompt={prompt:?} provider={provider_name:?} reasoning={reasoning_tokens} dropped={}",
                result.reasoning_dropped
            );
            if !provider_name.contains('\u{1b}') {
                clean_provider_cases += 1;
                assert!(!got_raw.contains('\u{1b}'), "escape leaked with clean provider: {got_raw:?}");
            }
        }
        assert!(clean_provider_cases > 500, "barely clean: {clean_provider_cases}");
    }

    #[test]
    fn doctor_composition_differential_fuzz() {
        // Doctor composition differential net (cycle 689):
        // doctor_with_usage glues independently netted
        // segments (key line, effort-sent predicate chain,
        // verify consent, lessons state, config-file notes,
        // notes/sessions/undo suffixes, usage segment) into
        // one line. Generated configs/workspaces are
        // cross-checked against a reference composition
        // calling the same segment oracles, pinning order,
        // conditions and the exact final format.
        fn doctor_ref(
            cfg: &Config,
            usage: Option<(usize, u64, u64, f64)>,
            reasoning_dropped: bool,
        ) -> String {
            let api_key = std::env::var("AUTOBUILD_API_KEY")
                .ok()
                .and_then(crate::config::clean_api_key);
            let has_key = api_key.is_some();
            let key_sendable = api_key
                .as_deref()
                .map(crate::provider::api_key_sendable)
                .unwrap_or(false);
            let effective_http = matches!(
                crate::provider::normalize_provider_name(&cfg.provider).as_str(),
                "http" | ""
            ) && cfg!(feature = "http");
            let key = doctor_key_line(has_key, effective_http, key_sendable);
            let verify_cmds = cfg.effective_verify_commands();
            let verify = if verify_cmds.is_empty() {
                "off".to_string()
            } else {
                let cmd = clip_display_line(&verify_cmds.join(" | "), 60);
                if cfg.verify_trusted {
                    format!("{cmd} (trusted)")
                } else if cfg.allow_shell {
                    format!("{cmd} (shell allowed)")
                } else {
                    format!("{cmd} (needs shell consent)")
                }
            };
            let lessons_path = clip_display_line(&cfg.lessons_file, 120);
            let lessons_trust = if cfg.lessons_trusted { "trusted" } else { "untrusted" };
            let lessons = if cfg.lessons_file.trim().is_empty() {
                "off".to_string()
            } else {
                match crate::agent::load_lessons_excerpt(
                    &cfg.workspace,
                    &cfg.lessons_file,
                    cfg.lessons_trusted,
                ) {
                    Some(ex) => format!(
                        "{} ({} chars loaded) ({})",
                        lessons_path,
                        ex.chars().count(),
                        lessons_trust
                    ),
                    None => {
                        let state = crate::agent::lessons_unloaded_state(
                            &cfg.workspace,
                            &cfg.lessons_file,
                            cfg.lessons_trusted,
                        )
                        .unwrap_or("missing");
                        format!("{lessons_path} ({state}) ({lessons_trust})")
                    }
                }
            };
            let provider_display = provider_display_for(&cfg.provider);
            let provider = if matches!(
                crate::provider::normalize_provider_name(&cfg.provider).as_str(),
                "http" | "mock" | ""
            ) {
                provider_display
            } else {
                format!("{provider_display} (unknown: expected http or mock)")
            };
            let effort = crate::provider::reasoning_effort_for(&cfg.model);
            let effort_sent = effective_http
                && key_sendable
                && crate::provider::model_sendable(&cfg.model)
                && crate::provider::endpoint_sendable(&cfg.endpoint);
            let effort_display = if effort_sent {
                effort.to_string()
            } else {
                format!("{effort} (not sent)")
            };
            let endpoint_display = endpoint_display_for(&cfg.endpoint, effort_sent);
            let mut config_notes: Vec<String> = Vec::new();
            if let Some(home) = crate::config::home_dir() {
                if let Some(reason) =
                    config_file_note(&home.join(".autocodes").join("config"))
                {
                    config_notes.push(format!("home config: {reason}"));
                }
            }
            if let Some(reason) =
                config_file_note(&cfg.workspace.join(".autobuild").join("config"))
            {
                config_notes.push(format!("workspace config: {reason}"));
            }
            let config_suffix = if config_notes.is_empty() {
                String::new()
            } else {
                format!(" config_files: {}", config_notes.join("; "))
            };
            let notes_suffix = notes_suffix_for(&cfg.workspace);
            let sessions_suffix = if cfg.workspace.join(".autobuild").exists() {
                let store = crate::session_store::SessionStore::new(&cfg.workspace);
                if store.blocked() {
                    " sessions=blocked (resume disabled)".to_string()
                } else {
                    let (n, capped) = store.count_capped(16 * 1024 * 1024);
                    if capped {
                        format!(" sessions={n}+ entr(ies) on disk (first 16MiB counted)")
                    } else {
                        format!(" sessions={n} entr(ies) on disk")
                    }
                }
            } else {
                String::new()
            };
            let undo_depth = crate::agent::load_undo_frames(&cfg.workspace).len();
            let undo_suffix = if undo_depth > 0 {
                format!(" undo={undo_depth} turn(s) undoable (/undo)")
            } else if crate::agent::undo_journal_blocked(&cfg.workspace) {
                " undo: blocked (journal unavailable) (/undo)".to_string()
            } else {
                String::new()
            };
            let usage_suffix = match usage {
                Some((turns, p, c, cost)) if turns > 0 => {
                    format!(" usage={turns} turn(s) tok {p}+{c} (${cost:.4}) (/usage)")
                }
                _ => String::new(),
            };
            let reasoning_suffix = if reasoning_dropped {
                " reasoning=dropped (sticky after empty replies)".to_string()
            } else {
                String::new()
            };
            let prof = cfg.model_profile();
            let profile_suffix = format!(
                " context={}tok max_out={}tok temp={} swarm_worker={}",
                prof.context_window_tokens, prof.max_output_tokens, cfg.temperature,
        if cfg.swarm_worker_model.is_empty() { "inherit" } else { cfg.swarm_worker_model.as_str() }
            );
            let policy_suffix = permission_policy_suffix(cfg);
            let mcp_suffix = mcp_servers_suffix(cfg);
            let budget_suffix = if cfg.max_wall_seconds > 0 || cfg.max_total_tokens > 0 || cfg.max_cost_usd > 0.0 {
                format!(
                    " budgets=wall:{}s tok:{} cost:${:.2}",
                    cfg.max_wall_seconds, cfg.max_total_tokens, cfg.max_cost_usd
                )
            } else {
                String::new()
            };
            format!(
                "workspace={} provider={} model={} endpoint={} max_turns={} auto_approve={} shell={} {key} | effort={} verify={} lessons={} tools={} http_feature={} shell_timeout={}s{config_suffix}{notes_suffix}{sessions_suffix}{undo_suffix}{usage_suffix}{reasoning_suffix}{profile_suffix}{budget_suffix}{policy_suffix}{mcp_suffix}",
                workspace_display_for(&cfg.workspace),
                provider,
                model_display_for(&cfg.model),
                endpoint_display,
                cfg.max_turns,
                cfg.auto_approve,
                if cfg.allow_shell { "allowed" } else { "disabled" },
                effort_display,
                verify,
                lessons,
                crate::provider::tool_definitions().len(),
                if cfg!(feature = "http") { "on" } else { "off" },
                cfg.shell_timeout
            )
        }
        let base = std::env::temp_dir().join(format!("ab-doctorcomp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut state: u64 = 0x646f_6374_6f72_636f;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let providers = ["http", "mock", "", "bogus", "HTTP"];
        let models = ["meta/muse-ember-1.1:free", "other-model", ""];
        let endpoints = [
            "https://openrouter.ai/api/v1/chat/completions",
            "http://localhost:9/x",
            "",
        ];
        let verifies = ["", "cargo test", "make check --long-command-that-exceeds-sixty-characters-in-total-length-for-clipping", " x "];
        let lessons_opts = ["", "lessons.md", "../escape.md", "sub/lessons.md"];
        let usages: [Option<(usize, u64, u64, f64)>; 3] =
            [None, Some((0, 10, 5, 0.5)), Some((3, 100, 50, 0.25))];
        let mut combos = 0usize;
        for variant in 0..6 {
            let ws = base.join(format!("w{variant}"));
            std::fs::create_dir_all(&ws).unwrap();
            match variant {
                1 => {
                    let store = crate::session_store::SessionStore::new(&ws);
                    let _ = store.append("user", "q");
                    let _ = store.append("assistant", "a");
                }
                2 => {
                    std::fs::write(ws.join("NOTES.md"), "- [ ] pending thing\n").unwrap();
                }
                3 => {
                    std::fs::create_dir_all(ws.join("sub")).unwrap();
                    std::fs::write(ws.join("sub/lessons.md"), "be concise\n").unwrap();
                    std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
                    std::fs::write(ws.join(".autobuild/config"), [0xffu8, b'x']).unwrap();
                }
                4 => {
                    std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
                    std::fs::write(ws.join(".autobuild/sessions.jsonl"), "not a store").unwrap();
                }
                5 => {
                    std::fs::write(ws.join("NOTES.md"), "plain notes\n").unwrap();
                    std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
                }
                _ => {}
            }
            for _ in 0..60 {
                let mut cfg = Config::default();
                cfg.workspace = ws.clone();
                cfg.provider =
                    providers[(next() as usize) % providers.len()].to_string();
                cfg.model = models[(next() as usize) % models.len()].to_string();
                cfg.endpoint =
                    endpoints[(next() as usize) % endpoints.len()].to_string();
                cfg.verify_command =
                    verifies[(next() as usize) % verifies.len()].to_string();
                cfg.verify_trusted = next() % 2 == 0;
                cfg.lessons_file =
                    lessons_opts[(next() as usize) % lessons_opts.len()].to_string();
                cfg.lessons_trusted = next() % 2 == 0;
                cfg.allow_shell = next() % 2 == 0;
                cfg.auto_approve = next() % 2 == 0;
                cfg.max_turns = (next() % 500) as usize;
                cfg.shell_timeout = (next() % 1000) as u64;
                let usage = usages[(next() as usize) % usages.len()];
                let dropped = next() % 2 == 0;
                assert_eq!(
                    doctor_with_usage(&cfg, usage, dropped),
                    doctor_ref(&cfg, usage, dropped),
                    "variant={variant} provider={} model={} ep={} verify={:?} lessons={:?}/{} usage={usage:?} dropped={dropped}",
                    cfg.provider, cfg.model, cfg.endpoint, cfg.verify_command, cfg.lessons_file, cfg.lessons_trusted
                );
                combos += 1;
            }
        }
        assert!(combos >= 300, "barely combos: {combos}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn slash_dispatch_differential_fuzz() {
        // Slash differential net (cycle 661): suggest_command
        // (edit-distance <= 2 over the command table, tokens
        // over 32 bytes never suggest, first minimal wins),
        // strip_yes_token (exact trailing --yes word only),
        // and REPL classification over generated inputs were
        // hand-spot-checked. Reference models re-derive the
        // documented semantics; REPL cases run scripted
        // mock-provider sessions in fresh workspaces and
        // assert branch-specific output markers.
        fn lev_ref(a: &str, b: &str) -> usize {
            let a: Vec<char> = a.chars().collect();
            let b: Vec<char> = b.chars().collect();
            let mut dp: Vec<Vec<usize>> = vec![vec![0; b.len() + 1]; a.len() + 1];
            for i in 0..=a.len() {
                dp[i][0] = i;
            }
            for j in 0..=b.len() {
                dp[0][j] = j;
            }
            for i in 1..=a.len() {
                for j in 1..=b.len() {
                    let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
                    dp[i][j] = (dp[i - 1][j] + 1)
                        .min(dp[i][j - 1] + 1)
                        .min(dp[i - 1][j - 1] + cost);
                }
            }
            dp[a.len()][b.len()]
        }
        fn suggest_ref(command_key: &str) -> Option<&'static str> {
            let token = command_key.split_whitespace().next()?;
            if token.len() > 32 {
                return None;
            }
            let mut best: Option<(usize, &'static str)> = None;
            for c in SLASH_COMMANDS {
                let d = lev_ref(token, c);
                if d <= 2 && best.map(|(bd, _)| d < bd).unwrap_or(true) {
                    best = Some((d, c));
                }
            }
            best.map(|(_, c)| c)
        }
        let mut state: u64 = 0x736c_6173_6864_6973;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let bases = [
            "/help", "/model", "/tools", "/doctor", "/traces", "/undo",
            "/usage", "/theme", "/clear", "/exit", "/quit", "/q", "/xyz", "/",
        ];
        for _ in 0..1500 {
            let mut tok: Vec<char> =
                bases[(next() as usize) % bases.len()].chars().collect();
            for _ in 0..(next() % 4) {
                let op = next() % 3;
                if tok.is_empty() {
                    tok.push('x');
                    continue;
                }
                let i = (next() as usize) % tok.len();
                match op {
                    0 => {
                        tok.remove(i);
                    }
                    1 => {
                        tok.insert(i, b"/abcxyzq"[(next() % 8) as usize] as char);
                    }
                    _ => {
                        tok[i] = b"/abcxyzq"[(next() % 8) as usize] as char;
                    }
                }
            }
            let mut input: String = tok.iter().collect();
            if next() % 4 == 0 {
                input.push_str(" extra words");
            }
            assert_eq!(
                suggest_command(&input),
                suggest_ref(&input),
                "suggest input={input:?}"
            );
        }
        assert!(suggest_command(&format!("/{}", "x".repeat(40))).is_none());
        // strip_yes_token reference.
        fn strip_ref(input: &str) -> (String, bool) {
            let trimmed = input.trim_end();
            if let Some(rest) = trimmed.strip_suffix("--yes") {
                if rest.is_empty() || rest.ends_with(char::is_whitespace) {
                    return (rest.trim().to_string(), true);
                }
            }
            (trimmed.to_string(), false)
        }
        let frags = ["hi", "--yes", " --yes", "--yes ", "a--yes", "--YES", "\t--yes", "x --yes y", "--yes--yes", "", "word"];
        let seps = [" ", "\t", "", "\n"];
        for _ in 0..1500 {
            let n = 1 + (next() % 4) as usize;
            let mut s = String::new();
            for i in 0..n {
                if i > 0 {
                    s.push_str(seps[(next() as usize) % seps.len()]);
                }
                s.push_str(frags[(next() as usize) % frags.len()]);
            }
            assert_eq!(strip_yes_token(&s), strip_ref(&s), "strip input={s:?}");
        }
        // REPL classification over scripted sessions.
        let cases: Vec<(&str, &str, &str)> = vec![
            ("/MODEL", "provider=mock (mock)", "Unknown command"),
            ("/model extra", "/model takes no arguments. Try /help", "provider=mock (mock)"),
            ("/undo", "undo: nothing to undo", "invalid count"),
            ("/undo abc", "undo: invalid count (expected 1..20)", "Did you mean"),
            ("/undo 0", "undo: invalid count (expected 1..20)", "Did you mean"),
            ("/undo 21", "undo: invalid count (expected 1..20)", "Did you mean"),
            ("/undo 3", "undo: nothing to undo", "invalid count"),
            ("/undo 2 extra", "undo: nothing to undo", "invalid count"),
            ("/hel", "Did you mean /help?", "takes no arguments"),
            ("/exitx", "Did you mean /exit?", "takes no arguments"),
            ("/zzzzzz", "Unknown command. Try /help", "Did you mean"),
            ("/usage", "usage: 0 turn(s)", "Unknown command"),
            ("/theme", "Automata navy/amber system:", "Unknown command"),
            ("/tools", "list [path]", "Unknown command"),
            ("/doctor", "api key:", "Unknown command"),
            ("/clear", "Conversation cleared from memory and disk.", "Unknown command"),
            ("/traces", "session ended", "Unknown command"),
            ("hello there", "session ended", "Unknown command"),
            ("fix --yes bug", "session ended", "Unknown command"),
        ];
        let base_dir = std::env::temp_dir().join(format!("ab-slashfuzz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base_dir);
        std::fs::create_dir_all(&base_dir).unwrap();
        for (idx, (line, want_present, want_absent)) in cases.iter().enumerate() {
            let ws = base_dir.join(format!("c{idx}"));
            std::fs::create_dir_all(&ws).unwrap();
            let mut cfg = Config::default();
            cfg.workspace = ws;
            cfg.provider = "mock".to_string();
            let script = format!("{line}\n/exit\n");
            let mut input = std::io::Cursor::new(script.into_bytes());
            let mut out: Vec<u8> = Vec::new();
            run_session_io(&mut input, &mut out, &cfg, false);
            let text = String::from_utf8_lossy(&out).into_owned();
            assert!(text.contains(want_present), "line={line:?} missing {want_present:?}:\n{text}");
            if !want_absent.is_empty() {
                assert!(!text.contains(want_absent), "line={line:?} should not contain {want_absent:?}:\n{text}");
            }
        }
        // /quit and /q terminate before later lines run.
        for quit in ["/QUIT", "/q"] {
            let ws = base_dir.join(format!("quit{}", quit.len()));
            std::fs::create_dir_all(&ws).unwrap();
            let mut cfg = Config::default();
            cfg.workspace = ws;
            cfg.provider = "mock".to_string();
            let mut input = std::io::Cursor::new(format!("{quit}\n/model\n").into_bytes());
            let mut out: Vec<u8> = Vec::new();
            run_session_io(&mut input, &mut out, &cfg, false);
            let text = String::from_utf8_lossy(&out).into_owned();
            assert!(text.contains("session ended"), "{quit} did not end session:\n{text}");
            assert!(!text.contains("provider=mock (mock)"), "{quit} did not terminate:\n{text}");
        }
        let _ = std::fs::remove_dir_all(&base_dir);
    }

    #[test]
    fn slash_commands_are_case_insensitive_and_help_lists_aliases() {
        // Dispatch matched exact lowercase only: /MODEL fell to
        // "Unknown command". Command words carry no arguments,
        // so case-folding the dispatch key is safe (prompt text
        // in the default arm keeps its original case). Help
        // also omitted the implemented /quit and /q aliases.
        let mut cfg = Config::default();
        cfg.workspace =
            std::env::temp_dir().join(format!("ab-slashcase-{}", std::process::id()));
        std::fs::create_dir_all(&cfg.workspace).unwrap();
        cfg.provider = "mock".to_string();
        let mut input = std::io::Cursor::new(b"/MODEL\n/EXIT\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("provider=mock (mock)"), "/MODEL not dispatched: {text}");
        assert!(!text.contains("Unknown command"), "uppercase command unknown: {text}");
        assert!(help_text().contains("/quit"), "help omits /quit alias: {}", help_text());
        assert!(help_text().contains("/q"), "help omits /q alias");
        // Near-miss typos get a suggestion; far-off strings don't.
        let mut input = std::io::Cursor::new(b"/MODLE\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("Did you mean /model?"), "no suggestion for typo: {text}");
        let mut input = std::io::Cursor::new(b"/zzzzzz\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("Unknown command. Try /help"), "plain unknown lost: {text}");
        assert!(!text.contains("Did you mean"), "far-off command got a suggestion: {text}");
        // A known command with stray arguments names the real
        // problem (and must not "suggest" the command typed).
        let mut input = std::io::Cursor::new(b"/model foo\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("/model takes no arguments"), "stray-arg error missing: {text}");
        assert!(!text.contains("Did you mean /model?"), "exact command suggested to itself: {text}");
        let _ = std::fs::remove_dir_all(&cfg.workspace);
    }

    #[test]
    fn repl_line_reader_bounds_and_resyncs() {
        // The REPL read lines() unbounded: one giant pasted line
        // allocates whole before any handling. It must cap at the
        // shared MCP line limit, discard over-cap lines without
        // materializing them, and resync at the next newline.
        use std::io::Cursor;
        let mut cur = Cursor::new(b"hello\nworld\n".to_vec());
        assert!(matches!(
            read_repl_line(&mut cur).unwrap(),
            crate::mcp::LineRead::Line(ref s) if s == "hello"
        ));
        let mut big = vec![b'x'; crate::mcp::MAX_LINE_BYTES + 1];
        big.extend_from_slice(b"\nnext\n");
        let mut cur = Cursor::new(big);
        assert!(matches!(
            read_repl_line(&mut cur).unwrap(),
            crate::mcp::LineRead::TooLong
        ));
        assert!(matches!(
            read_repl_line(&mut cur).unwrap(),
            crate::mcp::LineRead::Line(ref s) if s == "next"
        ));
        assert!(matches!(
            read_repl_line(&mut cur).unwrap(),
            crate::mcp::LineRead::Eof
        ));
    }

    #[cfg(unix)]
    #[cfg(unix)]
    #[test]
    fn splash_marks_unreadable_session_store() {
        // Blocked-cause wording parity (cycle 549): since
        // 544 blocked() also covers permission-denied files,
        // the splash label must name that cause, not claim
        // only symlinked/non-regular paths block.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-splashunread-{}", std::process::id()));
        let store = crate::session_store::SessionStore::new(&dir);
        store.append("user", "q").unwrap();
        std::fs::set_permissions(&store.path, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::File::open(&store.path).is_ok() {
            let _ = std::fs::set_permissions(&store.path, std::fs::Permissions::from_mode(0o644));
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let mut input = std::io::Cursor::new(b"/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("unreadable"), "blocked cause unnamed:\n{text}");
        let _ = std::fs::set_permissions(&store.path, std::fs::Permissions::from_mode(0o644));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn splash_marks_blocked_session_store() {
        // A symlinked/non-regular/unreadable session path is refused by
        // every store operation, but the splash counted it as
        // "0 entr(ies) on disk" - indistinguishable from an
        // empty store. Blocked must say blocked.
        let dir = std::env::temp_dir().join(format!("ab-splashblock-{}", std::process::id()));
        let sessions = dir.join(".autobuild").join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        let st = std::process::Command::new("mkfifo")
            .arg(sessions.join("session.jsonl"))
            .status()
            .expect("mkfifo available");
        assert!(st.success(), "mkfifo failed");
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let mut input = std::io::Cursor::new(b"/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("blocked"), "blocked store unmarked:\n{text}");
        assert!(
            !text.contains("0 entr(ies) on disk"),
            "blocked store mislabeled as empty:\n{text}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn splash_shows_undo_state() {
        // Startup parity with doctor: a persisted undo journal
        // is announced on the splash so the operator knows the
        // last turn can still be rewound after a restart.
        let dir = std::env::temp_dir().join(format!("ab-splashundo-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".autobuild")).unwrap();
        std::fs::write(
            dir.join(".autobuild/undo.jsonl"),
            "{\"path\":\"a.txt\",\"exists\":true,\"data_b64\":\"aGVsbG8K\"}\n{\"frame\":true}\n",
        )
        .unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let mut input = std::io::Cursor::new(b"/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("undo: 1 turn(s) undoable"), "undo state unmarked:\n{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn splash_marks_blocked_undo_journal() {
        // Splash parity with doctor: an unreadable undo
        // journal is named blocked at startup, not silently
        // absent like a workspace that never journaled.
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-splashundoblock-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".autobuild")).unwrap();
        let journal = dir.join(".autobuild/undo.jsonl");
        std::fs::write(
            &journal,
            "{\"path\":\"a.txt\",\"exists\":true,\"data_b64\":\"aGVsbG8K\"}\n{\"frame\":true}\n",
        )
        .unwrap();
        std::fs::set_permissions(&journal, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::File::open(&journal).is_ok() {
            let _ = std::fs::set_permissions(&journal, std::fs::Permissions::from_mode(0o644));
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let mut input = std::io::Cursor::new(b"/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("undo: blocked"), "blocked journal unmarked on splash:\n{text}");
        let _ = std::fs::set_permissions(&journal, std::fs::Permissions::from_mode(0o644));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn splash_shows_notes_state() {
        // Doctor (342) and the resume plan (343) state the
        // notes/checklist state; the REPL splash - the third
        // session-start surface - was silent. Presence-only
        // (absent is the norm), wording shared with doctor via
        // notes_suffix_for so the surfaces cannot drift.
        let dir = std::env::temp_dir().join(format!("ab-splashnotes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let run_splash = |cfg: &Config| -> String {
            let mut input = std::io::Cursor::new(b"/exit\n".to_vec());
            let mut out: Vec<u8> = Vec::new();
            run_session_io(&mut input, &mut out, cfg, false);
            String::from_utf8_lossy(&out).into_owned()
        };
        let text = run_splash(&cfg);
        assert!(!text.contains("notes: NOTES.md"), "phantom notes line:\n{text}");
        let content = "# NOTES\n\n- [ ] a\n- [ ] b\n";
        std::fs::write(dir.join("NOTES.md"), content).unwrap();
        let text = run_splash(&cfg);
        let want = format!("notes: NOTES.md ({} chars loaded, 2 unchecked)", content.chars().count());
        assert!(text.contains(&want), "splash notes state unmarked (want {want}):\n{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn help_lists_exactly_the_slash_commands() {
        // Help/dispatch drift was fixed by hand three times
        // (cycles 308/319-321): pin both directions token-wise
        // so adding a command without updating /help (or
        // advertising a phantom one) fails here, not in a
        // user's terminal. Aliases group on the /exit line.
        let tokens: Vec<&str> = help_text()
            .split_whitespace()
            .map(|t| t.trim_matches(|c| matches!(c, '(' | ')' | ',')))
            .filter(|t| t.starts_with('/'))
            .collect();
        for cmd in SLASH_COMMANDS {
            assert!(tokens.contains(&cmd), "help omits {cmd}: tokens={tokens:?}");
        }
        for tok in &tokens {
            assert!(
                SLASH_COMMANDS.contains(tok),
                "help advertises unknown command {tok}: tokens={tokens:?}"
            );
        }
    }

    #[test]
    fn slash_traces_exports_store() {
        // /traces parity with the `autobuild traces` subcommand
        // (cycle 386): same bounded export, in-session.
        let dir = std::env::temp_dir().join(format!("ab-slashtraces-{}", std::process::id()));
        let sessions = dir.join(".autobuild").join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::write(
            sessions.join("session.jsonl"),
            "{\"role\":\"user\",\"content\":\"hello-q\"}\n{\"role\":\"assistant\",\"content\":\"hello-a\"}\n",
        )
        .unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let mut input = std::io::Cursor::new(b"/traces\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("hello-q"), "trace export missing user entry:\n{text}");
        assert!(text.contains("hello-a"), "trace export missing assistant entry:\n{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn slash_undo_restores_last_turn() {
        // /undo rewinds the last turn's file edits in-session:
        // a direct edit turn, then /undo, returns the file to
        // its exact prior bytes and says what it restored.
        let dir = std::env::temp_dir().join(format!("ab-slashundo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let mut input =
            std::io::Cursor::new(b"edit a.txt: hello => world --yes\n/undo\n/undo\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "hello\n", "{text}");
        assert!(text.contains("undo: restored a.txt"), "undo restore unreported:\n{text}");
        assert!(text.contains("nothing to undo"), "second undo should be empty:\n{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn slash_undo_count_rewinds_multiple_turns() {
        // Rewind to a point, not just one step: /undo N pops N
        // journal frames (bounded 1..20, invalid counts named),
        // restoring each turn's files in LIFO order.
        let dir = std::env::temp_dir().join(format!("ab-slashundo2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let mut input = std::io::Cursor::new(
            b"edit a.txt: one => two --yes\nedit a.txt: two => three --yes\n/undo 2\n/undo 0\n/undo x\n/exit\n"
                .to_vec(),
        );
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "one\n", "{text}");
        assert_eq!(text.matches("undo: restored a.txt").count(), 2, "{text}");
        assert!(text.contains("undo: invalid count"), "bad count unnamed:\n{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn slash_usage_shows_session_totals() {
        // /usage renders the agent-side accumulated totals:
        // turns, tokens, cache share, reasoning, cost — the
        // session-cost visibility the perf lines only show
        // per-turn. Direct-grammar turns count as turns with
        // zero provider tokens.
        let dir = std::env::temp_dir().join(format!("ab-slashusage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let mut input =
            std::io::Cursor::new(b"read a.txt\n/usage\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("usage: 1 turn(s)"), "usage line missing:\n{text}");
        assert!(text.contains("tok 0+0"), "zero-token totals unmarked:\n{text}");
        assert!(text.contains("cached 0"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn display_commands_full_copy_find_quiet_open() {
        // T1-T9 display surface: /full reprints the last response
        // labeled, /copy emits an OSC 52 clipboard sequence,
        // /find searches the transcript, /quiet toggles focus,
        // /open persists the response (no editor: not a live tty).
        let dir =
            std::env::temp_dir().join(format!("ab-dispcmd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "needleline\n").unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let mut input = std::io::Cursor::new(
            b"/full\nread a.txt\n/full\n/copy\n/find read a.txt\n/quiet\n/quiet\n/open\n/exit\n"
                .to_vec(),
        );
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("full: no completed turn yet"), "{text}");
        assert!(text.contains("autobuild:"), "/full label missing:\n{text}");
        assert!(text.contains("needleline"), "/full body missing:\n{text}");
        assert!(text.contains("\x1b]52;c;"), "OSC52 missing:\n{text:?}");
        assert!(text.contains("sent to clipboard via OSC 52"), "{text}");
        assert!(text.contains("find: 2 match(es)"), "{text}");
        assert!(text.contains("user: read a.txt"), "find labels:\n{text}");
        assert!(text.contains("quiet: on"), "{text}");
        assert!(text.contains("quiet: off"), "{text}");
        assert!(text.contains("open: wrote"), "{text}");
        let saved = std::fs::read_to_string(dir.join(".autobuild/last-response.md"))
            .expect("last-response.md written");
        assert!(saved.contains("Read a.txt"), "saved response: {saved}");
        // base64 pin (RFC 4648 vectors).
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(utc_hms(0), "00:00:00");
        assert_eq!(utc_hms(86_399), "23:59:59");
        assert_eq!(utc_hms(90_061), "01:01:01");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn slash_doctor_shows_session_usage() {
        // Doctor is the status surface operators check first: once
        // the session has spent tokens, its line carries the same
        // accumulated totals /usage reports (presence-only, like
        // undo=). Before any turn the segment stays absent.
        let dir = std::env::temp_dir().join(format!("ab-slashdocusage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let mut input = std::io::Cursor::new(b"/doctor\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(!text.contains("usage="), "phantom usage segment before any turn:\n{text}");
        let mut input =
            std::io::Cursor::new(b"read a.txt\n/doctor\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("usage=1 turn(s)"), "doctor usage segment missing:\n{text}");
        assert!(text.contains("tok 0+0"), "doctor usage tokens unmarked:\n{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tui_status_bar_counts_true_session_turns_and_usage() {
        // Status-line parity: the TUI status bar is the persistent
        // at-a-glance surface, so it must show the true session
        // turn count (not the 6-pair retained-history length,
        // which freezes) plus accumulated token/cost totals.
        let dir = std::env::temp_dir().join(format!("ab-tuiusage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        cfg.model = "m1".to_string();
        let mut input = std::io::Cursor::new(
            "read a.txt\n".repeat(8) + "/exit\n",
        );
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, true);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("turns 8"), "status bar froze at retained-history length:\n{text}");
        assert!(text.contains("tok 0+0 $0.0000"), "status bar lacks usage:\n{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn display_line_clips_long_metadata_lines() {
        // Prompt echoes and plan steps are metadata, printed raw:
        // a paste-sized prompt or a heredoc command in a plan
        // step floods the REPL. Clip per line (chars, marked);
        // the summary (the requested answer) is NOT clipped here.
        let long = "x".repeat(500);
        let clipped = clip_display_line(&long, 200);
        // Elision quantified exactly (house cap-marker policy):
        // kept 200 + ellipsis + "(+300 chars)" accounting.
        assert!(clipped.contains("(+300 chars)"), "clip elision unquantified: {clipped}");
        assert!(clipped.starts_with(&"x".repeat(200)), "kept prefix wrong: {clipped}");
        assert_eq!(clip_display_line("short", 200), "short");
        let uni = clip_display_line(&"é".repeat(300), 200);
        assert!(uni.contains("(+100 chars)"), "clip must count chars, not bytes: {uni}");
    }

    #[test]
    fn display_lines_elide_middle_of_long_output() {
        // render_turn printed tool_output/preview line-by-line
        // unbounded: a direct read/shell output with thousands of
        // short lines floods the REPL. Display must elide the
        // middle (head+tail kept, count disclosed).
        let text: Vec<String> = (0..100).map(|i| format!("line{i}")).collect();
        let shown = bounded_display_lines(&text.join("\n"), 40);
        assert!(shown.len() <= 40, "display unbounded: {} lines", shown.len());
        assert_eq!(shown[0], "line0");
        assert_eq!(shown[shown.len() - 1], "line99");
        assert!(
            shown.iter().any(|l| l.contains("lines elided")),
            "no elision marker: {shown:?}"
        );
        assert!(!shown.iter().any(|l| l == "line50"), "middle not elided");
        // Short output passes through unchanged.
        assert_eq!(bounded_display_lines("a\nb\n", 40), vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn seed_from_store_only_when_store_exists() {
        // One-shot resume must not create state in fresh workspaces
        // (benchmarks/scripts run there): seed only when a session
        // store already exists, capped at the last 6 paired turns.
        let dir = std::env::temp_dir().join(format!("ab-seedstore-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let store = SessionStore::new(&dir);
        let mut agent = Agent::new(&cfg);
        assert_eq!(seed_from_store(&mut agent, &store), 0);
        assert!(!store.path.exists(), "seeding created a store in a fresh workspace");
        for i in 0..8 {
            store.append("user", &format!("q{i}")).unwrap();
            store.append("assistant", &format!("a{i}")).unwrap();
        }
        assert_eq!(seed_from_store(&mut agent, &store), 6);
        assert_eq!(agent.history[0].0, "q2");
        assert_eq!(agent.history[5].1, "a7");
        // 16 entries on disk, window loads last 12: omitted = 4
        // entries exactly (uncapped), recorded for labelling.
        assert_eq!(agent.resume_omitted(), (4, false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn yes_approval_requires_trailing_token() {
        // Consent must be an exact trailing token, not a substring
        // mention: "explain --yes" must not approve writes, and a
        // trailing approval token is stripped exactly once.
        assert_eq!(
            strip_yes_token("write a.txt: hi --yes"),
            ("write a.txt: hi".to_string(), true)
        );
        assert_eq!(
            strip_yes_token("explain --yes flag"),
            ("explain --yes flag".to_string(), false)
        );
        assert_eq!(
            strip_yes_token("write a.txt: x--yes"),
            ("write a.txt: x--yes".to_string(), false)
        );
        assert_eq!(strip_yes_token("--yes"), (String::new(), true));
        assert_eq!(
            strip_yes_token("write a.txt: --yes --yes"),
            ("write a.txt: --yes".to_string(), true)
        );
    }

    #[test]
    fn doctor_shows_lessons_trust_state() {
        // Doctor already shows verify consent state; lessons
        // showed only path/char count — the trusted/untrusted
        // provenance (cycles 29/79) was invisible there.
        let dir = std::env::temp_dir().join(format!("ab-doctortrust-{}", std::process::id()));
        let ldir = dir.join(".autobuild");
        std::fs::create_dir_all(&ldir).unwrap();
        std::fs::write(ldir.join("lessons.md"), "x\n").unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        cfg.lessons_file = ".autobuild/lessons.md".to_string();
        cfg.lessons_trusted = false;
        let line = doctor(&cfg);
        assert!(line.contains("(untrusted)"), "untrusted lessons unmarked: {line}");
        cfg.lessons_trusted = true;
        let line = doctor(&cfg);
        assert!(line.contains("(trusted)"), "trusted lessons unmarked: {line}");
        assert!(!line.contains("untrusted"), "trusted lessons mislabelled: {line}");
        // Missing file keeps the trust state visible too.
        cfg.lessons_file = ".autobuild/nope.md".to_string();
        cfg.lessons_trusted = false;
        let line = doctor(&cfg);
        assert!(line.contains("(missing) (untrusted)"), "missing lessons trust lost: {line}");
        // Existing-but-empty is not missing.
        std::fs::write(ldir.join("empty.md"), "").unwrap();
        cfg.lessons_file = ".autobuild/empty.md".to_string();
        let line = doctor(&cfg);
        assert!(
            line.contains("(unreadable or empty) (untrusted)"),
            "empty lessons mislabelled missing: {line}"
        );
        // Untrusted path outside the jail is not missing either:
        // resolution refuses it before any existence check.
        let outside = dir.join("outside.md");
        std::fs::write(&outside, "secret\n").unwrap();
        cfg.lessons_file = outside.to_string_lossy().to_string();
        let line = doctor(&cfg);
        assert!(
            line.contains("(outside workspace jail) (untrusted)"),
            "jailed-out lessons mislabelled missing: {line}"
        );
        assert!(!line.contains("(missing)"), "jailed-out lessons called missing: {line}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn doctor_shows_session_store_state() {
        // Splash marks blocked stores (cycle 336); doctor - the
        // capability-transparency surface - said nothing about
        // sessions at all: absent stays silent (the norm, like
        // config_files/notes), an empty store must read as an
        // honest zero, and a blocked store must never read as 0.
        let dir = std::env::temp_dir().join(format!("ab-docsess-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let line = doctor(&cfg);
        assert!(!line.contains("sessions="), "phantom sessions segment: {line}");
        std::fs::create_dir_all(dir.join(".autobuild")).unwrap();
        let line = doctor(&cfg);
        assert!(
            line.contains("sessions=0 entr(ies) on disk"),
            "empty store unmarked: {line}"
        );
        // Populated: two parseable entries.
        let sessions = dir.join(".autobuild").join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::write(
            sessions.join("session.jsonl"),
            "{\"role\":\"user\",\"content\":\"hi\"}\n{\"role\":\"assistant\",\"content\":\"yo\"}\n",
        )
        .unwrap();
        let line = doctor(&cfg);
        assert!(
            line.contains("sessions=2 entr(ies) on disk"),
            "populated store count wrong: {line}"
        );
        // Blocked (FIFO at the session path): blocked, not zero.
        std::fs::remove_file(sessions.join("session.jsonl")).unwrap();
        let st = std::process::Command::new("mkfifo")
            .arg(sessions.join("session.jsonl"))
            .status()
            .expect("mkfifo available");
        assert!(st.success(), "mkfifo failed");
        let line = doctor(&cfg);
        assert!(line.contains("sessions=blocked"), "blocked store unmarked: {line}");
        assert!(!line.contains("sessions=0"), "blocked store mislabeled as empty: {line}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn doctor_shows_reasoning_dropped_state() {
        // Sticky reasoning-drop state (cycle 587): once the
        // provider has dropped its reasoning request after
        // empty replies (cycle 584), doctor marks it
        // (presence-only segment, like undo=/usage=);
        // the normal state stays silent.
        let cfg = Config::default();
        assert!(
            !doctor_with_usage(&cfg, None, false).contains("reasoning=dropped"),
            "phantom reasoning segment"
        );
        let line = doctor_with_usage(&cfg, None, true);
        assert!(line.contains("reasoning=dropped"), "dropped state unmarked: {line}");
        assert!(line.contains("sticky"), "remedy/context unnamed: {line}");
    }

    #[test]
    fn doctor_shows_undo_state() {
        // Recovery state must be visible before it is needed:
        // a persisted undo journal shows its depth in doctor
        // (presence-only segment, like notes/sessions); absent
        // journal stays silent (the norm).
        let dir = std::env::temp_dir().join(format!("ab-doctorundo-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".autobuild")).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        assert!(!doctor(&cfg).contains("undo="), "phantom undo segment");
        std::fs::write(
            dir.join(".autobuild/undo.jsonl"),
            "{\"path\":\"a.txt\",\"exists\":true,\"data_b64\":\"aGVsbG8K\"}\n{\"frame\":true}\n",
        )
        .unwrap();
        let line = doctor(&cfg);
        assert!(line.contains("undo=1"), "undo depth unmarked: {line}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn blocked_undo_labels_are_cause_neutral() {
        // Blocked-cause wording honesty (cycle 550): a
        // SYMLINKED journal is blocked()/true but not
        // "unreadable" - doctor and splash must not claim
        // unreadable for symlink causes (cycle 547 labels
        // over-specified the cause).
        let dir = std::env::temp_dir().join(format!("ab-undoblockword-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".autobuild")).unwrap();
        std::fs::write(
            dir.join("real.jsonl"),
            "{\"path\":\"a.txt\",\"exists\":true,\"data_b64\":\"aGVsbG8K\"}\n{\"frame\":true}\n",
        )
        .unwrap();
        std::os::unix::fs::symlink(
            dir.join("real.jsonl"),
            dir.join(".autobuild/undo.jsonl"),
        )
        .unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let line = doctor(&cfg);
        assert!(line.contains("undo: blocked"), "symlinked journal unmarked: {line}");
        assert!(
            !line.contains("journal unreadable"),
            "doctor claims unreadable for a symlink cause: {line}"
        );
        let mut input = std::io::Cursor::new(b"/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut input, &mut out, &cfg, false);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("undo: blocked"), "splash unmarked:\n{text}");
        assert!(
            !text.contains("journal unreadable"),
            "splash claims unreadable for a symlink cause:\n{text}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn doctor_marks_blocked_undo_journal() {
        // A permission-denied journal file must not read as
        // "no journal": doctor names it blocked (the cycle-544
        // session-store honesty class, undo variant).
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ab-doctorundoblock-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".autobuild")).unwrap();
        let journal = dir.join(".autobuild/undo.jsonl");
        std::fs::write(
            &journal,
            "{\"path\":\"a.txt\",\"exists\":true,\"data_b64\":\"aGVsbG8K\"}\n{\"frame\":true}\n",
        )
        .unwrap();
        std::fs::set_permissions(&journal, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::File::open(&journal).is_ok() {
            // Privileged (root): mode bits do not block reads.
            let _ = std::fs::set_permissions(&journal, std::fs::Permissions::from_mode(0o644));
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let line = doctor(&cfg);
        assert!(line.contains("undo: blocked"), "blocked journal unmarked: {line}");
        assert!(!line.contains("undo="), "blocked journal mislabeled with depth: {line}");
        let _ = std::fs::set_permissions(&journal, std::fs::Permissions::from_mode(0o644));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn doctor_shows_notes_state() {
        // Cycle 301 pages NOTES.md into every run's context;
        // doctor must surface that injection (presence-only,
        // like config_files) instead of leaving ~6k chars of
        // hidden context. Absent stays unmentioned; oversized
        // shows the excerpted count, not the raw file size.
        let dir = std::env::temp_dir().join(format!("ab-doctornotes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let line = doctor(&cfg);
        assert!(!line.contains("notes:"), "phantom notes segment: {line}");
        std::fs::write(dir.join("NOTES.md"), "progress\n").unwrap();
        let line = doctor(&cfg);
        assert!(
            line.contains("notes: NOTES.md (9 chars loaded)"),
            "notes state unmarked: {line}"
        );
        std::fs::write(dir.join("NOTES.md"), "a".repeat(7000)).unwrap();
        let line = doctor(&cfg);
        assert!(line.contains("notes: NOTES.md ("), "oversized notes unmarked: {line}");
        assert!(!line.contains("7000"), "raw notes size claimed loaded: {line}");
        std::fs::write(dir.join("NOTES.md"), "").unwrap();
        let line = doctor(&cfg);
        assert!(
            line.contains("notes: NOTES.md (present, nothing loaded)"),
            "empty notes mislabelled: {line}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn doctor_notes_suffix_counts_unchecked_items() {
        // The checklist finish-deferral (cycle 341) keys on
        // unchecked "- [ ]" items in the resumed notes; the
        // operator surface must show that count too, or the
        // deferral reads as inexplicable. Counted on the same
        // excerpt the loop injects.
        let dir = std::env::temp_dir().join(format!("ab-docnotescheck-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        let content = "# NOTES\n\n- [ ] alpha behavior\n- [ ] beta behavior\n- [x] c\n";
        std::fs::write(dir.join("NOTES.md"), content).unwrap();
        let line = doctor(&cfg);
        let want = format!("({} chars loaded, 2 unchecked)", content.chars().count());
        assert!(line.contains(&want), "unchecked count unmarked (want {want}): {line}");
        assert!(
            line.contains("next: alpha behavior"),
            "next unchecked item unmarked: {line}"
        );
        let content = "# NOTES\n\n- [x] a\n- [x] b\n";
        std::fs::write(dir.join("NOTES.md"), content).unwrap();
        let line = doctor(&cfg);
        assert!(!line.contains("unchecked"), "all-checked notes claim unchecked: {line}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn doctor_bounds_config_values() {
        // Doctor is the transparency surface: oversized config
        // values (env-supplied, unbounded) must clip with a mark,
        // not flood one line; the verify command's 60-char clip
        // must likewise be marked (it was silent).
        let mut cfg = Config::default();
        cfg.model = "m".repeat(5_000);
        cfg.endpoint = "e".repeat(5_000);
        cfg.provider = "p".repeat(5_000);
        cfg.workspace = std::path::PathBuf::from(format!("/tmp/{}", "w".repeat(5_000)));
        cfg.lessons_file = "L".repeat(5_000);
        cfg.verify_command = "v".repeat(5_000);
        let line = doctor(&cfg);
        assert!(
            line.chars().count() <= 1_200,
            "doctor line unbounded: {} chars",
            line.chars().count()
        );
        assert!(
            line.matches('…').count() >= 5,
            "clipped doctor values unmarked: {}",
            line.chars().take(300).collect::<String>()
        );
    }

    #[test]
    fn doctor_shows_effort_verify_lessons_and_tools() {
        let mut cfg = Config::default();
        let line = doctor(&cfg);
        assert!(line.contains("effort=max"), "{line}");
        assert!(line.contains("verify=off"), "{line}");
        assert!(line.contains("lessons=off"), "{line}");
        assert!(line.contains("tools=18"), "{line}");
        assert!(line.contains("shell_timeout=180"), "{line}");
        cfg.verify_command = "cargo test".to_string();
        cfg.lessons_file = ".autobuild/lessons.md".to_string();
        let line = doctor(&cfg);
        assert!(line.contains("verify=cargo test"), "{line}");
        assert!(line.contains("(needs shell consent)"), "{line}");
        assert!(line.contains("lessons=.autobuild/lessons.md"), "{line}");
        cfg.model = "other/model".to_string();
        assert!(doctor(&cfg).contains("effort=default"), "non-muse effort");
    }

    #[test]
    fn doctor_verify_label_matches_gate_consent() {
        // The verify gate executes when allow_shell OR
        // verify_trusted (agent.rs consent predicate). Doctor
        // checked only verify_trusted, labelling an
        // allow_shell-backed command "(needs shell consent)"
        // when consent was already granted.
        let mut cfg = Config::default();
        cfg.verify_command = "cargo test".to_string();
        cfg.verify_trusted = false;
        cfg.allow_shell = false;
        let line = doctor(&cfg);
        assert!(line.contains("(needs shell consent)"), "unconsented verify unmarked: {line}");
        cfg.allow_shell = true;
        let line = doctor(&cfg);
        assert!(
            line.contains("(shell allowed)"),
            "allow_shell verify still labelled needs-consent: {line}"
        );
        assert!(!line.contains("(needs shell consent)"), "{line}");
        cfg.allow_shell = false;
        cfg.verify_trusted = true;
        let line = doctor(&cfg);
        assert!(line.contains("(trusted)"), "trusted verify label lost: {line}");
    }

    #[test]
    fn doctor_effort_marks_unsent_without_http() {
        // effort is only sent on the HttpProvider path. Doctor
        // printed the model-derived effort unconditionally, so
        // mock/no-key/unknown configurations claimed effort=max
        // for requests that never happen.
        let mut cfg = Config::default();
        cfg.provider = "mock".to_string();
        let line = doctor(&cfg);
        assert!(line.contains("effort=max (not sent)"), "mock effort unmarked: {line}");
        cfg.provider = "htpt".to_string();
        let line = doctor(&cfg);
        assert!(line.contains("effort=max (not sent)"), "unknown-provider effort unmarked: {line}");
    }

    #[test]
    fn doctor_key_line_marks_unused_key() {
        // Present-but-unused keys (mock/unknown/feature-less
        // configurations) must not read as active credentials.
        assert_eq!(
            doctor_key_line(true, false, true),
            "api key: present (env, never stored; unused: not an http provider)"
        );
        assert_eq!(
            doctor_key_line(true, true, true),
            "api key: present (env, never stored)"
        );
        assert_eq!(
            doctor_key_line(false, true, false),
            "api key: none — local provider active"
        );
        assert_eq!(
            doctor_key_line(false, false, false),
            "api key: none — local provider active"
        );
        // A whitespace/control-containing key is refused by
        // http_chat pre-send (cycles 258/269): doctor must not
        // present it as an active credential.
        assert_eq!(
            doctor_key_line(true, true, false),
            "api key: present (env, never stored; malformed: whitespace or control characters)"
        );
        assert_eq!(
            doctor_key_line(true, false, false),
            "api key: present (env, never stored; unused: not an http provider)"
        );
    }

    #[test]
    fn doctor_endpoint_marks_unused_without_http() {
        // The endpoint is only ever dialed by HttpProvider.
        // Mock/unknown configurations printed it bare, implying
        // a live destination that no code path will contact.
        let mut cfg = Config::default();
        cfg.provider = "mock".to_string();
        let line = doctor(&cfg);
        assert!(
            line.contains("endpoint=https://openrouter.ai/api/v1/chat/completions (unused)"),
            "unused endpoint unmarked: {line}"
        );
        cfg.provider = "htpt".to_string();
        let line = doctor(&cfg);
        assert!(line.contains("(unused)"), "error-provider endpoint unmarked: {line}");
    }

    #[test]
    fn endpoint_display_marks_plaintext_when_dialed() {
        // A dialed http:// endpoint sends the API key in
        // cleartext; doctor and /model printed it bare like
        // the default https endpoint. Mark it (only when
        // actually dialed - unused endpoints keep "(unused)").
        assert_eq!(
            endpoint_display_for("http://example.invalid/v1", true),
            "http://example.invalid/v1 (plaintext)"
        );
        assert_eq!(
            endpoint_display_for("HTTP://example.invalid/v1", true),
            "HTTP://example.invalid/v1 (plaintext)"
        );
        assert_eq!(
            endpoint_display_for("https://example.invalid/v1", true),
            "https://example.invalid/v1"
        );
        assert_eq!(
            endpoint_display_for("http://example.invalid/v1", false),
            "http://example.invalid/v1 (unused)"
        );
    }

    #[test]
    fn endpoint_display_marks_empty_endpoint() {
        // An empty/whitespace endpoint printed as a blank in
        // doctor//model, indistinguishable from a rendering bug.
        assert_eq!(endpoint_display_for("", true), "(empty)");
        assert_eq!(endpoint_display_for("   ", true), "(empty)");
        assert_eq!(endpoint_display_for("", false), "(empty) (unused)");
    }

    #[test]
    fn doctor_marks_empty_model() {
        // Same blank-render flaw as the endpoint (cycle 270):
        // an empty model printed as `model=` with nothing after.
        assert_eq!(model_display_for(""), "(empty)");
        assert_eq!(model_display_for("   "), "(empty)");
        assert_eq!(model_display_for("some/model"), "some/model");
        let mut cfg = Config::default();
        cfg.model = String::new();
        let text = doctor(&cfg);
        assert!(text.contains("model=(empty)"), "doctor model blank: {text}");
        // http_chat refuses blank models before sending, so the
        // effort claim must read not-sent regardless of any key.
        assert!(
            text.contains("effort=default (not sent)"),
            "blank-model effort claimed sent: {text}"
        );
    }

    #[test]
    fn doctor_marks_default_provider() {
        // An empty provider name (factory default = http) rendered
        // as a blank `provider=` in doctor//model.
        assert_eq!(provider_display_for(""), "(default)");
        assert_eq!(provider_display_for("   "), "(default)");
        assert_eq!(provider_display_for("http"), "http");
        let mut cfg = Config::default();
        cfg.provider = String::new();
        let text = doctor(&cfg);
        assert!(text.contains("provider=(default)"), "doctor provider blank: {text}");
    }

    #[test]
    fn doctor_marks_missing_workspace() {
        // A workspace path that does not exist printed bare in
        // doctor, while the lessons line distinguishes missing /
        // outside-jail / unreadable states (cycle 271 pattern).
        let mut cfg = Config::default();
        cfg.workspace = std::path::PathBuf::from("/nonexistent-autobuild-ws-xyz");
        let text = doctor(&cfg);
        assert!(
            text.contains("workspace=/nonexistent-autobuild-ws-xyz (missing)"),
            "doctor workspace unmarked: {text}"
        );
        cfg.workspace = std::env::temp_dir();
        let text = doctor(&cfg);
        assert!(!text.contains("(missing)"), "existing workspace marked missing: {text}");
        // A regular file as workspace exists but is no directory:
        // every tool would then fail inside the jail obscurely.
        let file_ws = std::env::temp_dir().join(format!("ab-wsfile-{}", std::process::id()));
        std::fs::write(&file_ws, "not a dir").unwrap();
        cfg.workspace = file_ws.clone();
        let text = doctor(&cfg);
        assert!(
            text.contains("(not a directory)"),
            "file workspace unmarked: {text}"
        );
        assert!(!text.contains("(missing)"), "file workspace marked missing: {text}");
        let _ = std::fs::remove_file(&file_ws);
    }

    #[test]
    fn doctor_marks_whitespace_verify_and_lessons_off() {
        // Whitespace-only values are not commands/paths: they must
        // read "off" like empty ones, not blank-plus-annotation.
        let mut cfg = Config::default();
        cfg.verify_command = "   ".to_string();
        cfg.lessons_file = "  ".to_string();
        let text = doctor(&cfg);
        assert!(text.contains("verify=off"), "whitespace verify unmarked: {text}");
        assert!(text.contains("lessons=off"), "whitespace lessons unmarked: {text}");
    }

    #[test]
    fn config_file_note_boundary_and_unreadable_pins() {
        // Boundary pins (cycle 878): exactly 256KiB is within
        // the cap (None), one byte over truncates, an
        // unopenable regular file reports unreadable, and a
        // FIFO reports not-a-regular-file from metadata
        // alone (opening it would block).
        let dir = std::env::temp_dir().join(format!("ab-confignote2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let exact = dir.join("exact.cfg");
        std::fs::write(&exact, "a".repeat(256 * 1024)).unwrap();
        assert_eq!(config_file_note(&exact), None);
        let over = dir.join("over.cfg");
        std::fs::write(&over, "a".repeat(256 * 1024 + 1)).unwrap();
        assert_eq!(config_file_note(&over), Some("truncated at 256KiB"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = dir.join("locked.cfg");
            std::fs::write(&locked, "model=x\n").unwrap();
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
            assert_eq!(config_file_note(&locked), Some("unreadable"));
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();

            let fifo = dir.join("pipe.cfg");
            let st = std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .expect("mkfifo available");
            assert!(st.success());
            assert_eq!(config_file_note(&fifo), Some("not a regular file"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_file_note_classifies_probems() {
        // merge_file silently ignores missing/unreadable/non-regular/
        // invalid-UTF-8/oversized configs; doctor must surface which
        // state each config file is in instead of showing defaults
        // as if the file had applied. Absent files are normal (None).
        let dir = std::env::temp_dir().join(format!("ab-confignote-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = dir.join("absent.cfg");
        assert_eq!(config_file_note(&missing), None);
        let good = dir.join("good.cfg");
        std::fs::write(&good, "model=x\n").unwrap();
        assert_eq!(config_file_note(&good), None);
        let bad_utf8 = dir.join("bad.cfg");
        std::fs::write(&bad_utf8, b"model=\xff\xfe\n").unwrap();
        assert_eq!(config_file_note(&bad_utf8), Some("invalid UTF-8 (ignored)"));
        let subdir = dir.join("sub");
        std::fs::create_dir_all(&subdir).unwrap();
        assert_eq!(config_file_note(&subdir), Some("not a regular file"));
        let big = dir.join("big.cfg");
        std::fs::write(&big, "k=v\n".repeat(100_000)).unwrap();
        assert_eq!(config_file_note(&big), Some("truncated at 256KiB"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn endpoint_display_redacts_url_credentials() {
        // Doctor output is pasted into bug reports: a URL with
        // userinfo password or a credential query parameter
        // must not print verbatim (OWASP Logging Cheat Sheet:
        // strip URL userinfo and redact sensitive query values
        // before anything is exported/logged).
        let shown = endpoint_display_for("https://user:secretpw@example.invalid/v1", true);
        assert_eq!(shown, "https://user:***@example.invalid/v1");
        let shown = endpoint_display_for("http://user:secretpw@example.invalid/v1", true);
        assert_eq!(shown, "http://user:***@example.invalid/v1 (plaintext)");
        let shown = endpoint_display_for(
            "https://example.invalid/v1?api_key=abc123&x=1&token=zzz",
            true,
        );
        assert!(!shown.contains("abc123") && !shown.contains("zzz"), "{shown}");
        assert!(shown.contains("api_key=***"), "{shown}");
        assert!(shown.contains("x=1"), "{shown}");
        // Username-only userinfo carries no password: unchanged.
        assert_eq!(
            endpoint_display_for("https://user@example.invalid/v1", true),
            "https://user@example.invalid/v1"
        );
    }

    #[test]
    fn doctor_marks_unknown_provider() {
        // Doctor printed provider verbatim: a typo'd provider
        // (factory ErrorProvider since cycle 97) looked like a
        // working configuration until the first chat failed.
        // The transparency surface must mark it, using the same
        // normalization the factory applies (case/whitespace
        // variants of http/mock stay unmarked).
        let mut cfg = Config::default();
        cfg.provider = "htpt".to_string();
        let line = doctor(&cfg);
        assert!(
            line.contains("provider=htpt (unknown: expected http or mock)"),
            "unknown provider unmarked: {line}"
        );
        for known in ["http", "HTTP", " Mock ", "mock"] {
            cfg.provider = known.to_string();
            let line = doctor(&cfg);
            assert!(
                !line.contains("unknown: expected"),
                "known provider {known:?} falsely marked: {line}"
            );
        }
    }
    #[test]
    fn parse_approval_answer_table() {
        use crate::agent::ApprovalAnswer;
        assert_eq!(parse_approval_answer("y"), ApprovalAnswer::Once);
        assert_eq!(parse_approval_answer(" YES "), ApprovalAnswer::Once);
        assert_eq!(parse_approval_answer(""), ApprovalAnswer::Once);
        assert_eq!(parse_approval_answer("a"), ApprovalAnswer::Always);
        assert_eq!(parse_approval_answer("Always"), ApprovalAnswer::Always);
        assert_eq!(parse_approval_answer("n"), ApprovalAnswer::Never);
        assert_eq!(parse_approval_answer("no way"), ApprovalAnswer::Never);
    }

    #[test]
    fn doctor_shows_permission_policy_when_set() {
        let mut cfg = Config::default();
        assert!(!doctor(&cfg).contains("policy="), "empty policy must render nothing");
        cfg.deny_tools = vec!["run_shell".into()];
        cfg.allow_shell_prefixes = vec!["cargo test".into()];
        let line = doctor(&cfg);
        assert!(line.contains("policy=deny:run_shell"), "{line}");
        assert!(line.contains("shellpfx:cargo test"), "{line}");
        assert!(!line.contains(" mcp="), "no MCP segment without servers: {line}");
        cfg.mcp_servers = vec![crate::config::McpServerSpec {
            name: "docs".into(),
            argv: vec!["python3".into(), "srv.py".into()],
        }];
        let line = doctor(&cfg);
        assert!(line.contains("mcp=docs (1 server(s), operator-configured)"), "{line}");
        assert!(!line.contains("sandbox:1"), "no sandbox segment when off: {line}");
        cfg.sandbox_shell = true;
        let line = doctor(&cfg);
        assert!(line.contains("sandbox:1"), "{line}");
    }

    #[test]
    fn repl_named_sessions_switch_list_and_persist() {
        let base = std::env::temp_dir().join(format!("ab-replnamed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let sdir = base.join(".autobuild").join("sessions");
        std::fs::create_dir_all(&sdir).unwrap();
        std::fs::write(
            sdir.join("work.jsonl"),
            "{\"role\":\"user\",\"content\":\"work q1\"}\n{\"role\":\"assistant\",\"content\":\"work a1\"}\n",
        )
        .unwrap();
        let mut cfg = Config::default();
        cfg.workspace = base.clone();
        cfg.provider = "mock".to_string();
        let mut cursor = std::io::Cursor::new(
            b"/sessions\n/session work\nhello named\n/sessions\n/session\n/session bad/name\n/session a b\n/exit\n".to_vec(),
        );
        let mut out: Vec<u8> = Vec::new();
        run_session_io_inner(&mut cursor, &mut out, &cfg, false, false, None);
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("sessions (current: session):") || text.contains("work (2 entr(ies))"), "{text}");
        assert!(text.contains("work (2 entr(ies))"), "{text}");
        assert!(
            text.contains("Switched to session 'work' (resumed 1 previous turn(s) from disk)."),
            "{text}"
        );
        assert!(text.contains("* work (4 entr(ies))"), "{text}");
        assert!(text.contains("session: usage: /session <name>"), "{text}");
        assert!(text.contains("invalid session name 'bad/name'"), "{text}");
        assert!(text.contains("hello named"), "{text}");
        assert!(!sdir.join("session.jsonl").exists(), "default store must not be created");
        assert_eq!(
            std::fs::read_to_string(sdir.join("work.jsonl")).unwrap().lines().count(),
            4
        );
        // Starting directly on a named session resumes and exports it.
        let mut cursor = std::io::Cursor::new(b"/traces\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io_inner(&mut cursor, &mut out, &cfg, false, false, Some("work"));
        let text = String::from_utf8_lossy(&out).into_owned();
        assert!(text.contains("session 'work': 4 entr(ies) on disk"), "{text}");
        assert!(text.contains("resumed 2 previous turn(s) from disk"), "{text}");
        assert!(text.contains("hello named"), "{text}");
        // Invalid names are refused by the API path too, never panic.
        let mut cursor = std::io::Cursor::new(b"".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io_inner(&mut cursor, &mut out, &cfg, false, false, Some("../escape"));
        assert!(String::from_utf8_lossy(&out).contains("invalid session name"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn turn_result_json_escapes_and_carries_status() {
        let result = crate::agent::TurnResult {
            plan: vec!["step \"one\"".to_string(), "line\ntwo".to_string()],
            summary: "Read failed: \"missing\"\nsecond line".to_string(),
            tool_output: Some("out\t\\tab".to_string()),
            preview: Some("+ok".to_string()),
            elapsed_ms: 42,
            tool_calls: 3,
            provider_name: "mock".to_string(),
            prompt_tokens: 10,
            completion_tokens: 5,
            cached_tokens: 1,
            reasoning_tokens: 2,
            reasoning_dropped: true,
            cost_usd: 0.123456,
        };
        let line = turn_result_json("say \"hi\"\nnow", &result, 2);
        assert!(!line.contains('\n'), "JSON must stay one line: {line}");
        assert!(line.starts_with('{') && line.ends_with('}'), "{line}");
        assert!(line.contains("\"status\":\"error\""), "{line}");
        assert!(line.contains("\"exit_code\":1"), "{line}");
        assert!(line.contains("\"prompt\":\"say \\\"hi\\\"\\nnow\""), "{line}");
        assert!(line.contains("\"summary\":\"Read failed: \\\"missing\\\"\\nsecond line\""), "{line}");
        assert!(line.contains("\"plan\":[\"step \\\"one\\\"\",\"line\\ntwo\"]"), "{line}");
        assert!(line.contains("\"tool_output\":\"out\\t\\\\tab\""), "{line}");
        assert!(line.contains("\"preview\":\"+ok\""), "{line}");
        assert!(line.contains("\"tool_calls\":3"), "{line}");
        assert!(line.contains("\"elapsed_ms\":42"), "{line}");
        assert!(line.contains("\"reasoning_dropped\":true"), "{line}");
        assert!(line.contains("\"cost_usd\":0.123456"), "{line}");
        assert!(line.contains("\"undo_depth\":2"), "{line}");
        // Huge-but-finite cost stays a valid JSON number; None is null.
        let mut big = result;
        big.cost_usd = 1e308;
        big.tool_output = None;
        big.preview = None;
        big.summary = "Provider (mock / m): done".to_string();
        let line = turn_result_json("p", &big, 0);
        assert!(line.contains("\"status\":\"ok\""), "{line}");
        assert!(line.contains("\"exit_code\":0"), "{line}");
        assert!(line.contains("\"tool_output\":null"), "{line}");
        assert!(line.contains("\"preview\":null"), "{line}");
        assert!(line.contains("\"cost_usd\":1e308"), "{line}");
    }

    #[test]
    fn streamed_summary_tail_keeps_disclosures_only() {
        assert_eq!(
            streamed_summary_tail("Provider (http / m): hi"),
            Some("")
        );
        assert_eq!(
            streamed_summary_tail(
                "Provider (http / m): hi\nVerified: `cargo test` passed.\nPlan incomplete: 1 pending item(s) not checked off."
            ),
            Some("\nVerified: `cargo test` passed.\nPlan incomplete: 1 pending item(s) not checked off.")
        );
        assert_eq!(
            streamed_summary_tail("Local provider (mock / m): answer\n[provider stopped: length — answer may be truncated]"),
            Some("\n[provider stopped: length — answer may be truncated]")
        );
        assert_eq!(streamed_summary_tail("Cancelled by user after 1 tool call(s); work may be incomplete."), None);
        assert_eq!(streamed_summary_tail("Provider error (http / m): boom"), None);
        assert_eq!(streamed_summary_tail("Edited a.txt (1 replacement(s))."), None);
        assert_eq!(
            streamed_summary_tail("Local provider (mock / m): Provider returned an empty final answer."),
            None
        );
    }

    #[test]
    fn render_streamed_body_hides_only_streamed_answer() {
        let result = crate::agent::TurnResult {
            plan: vec!["step one".to_string()],
            summary: "Provider (http / m): ANSWER_BODY\nVerified: `cargo test` passed.".to_string(),
            tool_output: None,
            preview: None,
            elapsed_ms: 5,
            tool_calls: 1,
            provider_name: "http".to_string(),
            prompt_tokens: 1,
            completion_tokens: 1,
            cached_tokens: 0,
            reasoning_tokens: 0,
            reasoning_dropped: false,
            cost_usd: 0.0,
        };
        let mut streamed: Vec<u8> = Vec::new();
        render_turn_body_to(&mut streamed, &result, true, false).unwrap();
        let streamed = String::from_utf8(streamed).unwrap();
        assert!(!streamed.contains("ANSWER_BODY"), "duplicate answer: {streamed}");
        assert!(streamed.contains("Verified: `cargo test` passed."), "{streamed}");
        assert!(streamed.contains("step one"), "{streamed}");
        assert!(streamed.contains("perf 5ms"), "{streamed}");
        let mut full: Vec<u8> = Vec::new();
        render_turn_body_to(&mut full, &result, false, false).unwrap();
        // /quiet: plan/preview/tool chatter hidden, answer kept.
        let mut quiet: Vec<u8> = Vec::new();
        render_turn_body_to(&mut quiet, &result, false, true).unwrap();
        let quiet = String::from_utf8(quiet).unwrap();
        assert!(!quiet.contains("step one"), "quiet leaked plan: {quiet}");
        assert!(quiet.contains("ANSWER_BODY"), "quiet hid answer: {quiet}");
        assert!(quiet.contains("perf 5ms"), "quiet hid perf: {quiet}");
        let full = String::from_utf8(full).unwrap();
        assert!(full.contains("ANSWER_BODY"), "{full}");
        assert!(full.contains("Verified: `cargo test` passed."), "{full}");
    }

    #[test]
    fn repl_streams_mock_answer_once_without_terminal_escapes() {
        let dir = std::env::temp_dir().join(format!("ab-replstream-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        cfg.provider = "mock".to_string();
        cfg.model = "test-model".to_string();
        let mut cursor = std::io::Cursor::new(b"hello \x1b[2J stream\n/exit\n".to_vec());
        let mut out: Vec<u8> = Vec::new();
        run_session_io(&mut cursor, &mut out, &cfg, false);
        assert!(!out.contains(&0x1b), "raw ESC reached terminal: {:?}", String::from_utf8_lossy(&out));
        let text = String::from_utf8_lossy(&out).into_owned();
        assert_eq!(text.matches("Draft plan").count(), 1, "answer duplicated or lost: {text}");
        assert!(!text.contains("Local provider (mock"), "streamed summary head leaked: {text}");
        let prompt_at = text.find("› hello").expect("prompt line missing");
        let answer_at = text.find("Draft plan").expect("answer missing");
        assert!(prompt_at < answer_at, "prompt must render before streamed deltas: {text}");
        assert!(text.contains("perf "), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn sigint_handler_sets_cancel_token() {
        sigint::reset();
        let tok = sigint::token();
        assert!(!tok.is_cancelled());
        sigint::simulate();
        assert!(tok.is_cancelled());
        sigint::reset();
        assert!(!tok.is_cancelled());
    }

}

pub fn help_text() -> &'static str {
    "Commands:\n  \
     /help    this text\n  \
     /model   show provider + model + endpoint\n  \
     /tools   show agent tool syntax\n  \
     /doctor  workspace + config health\n  \
     /traces  export session transcript as JSONL\n  \
     /sessions  list saved session transcripts\n  \
     /session <name>  switch to a named session transcript\n  \
     /undo    restore files changed by the last turn (/undo N for N turns)\n  \
     /usage   session token/cost totals\n  \
     /theme   show Automata brand palette\n  \
     /clear   remove this conversation from memory and disk\n  \
     /deep <question> [--effort quick|standard|deep] [--out <dir>]  deep research: plan, search, fetch, cited report under research/<slug>/\n  \
     /swarm <task> [--workers N] [--effort quick|standard|deep] [--mode report|trial] [--resume .autobuild/swarm/<id>]  parallel worker swarm; artifacts under .autobuild/swarm/<run>/\n  \
     /full    reprint the last full response (labeled, for scroll/search)\n  \
     /copy    copy the last full response to the clipboard (OSC 52)\n  \
     /find <text>  search this session's transcript\n  \
     /quiet   toggle focus mode: hide live tool chatter, keep final answers\n  \
     /open    write the last response to .autobuild/last-response.md (and open $EDITOR when interactive)\n  \
     /exit    quit (aliases /quit, /q)\n\
     Try:  list files  ·  read README.md  ·  grep autobuild\n      \
     write notes.txt: hello --yes  ·  edit notes.txt: hello => hi --yes  ·  append notes.txt: more --yes"
}
