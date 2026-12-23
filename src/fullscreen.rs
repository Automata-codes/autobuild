//! Codex-style full-screen terminal UI (`autobuild --fullscreen`).
//!
//! Implements the layout/interaction recon in `docs/CODEX_CLONE_SPEC.md`:
//! session header with an original braille dot mark, transcript cells
//! (tinted user prompt, tool cells with real diff stats/previews,
//! assistant bullets, evidence, `Worked for … • HH:MM` dividers), live
//! `Working (0s • esc to interrupt)` status, two-rule composer, slash
//! palette, `?` shortcuts overlay, `/status` pager, approval overlay,
//! folder-access trust gate and OSC title/state.
//!
//! Every shown value comes from Autobuild's real runtime: the typed
//! event stream, session store, config, undo journal and repo map.
//! Rendering is pure ([`render_frame`]) and testable without a TTY;
//! the runtime below is unix raw-mode via libc termios (stdlib+libc).
//! The legacy `--tui` framed mode is untouched.

use crate::config::Config;
use crate::progress_ui::{PlanStep, StepState};
use crate::timeline::{FileEdit, ToolActivity};
use crate::tui;
use std::io::Write;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

// 256-color palette sampled from Codex 0.179.0 captures (reference only).
const ACCENT: u8 = 75;
const RULE_FG: u8 = 244;
const MODEL_FG: u8 = 223;
const PATH_FG: u8 = 151;
const OK_FG: u8 = 114;
const ERR_FG: u8 = 203;
const WARN_FG: u8 = 179;
const DIM_FG: u8 = 245;
const MARK_FG: u8 = 240;
const PROMPT_BG: u8 = 238;
const DIFF_ADD_BG: (u8, u8, u8) = (33, 58, 43);
const DIFF_DEL_BG: (u8, u8, u8) = (74, 34, 29);

/// Slash commands backed by real actions in this runtime.
pub const COMMANDS: &[(&str, &str)] = &[
    ("/model", "show the model, provider and reasoning state"),
    ("/config", "show current session configuration"),
    ("/permissions", "show approval and shell policy"),
    ("/status", "show current session configuration and usage"),
    ("/plan", "toggle plan-first prompting for new tasks"),
    ("/goal", "set or view the session goal"),
    ("/init", "generate .autobuild/repo-map.md"),
    ("/compact", "show context/session storage state"),
    ("/resume", "reload recent turns from the session store"),
    ("/new", "start a fresh conversation"),
    ("/clear", "clear conversation memory and stored turns"),
    ("/undo", "revert the last turn's journaled file edits"),
    ("/diff", "show the workspace git diff"),
    ("/usage", "show session token and cost totals"),
    ("/doctor", "run the configuration doctor"),
    ("/tools", "list registered tools"),
    ("/traces", "export bounded session store lines"),
    ("/keymap", "show keyboard shortcuts"),
    ("/theme", "show the terminal palette"),
    ("/deep", "deep research a task (/deep <task>)"),
    ("/swarm", "spawn worker agents (/swarm <task>)"),
    ("/exit", "quit the full-screen session"),
];

// ---------------------------------------------------------------------------
// Styled spans and pure text layout
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub fg: Option<u8>,
    pub bg: Option<u8>,
    pub rgb_bg: Option<(u8, u8, u8)>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub reverse: bool,
    pub underline: bool,
}

impl Style {
    pub const fn plain() -> Self {
        Style {
            fg: None,
            bg: None,
            rgb_bg: None,
            bold: false,
            dim: false,
            italic: false,
            reverse: false,
            underline: false,
        }
    }
    pub const fn fg(n: u8) -> Self {
        Style {
            fg: Some(n),
            ..Style::plain()
        }
    }
    pub const fn bg(n: u8) -> Self {
        Style {
            bg: Some(n),
            ..Style::plain()
        }
    }
    pub const fn rgb_bg(r: u8, g: u8, b: u8) -> Self {
        Style {
            rgb_bg: Some((r, g, b)),
            ..Style::plain()
        }
    }
    pub const fn with_fg(self, n: u8) -> Self {
        Style { fg: Some(n), ..self }
    }
    pub const fn bold(self) -> Self {
        Style { bold: true, ..self }
    }
    pub const fn dim(self) -> Self {
        Style { dim: true, ..self }
    }
    pub const fn italic(self) -> Self {
        Style { italic: true, ..self }
    }
    pub const fn reverse(self) -> Self {
        Style { reverse: true, ..self }
    }
    pub const fn underline(self) -> Self {
        Style { underline: true, ..self }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

impl Span {
    pub fn new(text: impl Into<String>, style: Style) -> Self {
        Span {
            text: text.into(),
            style,
        }
    }
}

type UiLine = Vec<Span>;

fn push_span(line: &mut UiLine, text: impl Into<String>, style: Style) {
    let text = sanitize_inline(&text.into());
    if !text.is_empty() {
        line.push(Span::new(text, style));
    }
}

fn sanitize_inline(s: &str) -> String {
    s.chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect()
}

/// Sanitize multi-line text: controls stripped, tabs expanded, newlines
/// preserved so cells can wrap paragraphs honestly.
fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\t' => ' ',
            '\n' => '\n',
            '\r' => '\n',
            c if c.is_control() => '\u{fffd}',
            c => c,
        })
        .collect()
}

fn cell_width(c: char) -> usize {
    let cp = c as u32;
    if cp == 0 {
        0
    } else if (0x0300..=0x036f).contains(&cp)
        || (0x200b..=0x200d).contains(&cp)
        || (0xfe00..=0xfe0f).contains(&cp)
    {
        0
    } else if (0x1100..=0x115f).contains(&cp)
        || (0x2e80..=0x9fff).contains(&cp)
        || (0xa960..=0xa97f).contains(&cp)
        || (0xac00..=0xd7a3).contains(&cp)
        || (0xf900..=0xfaff).contains(&cp)
        || (0xfe10..=0xfe19).contains(&cp)
        || (0xfe30..=0xfe6f).contains(&cp)
        || (0xff00..=0xff60).contains(&cp)
        || (0xffe0..=0xffe6).contains(&cp)
        || (0x1f300..=0x1faff).contains(&cp)
        || (0x20000..=0x3fffd).contains(&cp)
    {
        2
    } else {
        1
    }
}

fn text_width(s: &str) -> usize {
    s.chars().map(cell_width).sum()
}

/// Word-wrap preserving explicit line breaks and clipping grapheme
/// clusters by display cells (CJK = 2). Never panics.
fn wrap_text(s: &str, max: usize) -> Vec<String> {
    let max = max.max(1);
    let clean = sanitize(s);
    let mut out: Vec<String> = Vec::new();
    for para in clean.split('\n') {
        if para.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut line = String::new();
        let mut line_w = 0usize;
        let mut break_at: Option<(usize, usize)> = None;
        for ch in para.chars() {
            let cw = cell_width(ch);
            if line_w + cw > max && !line.is_empty() {
                if let Some((cut, _before)) = break_at.take() {
                    let head = line[..cut].trim_end().to_string();
                    let tail = line[cut..].trim_start().to_string();
                    if !head.is_empty() {
                        out.push(head);
                    }
                    line = tail;
                    line_w = text_width(&line);
                } else {
                    out.push(std::mem::take(&mut line));
                    line_w = 0;
                }
            }
            if ch == ' ' {
                if !line.is_empty() {
                    break_at = Some((line.len() + 1, line_w));
                }
                line.push(ch);
                line_w += cw;
            } else {
                line.push(ch);
                line_w += cw;
            }
        }
        out.push(line.trim_end().to_string());
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn sgr(style: &Style) -> String {
    let mut codes: Vec<String> = vec!["0".to_string()];
    if style.bold {
        codes.push("1".into());
    }
    if style.dim {
        codes.push("2".into());
    }
    if style.italic {
        codes.push("3".into());
    }
    if style.underline {
        codes.push("4".into());
    }
    if style.reverse {
        codes.push("7".into());
    }
    if let Some(fg) = style.fg {
        codes.push(format!("38;5;{fg}"));
    }
    if let Some(bg) = style.bg {
        codes.push(format!("48;5;{bg}"));
    }
    if let Some((r, g, b)) = style.rgb_bg {
        codes.push(format!("48;2;{r};{g};{b}"));
    }
    format!("\x1b[{}m", codes.join(";"))
}

fn pad_to(line: &mut UiLine, width: usize, style: Style) {
    let used: usize = line
        .iter()
        .map(|s| text_width(&sanitize_inline(&s.text)))
        .sum();
    if used < width {
        line.push(Span::new(" ".repeat(width - used), style));
    }
}

/// Encode one styled line to exactly `width` display cells. In plain
/// mode (NO_COLOR / TERM=dumb) no SGR bytes are emitted at all.
fn encode_line(line: &UiLine, width: usize, color: bool) -> String {
    let width = width.max(1);
    let mut out = String::new();
    let mut col = 0usize;
    for span in line {
        let text = sanitize_inline(&span.text);
        let mut chunk = String::new();
        let mut chunk_w = 0usize;
        for ch in text.chars() {
            let w = cell_width(ch);
            if col + w > width {
                break;
            }
            chunk.push(ch);
            col += w;
            chunk_w += w;
        }
        if chunk.is_empty() {
            continue;
        }
        let _ = chunk_w;
        if color {
            out.push_str(&sgr(&span.style));
            out.push_str(&chunk);
        } else {
            out.push_str(&chunk);
        }
    }
    if color && !out.is_empty() {
        out.push_str("\x1b[0m");
    }
    if col < width {
        out.push_str(&" ".repeat(width - col));
    }
    out
}

// ---------------------------------------------------------------------------
// Formatting helpers
// ---------------------------------------------------------------------------

pub fn fmt_worked(ms: u64) -> String {
    if ms < 60_000 {
        let rem = ms % 1000;
        if rem == 0 {
            format!("Worked for {}s", ms / 1000)
        } else {
            format!("Worked for {:.1}s", ms as f64 / 1000.0)
        }
    } else if ms < 3_600_000 {
        let m = ms / 60_000;
        let s = (ms % 60_000) / 1000;
        format!("Worked for {m}m {s}s")
    } else {
        let h = ms / 3_600_000;
        let m = (ms % 3_600_000) / 60_000;
        format!("Worked for {h}h {m}m")
    }
}

pub fn fmt_elapsed_short(ms: u64) -> String {
    format!("{}s", ms / 1000)
}

/// Local `HH:MM` for a unix-epoch millisecond timestamp.
pub fn fmt_hhmm(epoch_ms: u128) -> String {
    let secs = (epoch_ms / 1000) as i64;
    #[cfg(unix)]
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let t = secs as libc::time_t;
        if !libc::localtime_r(&t, &mut tm).is_null() {
            return format!("{:02}:{:02}", tm.tm_hour, tm.tm_min);
        }
    }
    let mins = ((secs % 86_400) / 60).rem_euclid(1440);
    format!("{:02}:{:02}", mins / 60, mins % 60)
}

pub fn now_epoch_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Home-relative path display (`~`, `~/…`).
pub fn display_cwd(path: &std::path::Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(home) = crate::config::home_dir() {
        if let Ok(rel) = path.strip_prefix(&home) {
            if rel.as_os_str().is_empty() {
                return "~".to_string();
            }
            return format!("~/{}", rel.to_string_lossy());
        }
    }
    raw.to_string()
}

fn redact_url(raw: &str) -> String {
    if let Some(scheme_end) = raw.find("://") {
        let rest = &raw[scheme_end + 3..];
        if let Some(at) = rest.find('@') {
            let host_part = &rest[at + 1..];
            return format!("{}://{}", &raw[..scheme_end], host_part);
        }
    }
    raw.to_string()
}

fn eprint_hint(s: &str, limit: usize) -> String {
    let clean = sanitize_inline(s);
    if clean.chars().count() <= limit {
        clean
    } else {
        let kept: String = clean.chars().take(limit.saturating_sub(1)).collect();
        format!("{kept}…")
    }
}

pub fn trust_marker_path(workspace: &std::path::Path) -> std::path::PathBuf {
    workspace.join(".autobuild").join("trust.json")
}

pub fn trust_marker_present(workspace: &std::path::Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(trust_marker_path(workspace)) else {
        return false;
    };
    meta.file_type().is_file() && meta.len() > 0
}

fn autobuild_dir_symlink(workspace: &std::path::Path) -> bool {
    workspace
        .join(".autobuild")
        .symlink_metadata()
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// Persist the folder-access trust marker for this workspace.
pub fn write_trust_marker(workspace: &std::path::Path) -> Result<(), String> {
    if autobuild_dir_symlink(workspace) {
        return Err(".autobuild is a symlink; refusing to write trust marker".to_string());
    }
    let dir = workspace.join(".autobuild");
    std::fs::create_dir_all(&dir).map_err(|e| format!("mkdir failed: {e}"))?;
    let path = trust_marker_path(workspace);
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        if !meta.file_type().is_file() {
            return Err("trust marker path is not a regular file".to_string());
        }
    }
    let mut obj = crate::json::Json::object();
    obj.insert("trusted", crate::json::Json::bool(true));
    obj.insert("scope", crate::json::Json::str("folder-access"));
    obj.insert("version", crate::json::Json::num(1));
    obj.insert(
        "workspace",
        crate::json::Json::str(workspace.to_string_lossy().to_string()),
    );
    obj.insert("timestamp_ms", crate::json::Json::num(now_epoch_ms()));
    std::fs::write(&path, format!("{}\n", obj.to_string_compact()))
        .map_err(|e| format!("write failed: {e}"))
}

// ---------------------------------------------------------------------------
// Frame state model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Overlay {
    #[default]
    None,
    Shortcuts,
    Status {
        title: String,
        lines: Vec<String>,
        scroll: usize,
    },
    Approval {
        summary: String,
        selected: usize,
    },
    Trust {
        selected: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranscriptItem {
    User(String),
    Assistant { text: String, error: bool, cancelled: bool },
    Tool(ToolActivity),
    Verify { label: String },
    Divider { elapsed_ms: u64, timestamp_ms: u128 },
}

/// Everything the full-screen frame renders this instant.
#[derive(Debug, Clone)]
pub struct FrameState {
    pub version: String,
    pub provider: String,
    pub model: String,
    pub cwd: String,
    pub shell_allowed: bool,
    pub transcript: Vec<TranscriptItem>,
    pub running: bool,
    pub elapsed_ms: u64,
    pub live_tool: Option<String>,
    pub plan: Vec<PlanStep>,
    pub composer: String,
    pub notice: Option<String>,
    pub overlay: Overlay,
    pub scroll_back: usize,
    pub palette_sel: usize,
    pub palette_dismissed: bool,
    pub tick: usize,
    pub goal: Option<String>,
    pub plan_mode: bool,
    pub reasoning_dropped: bool,
    pub verify_command: String,
    pub auto_approve: bool,
    pub endpoint: String,
}

impl Default for FrameState {
    fn default() -> Self {
        FrameState {
            version: VERSION.to_string(),
            provider: "mock".to_string(),
            model: "mock".to_string(),
            cwd: "~".to_string(),
            shell_allowed: false,
            transcript: Vec::new(),
            running: false,
            elapsed_ms: 0,
            live_tool: None,
            plan: Vec::new(),
            composer: String::new(),
            notice: None,
            overlay: Overlay::None,
            scroll_back: 0,
            palette_sel: 0,
            palette_dismissed: false,
            tick: 0,
            goal: None,
            plan_mode: false,
            reasoning_dropped: false,
            verify_command: String::new(),
            auto_approve: false,
            endpoint: String::new(),
        }
    }
}

impl FrameState {
    pub fn from_config(cfg: &Config) -> Self {
        FrameState {
            version: VERSION.to_string(),
            provider: cfg.provider.clone(),
            model: cfg.model.clone(),
            cwd: display_cwd(&cfg.workspace),
            shell_allowed: cfg.allow_shell,
            verify_command: cfg.verify_command.clone(),
            auto_approve: cfg.auto_approve,
            endpoint: redact_url(&cfg.endpoint),
            ..Default::default()
        }
    }
}

/// Strip the provider wrapper from a model-turn summary and separate
/// verified-evidence lines (rendered by the evidence cell only).
pub fn split_summary(summary: &str, has_evidence: bool) -> (String, bool, bool) {
    let mut error = summary.starts_with("Provider error");
    let cancelled = summary.starts_with("Cancelled:");
    if summary.starts_with("Stopped:") || summary.starts_with("Verify failed") || summary.starts_with("Command failed") {
        error = true;
    }
    let mut body = summary.to_string();
    if let Some(rest) = body.strip_prefix("Provider (") {
        if let Some(pos) = rest.find("): ") {
            body = rest[pos + 3..].to_string();
        }
    } else if let Some(rest) = body.strip_prefix("Local provider (") {
        if let Some(pos) = rest.find("): ") {
            body = rest[pos + 3..].to_string();
        }
    }
    // Strip trailing `Verified: ... passed.` only when the recorded
    // evidence cell will show it; never silently drop a failure line.
    if has_evidence {
        let kept: Vec<&str> = body
            .lines()
            .filter(|l| {
                let t = l.trim();
                if let Some(rest) = t.strip_prefix("Verified:") {
                    !rest.to_ascii_lowercase().contains("pass")
                } else {
                    true
                }
            })
            .collect();
        body = kept.join("\n");
    }
    let body = body.trim().to_string();
    (body, error, cancelled)
}

// ---------------------------------------------------------------------------
// Transcript cell builders (pure)
// ---------------------------------------------------------------------------

fn wrapped_prefixed(
    out: &mut Vec<UiLine>,
    text: &str,
    width: usize,
    first_prefix: &[(String, Style)],
    cont_prefix: &[(String, Style)],
    body_style: Style,
    fill: Option<Style>,
) {
    let first_w: usize = first_prefix
        .iter()
        .map(|(s, _)| text_width(&sanitize_inline(s)))
        .sum();
    let cont_w: usize = cont_prefix
        .iter()
        .map(|(s, _)| text_width(&sanitize_inline(s)))
        .sum();
    let len = text_width(text).max(first_w).max(cont_w).max(width);
    let _ = len;
    let first_budget = width.saturating_sub(first_w).max(4);
    let cont_budget = width.saturating_sub(cont_w).max(4);
    let _ = cont_budget;
    let wrapped = wrap_text(text, first_budget.max(cont_budget));
    let mut first = true;
    for seg in wrapped {
        let mut line: UiLine = Vec::new();
        let prefix = if first { first_prefix } else { cont_prefix };
        for (p, st) in prefix {
            line.push(Span::new(sanitize_inline(p), *st));
        }
        if !seg.is_empty() {
            line.push(Span::new(sanitize_inline(&seg), body_style));
        }
        if let Some(fill_style) = fill {
            pad_to(&mut line, width, fill_style);
        }
        out.push(line);
        first = false;
    }
}

fn build_header(state: &FrameState, width: usize, out: &mut Vec<UiLine>) {
    let row0: UiLine = vec![
        Span::new("  ", Style::plain()),
        Span::new(">_", Style::fg(ACCENT).bold()),
        Span::new(" Autobuild ", Style::plain().bold()),
        Span::new(format!("(v{})", state.version), Style::fg(DIM_FG).dim()),
    ];
    let row1: UiLine = vec![
        Span::new("     ", Style::plain()),
        Span::new(state.cwd.clone(), Style::fg(PATH_FG).dim()),
    ];
    let mark = ["⢀⣤⣤⣤⣤⣤⡀", "⠘⠛⠛⠛⠛⠛⠃"];
    if width >= 72 {
        for (idx, base) in [row0, row1].into_iter().enumerate() {
            let mut line = base;
            let used: usize = line.iter().map(|s| text_width(&s.text)).sum();
            let mark_w = text_width(mark[idx]);
            if used + mark_w + 2 <= width {
                let gap = width - used - mark_w - 2;
                line.push(Span::new(" ".repeat(gap), Style::plain()));
                line.push(Span::new(mark[idx], Style::fg(MARK_FG).dim()));
                line.push(Span::new("  ", Style::plain()));
            }
            out.push(line);
        }
    } else {
        out.push(row0);
        out.push(row1);
    }
    out.push(Vec::new());
}

fn build_user_cell(prompt: &str, width: usize, out: &mut Vec<UiLine>) {
    let prefix_bg = Style::bg(PROMPT_BG);
    let marker = Style::bg(PROMPT_BG).with_fg(ACCENT).bold();
    let fill = Style::bg(PROMPT_BG);
    let body = prefix_bg;
    wrapped_prefixed(
        out,
        prompt,
        width,
        &[
            ("  ".to_string(), prefix_bg),
            ("› ".to_string(), marker),
        ],
        &[("  ".to_string(), prefix_bg), ("  ".to_string(), prefix_bg)],
        body,
        Some(fill),
    );
    out.push(Vec::new());
}

fn build_assistant_cell(text: &str, error: bool, cancelled: bool, width: usize, out: &mut Vec<UiLine>) {
    let marker_style = if error {
        Style::fg(ERR_FG).bold()
    } else if cancelled {
        Style::fg(WARN_FG).bold()
    } else {
        Style::fg(ACCENT).bold()
    };
    let body_style = if error {
        Style::fg(ERR_FG)
    } else if cancelled {
        Style::fg(WARN_FG)
    } else {
        Style::plain()
    };
    for (i, line_text) in text.split('\n').enumerate() {
        let _ = i;
        // Each paragraph is wrapped independently so blank lines survive.
        let prefix: Vec<(String, Style)> = vec![
            ("  ".to_string(), Style::plain()),
            (if error || cancelled { "✘ ".to_string() } else { "• ".to_string() }, marker_style),
        ];
        let cont: Vec<(String, Style)> = vec![("    ".to_string(), Style::plain())];
        wrapped_prefixed(out, line_text, width, &prefix, &cont, body_style, None);
    }
    out.push(Vec::new());
}

fn style_for_diff_line(kind: char) -> Style {
    match kind {
        '+' => Style {
            fg: Some(OK_FG),
            rgb_bg: Some(DIFF_ADD_BG),
            ..Style::plain()
        },
        '-' => Style {
            fg: Some(ERR_FG),
            rgb_bg: Some(DIFF_DEL_BG),
            ..Style::plain()
        },
        _ => Style::fg(DIM_FG).dim(),
    }
}

fn format_edit_stat(e: &FileEdit) -> String {
    let mut s = format!("{} (+{} -{})", e.path, e.adds, e.dels);
    if e.created {
        s.push_str(" created");
    }
    if e.deleted {
        s.push_str(" deleted");
    }
    s
}

fn build_tool_cell(activity: &ToolActivity, width: usize, out: &mut Vec<UiLine>) {
    let failed = activity.outcome == "error";
    let marker_style = if failed {
        Style::fg(ERR_FG).bold()
    } else {
        Style::fg(ACCENT).bold()
    };
    let title_style = if failed {
        Style::fg(ERR_FG)
    } else {
        Style::plain()
    };
    let title = if !activity.edits.is_empty() {
        crate::timeline::tool_edit_title(&activity.tool, &activity.edits)
    } else {
        crate::timeline::tool_action_label(&activity.tool, &activity.brief)
    };
    let marker = if failed { "✘ " } else { "• " };
    let text = if title.trim().is_empty() {
        activity.tool.clone()
    } else {
        title
    };
    let prefix: Vec<(String, Style)> = vec![
        ("  ".to_string(), Style::plain()),
        (marker.to_string(), marker_style),
    ];
    let cont: Vec<(String, Style)> = vec![("    ".to_string(), Style::plain())];
    wrapped_prefixed(out, &text, width, &prefix, &cont, title_style, None);

    let detail_style = Style::fg(DIM_FG).dim();
    if !activity.edits.is_empty() {
        if activity.edits.len() > 1 {
            for e in &activity.edits {
                let line = format!("  └ {}", eprint_hint(&format_edit_stat(e), width.saturating_sub(6)));
                let mut l: UiLine = Vec::new();
                push_span(&mut l, line, detail_style);
                out.push(l);
            }
        } else if let Some(e) = activity.edits.first() {
            // Show per-file stat once, then its bounded diff.
            let mut l: UiLine = Vec::new();
            push_span(
                &mut l,
                format!("  └ {}", eprint_hint(&format_edit_stat(e), width.saturating_sub(6))),
                detail_style,
            );
            out.push(l);
            for d in &e.diff {
                let style = style_for_diff_line(d.kind);
                let body = format!("    {}{}", d.kind, sanitize_inline(&d.text));
                let mut line: UiLine = Vec::new();
                line.push(Span::new(body, style));
                pad_to(&mut line, width, style);
                out.push(line);
            }
            if e.truncated {
                let mut l: UiLine = Vec::new();
                push_span(&mut l, "    … diff preview truncated", detail_style);
                out.push(l);
            }
            out.push(Vec::new());
            return;
        }
        for e in &activity.edits {
            for d in &e.diff {
                let style = style_for_diff_line(d.kind);
                let body = format!("    {}{}", d.kind, sanitize_inline(&d.text));
                let mut line: UiLine = Vec::new();
                line.push(Span::new(body, style));
                pad_to(&mut line, width, style);
                out.push(line);
            }
            if e.truncated {
                let mut l: UiLine = Vec::new();
                push_span(&mut l, "    … diff preview truncated", detail_style);
                out.push(l);
            }
        }
    }
    if !activity.detail.trim().is_empty() {
        let detail = sanitize_inline(activity.detail.trim());
        if detail != "ok" && detail != "error" && detail != text {
            let mut l: UiLine = Vec::new();
            push_span(
                &mut l,
                format!("  └ {}", eprint_hint(&detail, width.saturating_sub(6))),
                detail_style,
            );
            out.push(l);
        }
    }
    out.push(Vec::new());
}

fn build_divider(elapsed_ms: u64, timestamp_ms: u128, out: &mut Vec<UiLine>) {
    let mut l: UiLine = Vec::new();
    push_span(
        &mut l,
        "  ",
        Style::plain(),
    );
    push_span(
        &mut l,
        format!("{} • {}", fmt_worked(elapsed_ms), fmt_hhmm(timestamp_ms)),
        Style::fg(DIM_FG).dim(),
    );
    out.push(l);
    out.push(Vec::new());
}

fn build_transcript_lines(state: &FrameState, width: usize) -> Vec<UiLine> {
    let mut out: Vec<UiLine> = Vec::new();
    build_header(state, width, &mut out);
    if state.transcript.is_empty() {
        return out;
    }
    for item in &state.transcript {
        match item {
            TranscriptItem::User(prompt) => build_user_cell(prompt, width, &mut out),
            TranscriptItem::Assistant { text, error, cancelled } => {
                build_assistant_cell(text, *error, *cancelled, width, &mut out)
            }
            TranscriptItem::Tool(activity) => build_tool_cell(activity, width, &mut out),
            TranscriptItem::Verify { label } => {
                let mut l: UiLine = Vec::new();
                push_span(&mut l, "  ", Style::plain());
                push_span(
                    &mut l,
                    "✓ ",
                    Style::fg(OK_FG).bold(),
                );
                push_span(&mut l, "Verified ", Style::fg(OK_FG));
                push_span(
                    &mut l,
                    eprint_hint(label, width.saturating_sub(14).max(8)),
                    Style::fg(OK_FG),
                );
                out.push(l);
                out.push(Vec::new());
            }
            TranscriptItem::Divider { elapsed_ms, timestamp_ms } => {
                build_divider(*elapsed_ms, *timestamp_ms, &mut out);
            }
        }
    }
    out
}

fn palette_active(state: &FrameState) -> bool {
    !state.running
        && !state.palette_dismissed
        && state.composer.starts_with('/')
        && !state.composer.contains(' ')
}

fn filtered_commands(composer: &str) -> Vec<(&'static str, &'static str)> {
    let prefix = composer.to_ascii_lowercase();
    COMMANDS
        .iter()
        .copied()
        .filter(|(cmd, _)| cmd.starts_with(&prefix))
        .collect()
}

pub fn palette_rows(composer: &str) -> Vec<(&'static str, &'static str)> {
    filtered_commands(composer)
}

fn build_palette_lines(state: &FrameState, width: usize) -> Vec<UiLine> {
    if !palette_active(state) {
        return Vec::new();
    }
    let cmds = filtered_commands(&state.composer);
    if cmds.is_empty() {
        let mut l: UiLine = Vec::new();
        push_span(&mut l, "  no matching commands — try /help", Style::fg(DIM_FG).dim());
        return vec![l];
    }
    let max_rows = 8usize;
    let sel = state.palette_sel.min(cmds.len() - 1);
    let offset = sel.saturating_sub(max_rows - 1);
    let end = (offset + max_rows).min(cmds.len());
    let mut out = Vec::new();
    for (idx, (cmd, desc)) in cmds[offset..end].iter().enumerate() {
        let absolute = offset + idx;
        let selected = absolute == sel;
        let mut line: UiLine = Vec::new();
        if selected {
            push_span(&mut line, "  › ", Style::fg(ACCENT).bold());
        } else {
            push_span(&mut line, "    ", Style::plain());
        }
        let cmd_style = if selected {
            Style::plain().bold().reverse()
        } else {
            Style::plain()
        };
        let cmd_text = format!("{cmd:<14}");
        let cmd_text = eprint_hint(&cmd_text, 14);
        line.push(Span::new(cmd_text, cmd_style));
        push_span(&mut line, " ", Style::plain());
        let remaining = width.saturating_sub(4 + 14 + 1);
        if remaining > 2 {
            push_span(&mut line, eprint_hint(desc, remaining), Style::fg(DIM_FG).dim());
        }
        out.push(line);
    }
    let hidden = cmds.len().saturating_sub(end) + offset;
    if hidden > 0 {
        let mut l: UiLine = Vec::new();
        push_span(&mut l, format!("    … (+{hidden} more commands)"), Style::fg(DIM_FG).dim());
        out.push(l);
    }
    out
}

fn build_live_lines(state: &FrameState, width: usize) -> Vec<UiLine> {
    if !state.running {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut l: UiLine = Vec::new();
    push_span(&mut l, "  ", Style::plain());
    push_span(&mut l, "• ", Style::fg(ACCENT).bold());
    push_span(&mut l, "Working ", Style::plain().bold());
    push_span(
        &mut l,
        format!(
            "({} • esc to interrupt)",
            fmt_elapsed_short(state.elapsed_ms)
        ),
        Style::fg(DIM_FG).dim(),
    );
    let _ = width;
    out.push(l);
    if let Some(live) = &state.live_tool {
        let mut l: UiLine = Vec::new();
        push_span(&mut l, "    └ ", Style::fg(DIM_FG).dim());
        push_span(
            &mut l,
            eprint_hint(live, width.saturating_sub(7).max(8)),
            Style::fg(DIM_FG).dim(),
        );
        out.push(l);
    }
    out
}

fn build_plan_lines(state: &FrameState, width: usize) -> Vec<UiLine> {
    if state.plan.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut head: UiLine = Vec::new();
    push_span(&mut head, "  ", Style::plain());
    push_span(&mut head, "• ", Style::fg(ACCENT).bold());
    push_span(&mut head, "Updated plan", Style::plain().bold());
    out.push(head);
    let max_steps = 8usize;
    for step in state.plan.iter().take(max_steps) {
        let glyph = crate::progress_ui::step_glyph(step.state);
        let style = match step.state {
            StepState::Done => Style::fg(OK_FG),
            StepState::Running => Style::fg(ACCENT).bold(),
            StepState::Pending => Style::fg(DIM_FG).dim(),
            StepState::Failed => Style::fg(ERR_FG),
            StepState::Blocked => Style::fg(WARN_FG),
        };
        let mut l: UiLine = Vec::new();
        push_span(&mut l, "    ", Style::plain());
        push_span(&mut l, format!("{glyph} "), style);
        push_span(
            &mut l,
            eprint_hint(&step.label, width.saturating_sub(8).max(8)),
            style,
        );
        out.push(l);
    }
    if state.plan.len() > max_steps {
        let mut l: UiLine = Vec::new();
        push_span(
            &mut l,
            format!("    … (+{} more steps)", state.plan.len() - max_steps),
            Style::fg(DIM_FG).dim(),
        );
        out.push(l);
    }
    out
}

fn clip_tail(s: &str, max_cells: usize) -> String {
    let clean = sanitize_inline(s);
    if text_width(&clean) <= max_cells {
        return clean;
    }
    if max_cells <= 1 {
        return "…".chars().take(max_cells).collect();
    }
    let chars: Vec<char> = clean.chars().collect();
    let mut kept: Vec<char> = Vec::new();
    let mut w = 0usize;
    for ch in chars.iter().rev() {
        let cw = cell_width(*ch);
        if w + cw > max_cells - 1 {
            break;
        }
        kept.push(*ch);
        w += cw;
    }
    kept.reverse();
    format!("…{}", kept.into_iter().collect::<String>())
}

fn rule_line(width: usize) -> UiLine {
    let n = width.saturating_sub(4).max(1);
    let mut l: UiLine = Vec::new();
    push_span(&mut l, "  ", Style::plain());
    l.push(Span::new(
        "─".repeat(n),
        Style::fg(RULE_FG).dim(),
    ));
    l
}

fn build_notice_lines(state: &FrameState, width: usize) -> Vec<UiLine> {
    let Some(notice) = &state.notice else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let wrapped = wrap_text(notice, width.saturating_sub(4).max(8));
    for seg in wrapped {
        let mut l: UiLine = Vec::new();
        push_span(&mut l, "  ", Style::plain());
        push_span(&mut l, seg, Style::fg(WARN_FG));
        out.push(l);
    }
    out
}

fn composer_line(state: &FrameState, width: usize) -> UiLine {
    let mut line: UiLine = Vec::new();
    push_span(&mut line, "  ", Style::plain());
    push_span(&mut line, "› ", Style::fg(ACCENT).bold());
    let budget = width.saturating_sub(5);
    if state.composer.is_empty() {
        push_span(
            &mut line,
            eprint_hint("Ask Autobuild to do anything", budget),
            Style::fg(DIM_FG).dim(),
        );
    } else {
        push_span(
            &mut line,
            clip_tail(&state.composer, budget),
            Style::plain(),
        );
    }
    push_span(&mut line, "▌", Style::fg(ACCENT));
    line
}

fn build_footer_lines(state: &FrameState, width: usize) -> Vec<UiLine> {
    let mut model_line: UiLine = Vec::new();
    push_span(&mut model_line, "  ", Style::plain());
    push_span(
        &mut model_line,
        eprint_hint(&state.model, width.saturating_sub(8).max(6)),
        Style::fg(MODEL_FG),
    );
    push_span(&mut model_line, " · ", Style::fg(DIM_FG).dim());
    let used: usize = model_line.iter().map(|s| text_width(&s.text)).sum();
    push_span(
        &mut model_line,
        eprint_hint(&state.cwd, width.saturating_sub(used).max(4)),
        Style::fg(PATH_FG),
    );

    let mut hint: UiLine = Vec::new();
    push_span(&mut hint, "  ", Style::plain());
    push_span(&mut hint, "←", Style::plain().bold());
    push_span(&mut hint, " for agents", Style::fg(DIM_FG).dim());
    push_span(&mut hint, " · ", Style::fg(DIM_FG).dim());
    push_span(&mut hint, "?", Style::plain().bold());
    push_span(&mut hint, " for shortcuts", Style::fg(DIM_FG).dim());
    vec![model_line, hint]
}

fn viewport_window(
    transcript: Vec<UiLine>,
    rows: usize,
    scroll_back: usize,
) -> Vec<UiLine> {
    if rows == 0 {
        return Vec::new();
    }
    let total = transcript.len();
    if total <= rows {
        return transcript;
    }
    let usable = rows.saturating_sub(1).max(1);
    let max_scroll = total.saturating_sub(usable);
    let sb = scroll_back.min(max_scroll);
    let end = total - sb;
    let start = end.saturating_sub(usable);
    let hidden_later = total - end;
    let indicator = if start > 0 && hidden_later > 0 {
        format!("  … (+{start} earlier lines · +{hidden_later} later lines)")
    } else if start > 0 {
        format!("  … (+{start} earlier lines)")
    } else {
        format!("  … (+{hidden_later} later lines)")
    };
    let mut out = Vec::new();
    let mut ind: UiLine = Vec::new();
    push_span(&mut ind, indicator, Style::fg(DIM_FG).dim());
    out.push(ind);
    out.extend(transcript.into_iter().skip(start).take(end - start));
    out
}

const COMPOSE_SHORTCUTS: &[(&str, &str)] = &[
    ("Commands", "/"),
    ("Mention files", "@"),
    ("Shell command", "!"),
    ("New line", "shift+enter"),
    ("Paste image", "ctrl+v"),
    ("External editor", "ctrl+g"),
    ("Search history", "↑ / ↓"),
    ("Edit last message", "esc esc"),
    ("Send message", "enter"),
    ("Queue message", "tab"),
    ("Change mode", "shift+tab"),
    ("Less reasoning", "alt+,"),
    ("More reasoning", "alt+."),
    ("Voice", "ctrl+m"),
];

const SESSION_SHORTCUTS: &[(&str, &str)] = &[
    ("Agents (empty prompt)", "ctrl+a"),
    ("Subagents (empty prompt)", "ctrl+b"),
    ("Inspect activity", "ctrl+t"),
    ("Interrupt", "esc"),
    ("Quit", "ctrl+c"),
];

const TRANSCRIPT_SHORTCUTS: &[(&str, &str)] = &[
    ("Open transcript", "ctrl+t"),
    ("Find text", "ctrl+f"),
    ("Scroll", "pgup / pgdn"),
    ("Start selection", "shift+↑"),
    ("Top / latest", "home / end"),
];

fn shortcut_row(action: &str, key: &str, action_cols: usize) -> UiLine {
    let mut l: UiLine = Vec::new();
    push_span(&mut l, "  ", Style::plain());
    let act = if action.chars().count() + 1 > action_cols {
        eprint_hint(action, action_cols.saturating_sub(1).max(1))
    } else {
        action.to_string()
    };
    let pad = action_cols.saturating_sub(act.chars().count());
    push_span(&mut l, act, Style::plain());
    push_span(&mut l, " ".repeat(pad + 1), Style::plain());
    push_span(&mut l, key, Style::fg(DIM_FG).dim());
    l
}

fn build_shortcuts_overlay(width: usize, height: usize) -> Vec<UiLine> {
    let mut lines: Vec<UiLine> = Vec::new();
    let mut head: UiLine = Vec::new();
    push_span(&mut head, "  ", Style::plain());
    push_span(&mut head, "Keyboard shortcuts", Style::plain().bold());
    push_span(&mut head, "  ·  Tab: Keyboard", Style::fg(DIM_FG).dim());
    lines.push(head);
    lines.push(rule_line(width));
    lines.push(Vec::new());
    if width >= 80 {
        let col_w = (width.saturating_sub(4)) / 2;
        let action_cols = col_w.saturating_sub(14).max(12);
        let mut header: UiLine = Vec::new();
        push_span(&mut header, "  ", Style::plain());
        push_span(&mut header, format!("{:<col_w$}", "Compose"), Style::plain().bold());
        push_span(&mut header, "  ", Style::plain());
        push_span(&mut header, "Session", Style::plain().bold());
        lines.push(header);
        let rows = COMPOSE_SHORTCUTS.len().max(SESSION_SHORTCUTS.len());
        for idx in 0..rows {
            let mut row: UiLine = Vec::new();
            let mut used = 0usize;
            if let Some((a, k)) = COMPOSE_SHORTCUTS.get(idx) {
                let mut left = shortcut_row(a, k, action_cols);
                used = left.iter().map(|s| text_width(&s.text)).sum();
                row.append(&mut left);
            }
            if used < col_w + 2 {
                row.push(Span::new(" ".repeat(col_w + 2 - used), Style::plain()));
            }
            if let Some((a, k)) = SESSION_SHORTCUTS.get(idx) {
                let mut right = shortcut_row(a, k, col_w.saturating_sub(14).max(12));
                row.append(&mut right);
            }
            lines.push(row);
        }
    } else {
        let action_cols = width.saturating_sub(22).max(10);
        for (label, table) in [
            ("Compose", COMPOSE_SHORTCUTS),
            ("Session", SESSION_SHORTCUTS),
        ] {
            let mut h: UiLine = Vec::new();
            push_span(&mut h, "  ", Style::plain());
            push_span(&mut h, label, Style::plain().bold());
            lines.push(h);
            for (a, k) in table {
                lines.push(shortcut_row(a, k, action_cols));
            }
            lines.push(Vec::new());
        }
    }
    lines.push(Vec::new());
    let mut th: UiLine = Vec::new();
    push_span(&mut th, "  ", Style::plain());
    push_span(&mut th, "Transcript (open first)", Style::plain().bold());
    lines.push(th);
    let action_cols = width.saturating_sub(24).max(10);
    for (a, k) in TRANSCRIPT_SHORTCUTS {
        lines.push(shortcut_row(a, k, action_cols));
    }
    lines.push(Vec::new());
    let mut footer: UiLine = Vec::new();
    push_span(&mut footer, "  ", Style::plain());
    push_span(&mut footer, "? / esc close", Style::fg(DIM_FG).dim());
    // Fit: reserve the footer row; overflow is quantified, never silent.
    let room = height.saturating_sub(1);
    if lines.len() > room {
        let overflow = lines.len() - room;
        lines.truncate(room.saturating_sub(1));
        let mut ov: UiLine = Vec::new();
        push_span(
            &mut ov,
            format!("  … resize to see all (+{overflow} hidden rows)"),
            Style::fg(DIM_FG).dim(),
        );
        lines.push(ov);
    }
    lines.push(footer);
    lines
}

fn build_status_overlay(title: &str, lines: &[String], scroll: usize, width: usize, height: usize) -> Vec<UiLine> {
    let mut out: Vec<UiLine> = Vec::new();
    let mut head: UiLine = Vec::new();
    push_span(&mut head, "  ", Style::plain());
    push_span(&mut head, title, Style::plain().bold());
    out.push(head);
    out.push(rule_line(width));
    let mut wrapped: Vec<UiLine> = Vec::new();
    for raw in lines {
        let segs = wrap_text(raw, width.saturating_sub(4).max(8));
        for (i, seg) in segs.into_iter().enumerate() {
            let mut l: UiLine = Vec::new();
            push_span(&mut l, "  ", Style::plain());
            if raw.trim_start().starts_with('+') && i == 0 {
                push_span(&mut l, seg, Style::fg(OK_FG));
            } else if raw.trim_start().starts_with('-') && i == 0 {
                push_span(&mut l, seg, Style::fg(ERR_FG));
            } else {
                push_span(&mut l, seg, Style::plain());
            }
            wrapped.push(l);
        }
    }
    if wrapped.is_empty() {
        let mut l: UiLine = Vec::new();
        push_span(&mut l, "  (no content)", Style::fg(DIM_FG).dim());
        wrapped.push(l);
    }
    let content_rows = height.saturating_sub(3).max(1);
    let max_scroll = wrapped.len().saturating_sub(content_rows);
    let start = scroll.min(max_scroll);
    let end = (start + content_rows).min(wrapped.len());
    out.extend(wrapped[start..end].iter().cloned());
    let mut footer: UiLine = Vec::new();
    push_span(&mut footer, "  ", Style::plain());
    push_span(
        &mut footer,
        format!("↑/↓ PgUp/PgDn scroll · esc close · lines {}-{} of {}", start + 1, end, wrapped.len()),
        Style::fg(DIM_FG).dim(),
    );
    out.push(footer);
    out
}

fn build_approval_overlay(summary: &str, selected: usize, width: usize, height: usize) -> Vec<UiLine> {
    let mut out: Vec<UiLine> = Vec::new();
    let mut head: UiLine = Vec::new();
    push_span(&mut head, "  ", Style::plain());
    push_span(&mut head, "Allow ", Style::plain().bold());
    push_span(&mut head, eprint_hint(summary, width.saturating_sub(10).max(8)), Style::plain().bold());
    push_span(&mut head, "?", Style::plain().bold());
    out.push(head);
    out.push(Vec::new());
    let options = [
        "1. Yes, just this once (y)",
        "2. Yes, always for this session (a)",
        "3. No, tell Autobuild what to do differently (esc)",
    ];
    let sel = selected.min(options.len() - 1);
    for (idx, opt) in options.iter().enumerate() {
        let mut l: UiLine = Vec::new();
        if idx == sel {
            push_span(&mut l, "  › ", Style::fg(ACCENT).bold());
            push_span(&mut l, *opt, Style::plain().bold().reverse());
        } else {
            push_span(&mut l, "    ", Style::plain());
            push_span(&mut l, *opt, Style::plain());
        }
        out.push(l);
    }
    out.push(Vec::new());
    let mut footer: UiLine = Vec::new();
    push_span(
        &mut footer,
        "  Press enter to confirm or esc to cancel",
        Style::fg(DIM_FG).dim(),
    );
    out.push(footer);
    let _ = height;
    out
}

fn build_trust_overlay(selected: usize, state: &FrameState, width: usize, height: usize) -> Vec<UiLine> {
    let mut out: Vec<UiLine> = Vec::new();
    let mut head: UiLine = Vec::new();
    push_span(&mut head, "  ", Style::plain());
    push_span(&mut head, "Folder access", Style::plain().bold());
    out.push(head);
    out.push(Vec::new());
    let mut path: UiLine = Vec::new();
    push_span(&mut path, "  ", Style::plain());
    push_span(&mut path, eprint_hint(&state.cwd, width.saturating_sub(4).max(8)), Style::fg(PATH_FG));
    out.push(path);
    out.push(Vec::new());
    let para = "Autobuild can read files, make edits, and run tools in this folder.\nTrust this folder to let it work here. Remove .autobuild/trust.json to revoke access later.";
    for seg in wrap_text(para, width.saturating_sub(4).max(16)) {
        let mut l: UiLine = Vec::new();
        push_span(&mut l, "  ", Style::plain());
        push_span(&mut l, seg, Style::plain());
        out.push(l);
    }
    if let Some(notice) = &state.notice {
        out.push(Vec::new());
        for seg in wrap_text(notice, width.saturating_sub(4).max(16)) {
            let mut l: UiLine = Vec::new();
            push_span(&mut l, "  ", Style::plain());
            push_span(&mut l, seg, Style::fg(ERR_FG));
            out.push(l);
        }
    }
    out.push(Vec::new());
    let options = ["1. Trust and continue", "2. Back to Agent Command Center"];
    let sel = selected.min(options.len() - 1);
    for (idx, opt) in options.iter().enumerate() {
        let mut l: UiLine = Vec::new();
        if idx == sel {
            push_span(&mut l, "  › ", Style::fg(ACCENT).bold());
            push_span(&mut l, *opt, Style::plain().bold().reverse());
        } else {
            push_span(&mut l, "    ", Style::plain());
            push_span(&mut l, *opt, Style::plain());
        }
        out.push(l);
    }
    out.push(Vec::new());
    let mut footer: UiLine = Vec::new();
    push_span(
        &mut footer,
        "  enter continue · esc back · ^c quit",
        Style::fg(DIM_FG).dim(),
    );
    out.push(footer);
    let _ = height;
    out
}

fn build_overlay_rows(state: &FrameState, width: usize, height: usize) -> Vec<UiLine> {
    match &state.overlay {
        Overlay::None => Vec::new(),
        Overlay::Shortcuts => build_shortcuts_overlay(width, height),
        Overlay::Status { title, lines, scroll } => {
            build_status_overlay(title, lines, *scroll, width, height)
        }
        Overlay::Approval { summary, selected } => {
            build_approval_overlay(summary, *selected, width, height)
        }
        Overlay::Trust { selected } => build_trust_overlay(*selected, state, width, height),
    }
}

fn build_normal_rows(state: &FrameState, width: usize, height: usize) -> Vec<UiLine> {
    let live = build_live_lines(state, width);
    let plan = build_plan_lines(state, width);
    let palette = build_palette_lines(state, width);
    let notice = build_notice_lines(state, width);
    let composer_top = rule_line(width);
    let composer_prompt = composer_line(state, width);
    let composer_bottom = rule_line(width);
    let footer = build_footer_lines(state, width);

    let fixed = live.len() + plan.len() + palette.len() + notice.len() + 3 + footer.len();
    let viewport_rows = height.saturating_sub(fixed);
    let transcript = build_transcript_lines(state, width);
    let visible = viewport_window(transcript, viewport_rows, state.scroll_back);
    let mut rows: Vec<UiLine> = visible;
    while rows.len() < viewport_rows {
        rows.push(Vec::new());
    }
    rows.extend(live);
    rows.extend(plan);
    rows.extend(palette);
    rows.extend(notice);
    rows.push(composer_top);
    rows.push(composer_prompt);
    rows.push(composer_bottom);
    rows.extend(footer);
    rows.truncate(height);
    rows
}

/// Render the full-screen frame: exactly `height` rows, each exactly
/// `width` cells (wide glyphs count as 2 cells; rows are padded).
/// `color == false` (NO_COLOR / TERM=dumb) emits zero SGR bytes while
/// keeping the exact layout. All text is control-stripped before
/// styling, and styled output only ever contains SGR + row separators.
pub fn render_frame(state: &FrameState, width: usize, height: usize, color: bool) -> String {
    let width = width.clamp(20, 300);
    let height = height.clamp(10, 120);
    let rows = if state.overlay == Overlay::None {
        build_normal_rows(state, width, height)
    } else {
        build_overlay_rows(state, width, height)
    };
    let mut out: Vec<String> = rows
        .into_iter()
        .take(height)
        .map(|l| encode_line(&l, width, color))
        .collect();
    while out.len() < height {
        out.push(encode_line(&Vec::new(), width, color));
    }
    out.join("\r\n")
}

fn cursor_move_home() -> &'static str {
    "\x1b[1;1H"
}

#[derive(Debug, Clone, Default)]
struct SessionUi {
    plan_mode: bool,
    goal: Option<String>,
    approve_all: bool,
    restored: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CmdOutcome {
    Continue,
    Exit,
    Run(String),
}

fn clean_verify_label(label: &str) -> String {
    let mut t = label.trim();
    if let Some(rest) = t.strip_prefix("Verified:") {
        t = rest.trim();
    }
    t = t.trim_end_matches('.').trim();
    if let Some(rest) = t.strip_suffix(" passed") {
        t = rest.trim();
    }
    t.replace('`', "").trim().to_string()
}

/// Convert a finished turn's typed events + summary into transcript
/// cells: real tool activity cells (with captured edit previews),
/// recorded evidence, assistant prose (provider wrapper stripped) and
/// the `Worked for … • HH:MM` divider. Never invents activities or
/// evidence when the event stream has none.
pub fn build_turn_items(
    events: &[crate::events::Event],
    summary: &str,
    elapsed_ms: u64,
    timestamp_ms: u128,
) -> Vec<TranscriptItem> {
    let mut items = Vec::new();
    for activity in crate::timeline::build_activities(events) {
        items.push(TranscriptItem::Tool(activity));
    }
    let verify = crate::timeline::verify_from_events(events, summary);
    if let Some((label, true)) = &verify {
        let clean = clean_verify_label(label);
        if !clean.is_empty() {
            items.push(TranscriptItem::Verify { label: clean });
        }
    }
    let (body, error, cancelled) = split_summary(summary, verify.is_some());
    if !body.is_empty() {
        items.push(TranscriptItem::Assistant {
            text: body,
            error,
            cancelled,
        });
    }
    items.push(TranscriptItem::Divider {
        elapsed_ms,
        timestamp_ms,
    });
    items
}

fn endpoint_text(cfg: &Config) -> String {
    if cfg.endpoint.trim().is_empty() {
        "(none)".to_string()
    } else {
        redact_url(&cfg.endpoint)
    }
}

fn model_fact_line(cfg: &Config, agent: &crate::agent::Agent<'_>) -> String {
    let mut s = format!(
        "model: {} · provider: {} · endpoint: {}",
        cfg.model,
        agent.provider_name(),
        endpoint_text(cfg)
    );
    if agent.provider_reasoning_dropped() {
        s.push_str(" · reasoning dropped");
    }
    s
}

fn usage_lines(agent: &crate::agent::Agent<'_>) -> Vec<String> {
    let (p, c, cached, reasoning, cost) = agent.usage_totals();
    let pct = if p > 0 { cached * 100 / p } else { 0 };
    vec![
        format!("turns: {} in this process · {} in context", agent.usage_turns(), agent.session_turns()),
        format!("tokens: prompt {p} · completion {c}"),
        format!("cache: cached {cached} ({pct}% of prompt) · reasoning {reasoning}"),
        format!("cost: ${cost:.4}"),
    ]
}

fn config_lines(cfg: &Config) -> Vec<String> {
    let config_file = cfg.workspace.join(".autobuild").join("config");
    vec![
        format!("provider: {}", cfg.provider),
        format!("model: {}", cfg.model),
        format!("endpoint: {}", endpoint_text(cfg)),
        format!("workspace: {}", cfg.workspace.display()),
        format!("max turns: {}", cfg.max_turns),
        format!("auto approve: {}", if cfg.auto_approve { "on" } else { "off" }),
        format!("shell execution: {}", if cfg.allow_shell { "allowed" } else { "disabled" }),
        format!("verify command: {}", if cfg.verify_command.is_empty() { "(not configured)" } else { cfg.verify_command.as_str() }),
        format!("verify trusted: {}", if cfg.verify_trusted { "yes" } else { "no" }),
        format!("shell timeout: {}s", cfg.shell_timeout),
        format!("lessons file: {} · trusted: {}", cfg.lessons_file, if cfg.lessons_trusted { "yes" } else { "no" }),
        format!(
            "project config file: {}",
            if config_file.is_file() { config_file.display().to_string() } else { format!("{} (not created; run `autobuild init`)", config_file.display()) }
        ),
    ]
}

fn permissions_lines(cfg: &Config, workspace: &std::path::Path) -> Vec<String> {
    let verify = if cfg.verify_command.is_empty() {
        "(not configured)".to_string()
    } else {
        format!("{} · verify trusted: {}", cfg.verify_command, if cfg.verify_trusted { "yes" } else { "no" })
    };
    vec![
        format!("shell execution: {}", if cfg.allow_shell { "allowed" } else { "disabled (shell tool refuses until enabled)" }),
        format!("approval mode: {}", if cfg.auto_approve { "auto-approve edits (config)" } else { "ask before mutating tool calls" }),
        format!("verify command: {verify}"),
        format!("folder trusted: {}", if trust_marker_present(workspace) { "yes (.autobuild/trust.json)" } else { "no" }),
        "workspace boundary: paths resolve inside the workspace; symlink escapes refused".to_string(),
        "web tools: public-host + allowlist enforced by web_fetch".to_string(),
    ]
}

fn status_lines(
    cfg: &Config,
    agent: &crate::agent::Agent<'_>,
    store: &crate::session_store::SessionStore,
    frame: &FrameState,
    ui: &SessionUi,
) -> Vec<String> {
    let (p, c, cached, reasoning, cost) = agent.usage_totals();
    let (store_state, store_entries) = if store.blocked() {
        ("blocked (symlinked, non-regular, or unreadable path)".to_string(), 0)
    } else {
        let entries = store.load_recent(1000).len();
        let size = std::fs::metadata(&store.path).map(|m| m.len()).unwrap_or(0);
        (format!("{entries} entries · {size} bytes · .autobuild/sessions/session.jsonl"), entries)
    };
    let events_path = cfg.workspace.join(".autobuild").join("events.jsonl");
    let events_fact = match std::fs::metadata(&events_path) {
        Ok(m) => format!("{} bytes · .autobuild/events.jsonl", m.len()),
        Err(_) => "(no events written yet)".to_string(),
    };
    let repo_map = cfg.workspace.join(".autobuild").join("repo-map.md");
    let repo_fact = match std::fs::metadata(&repo_map) {
        Ok(m) => format!("present ({} bytes) · .autobuild/repo-map.md", m.len()),
        Err(_) => "not generated (run /init)".to_string(),
    };
    let tools = crate::registry::ToolRegistry::standard().specs().len();
    let mut lines = vec![
        format!("version: v{VERSION}"),
        model_fact_line(cfg, agent),
        format!("directory: {} ({})", display_cwd(&cfg.workspace), cfg.workspace.display()),
        format!("shell: {}", if cfg.allow_shell { "allowed" } else { "disabled" }),
        format!("approvals: {}", if cfg.auto_approve { "auto" } else { "ask" }),
        format!("turns: {} this process · {} in context · limit {}", agent.usage_turns(), agent.session_turns(), cfg.max_turns),
        format!("tools: {tools} registered"),
        format!("tokens: prompt {p} · completion {c} · cached {cached} · reasoning {reasoning}"),
        format!("cost: ${cost:.4}"),
        format!("verify: {}", if cfg.verify_command.is_empty() { "(not configured)".to_string() } else { format!("{} · trusted: {}", cfg.verify_command, if cfg.verify_trusted { "yes" } else { "no" }) }),
        format!("plan steps: {} · plan mode: {}", frame.plan.len(), if ui.plan_mode { "on" } else { "off" }),
        format!("goal: {}", ui.goal.as_deref().unwrap_or("(none)")),
        format!("session store: {store_state}"),
        format!("event store: {events_fact}"),
        format!("traces lines available: {store_entries}"),
        format!("undo: {} turn(s) journaled", agent.undo_depth()),
        format!("repo-map: {repo_fact}"),
    ];
    if frame.reasoning_dropped || agent.provider_reasoning_dropped() {
        lines.push("reasoning: provider dropped reasoning content".to_string());
    }
    lines
}

fn tool_lines() -> Vec<String> {
    let reg = crate::registry::ToolRegistry::standard();
    let mut lines: Vec<String> = reg
        .specs()
        .into_iter()
        .map(|spec| {
            let desc = spec.description.lines().next().unwrap_or("").trim();
            format!("{} — {}", spec.name, eprint_hint(desc, 80))
        })
        .collect();
    if lines.is_empty() {
        lines.push("(no tools registered)".to_string());
    }
    lines
}

fn write_repo_map(cfg: &Config) -> Result<String, String> {
    if autobuild_dir_symlink(&cfg.workspace) {
        return Err(".autobuild is a symlink; refusing to write repo-map".to_string());
    }
    let dir = cfg.workspace.join(".autobuild");
    std::fs::create_dir_all(&dir).map_err(|e| format!("mkdir failed: {e}"))?;
    let path = dir.join("repo-map.md");
    let map = crate::context::repo_map(&cfg.workspace);
    std::fs::write(&path, &map).map_err(|e| format!("write failed: {e}"))?;
    Ok(format!(
        "repo-map: wrote {} ({} bytes)",
        display_cwd(&path),
        map.len()
    ))
}

fn execute_command(
    input: &str,
    cfg: &Config,
    agent: &mut crate::agent::Agent<'_>,
    store: &crate::session_store::SessionStore,
    frame: &mut FrameState,
    ui: &mut SessionUi,
) -> CmdOutcome {
    let trimmed = input.trim();
    let (cmd_raw, args) = match trimmed.find(char::is_whitespace) {
        Some(pos) => (&trimmed[..pos], trimmed[pos..].trim()),
        None => (trimmed, ""),
    };
    let cmd = cmd_raw.to_ascii_lowercase();
    frame.notice = None;
    let arg_cmds = ["/deep", "/swarm", "/goal", "/undo"];
    if !args.is_empty() && !arg_cmds.contains(&cmd.as_str()) && cmd != "/exit" && cmd != "/quit" && cmd != "/q" {
        frame.notice = Some(format!("{cmd} takes no arguments"));
        return CmdOutcome::Continue;
    }
    match cmd.as_str() {
        "/exit" | "/quit" | "/q" => CmdOutcome::Exit,
        "/help" | "/keymap" => {
            frame.overlay = Overlay::Shortcuts;
            CmdOutcome::Continue
        }
        "/status" => {
            frame.overlay = Overlay::Status {
                title: "Status".to_string(),
                lines: status_lines(cfg, agent, store, frame, ui),
                scroll: 0,
            };
            CmdOutcome::Continue
        }
        "/config" => {
            frame.overlay = Overlay::Status {
                title: "Config".to_string(),
                lines: config_lines(cfg),
                scroll: 0,
            };
            CmdOutcome::Continue
        }
        "/permissions" => {
            frame.overlay = Overlay::Status {
                title: "Permissions".to_string(),
                lines: permissions_lines(cfg, &cfg.workspace),
                scroll: 0,
            };
            CmdOutcome::Continue
        }
        "/model" => {
            frame.notice = Some(model_fact_line(cfg, agent));
            CmdOutcome::Continue
        }
        "/plan" => {
            ui.plan_mode = !ui.plan_mode;
            frame.plan_mode = ui.plan_mode;
            frame.notice = Some(if ui.plan_mode {
                "plan mode on — the next task asks for a plan before edits".to_string()
            } else {
                "plan mode off — tasks run normally".to_string()
            });
            CmdOutcome::Continue
        }
        "/goal" => {
            if args.is_empty() {
                frame.notice = Some(match &ui.goal {
                    Some(g) => format!("goal: {g}"),
                    None => "goal: (none set — use /goal <text>)".to_string(),
                });
            } else {
                ui.goal = Some(args.to_string());
                frame.goal = Some(args.to_string());
                frame.notice = Some(format!("goal set: {}", eprint_hint(args, 120)));
            }
            CmdOutcome::Continue
        }
        "/init" => {
            frame.notice = Some(match write_repo_map(cfg) {
                Ok(msg) => msg,
                Err(e) => format!("init: {e}"),
            });
            CmdOutcome::Continue
        }
        "/compact" => {
            let entries = if store.blocked() { 0 } else { store.load_recent(1000).len() };
            frame.notice = Some(format!(
                "context compaction runs automatically in-loop · session store has {entries} recent entries · use /clear or /new to reset memory"
            ));
            CmdOutcome::Continue
        }
        "/resume" => {
            agent.clear();
            let recent = store.load_recent(12);
            let loaded = recent.len();
            let seeded = agent.seed_history(recent);
            frame.notice = Some(format!(
                "resume: reloaded {loaded} recent session entr{} into memory ({seeded} turn(s) seeded)",
                if loaded == 1 { "y" } else { "ies" }
            ));
            CmdOutcome::Continue
        }
        "/new" | "/clear" => {
            agent.clear();
            let msg = match store.clear() {
                Ok(()) => "conversation cleared from memory and disk".to_string(),
                Err(e) => format!("conversation cleared from memory; session file could not be removed ({e})"),
            };
            frame.transcript.clear();
            frame.plan.clear();
            frame.scroll_back = 0;
            frame.goal = None;
            ui.goal = None;
            frame.notice = Some(msg);
            CmdOutcome::Continue
        }
        "/undo" => {
            let count = if args.is_empty() {
                Some(1usize)
            } else {
                args.parse::<usize>().ok().filter(|n| (1..=20).contains(n))
            };
            let Some(n) = count else {
                frame.notice = Some("undo: invalid count (expected 1..=20)".to_string());
                return CmdOutcome::Continue;
            };
            let mut any = false;
            let mut restored: Vec<String> = Vec::new();
            let mut skipped: Vec<String> = Vec::new();
            for _ in 0..n {
                match agent.undo_last_turn_report() {
                    Some((r, s)) => {
                        any = true;
                        restored.extend(r);
                        skipped.extend(s);
                    }
                    None => break,
                }
            }
            if !any {
                frame.notice = Some("undo: nothing to undo".to_string());
            } else if !skipped.is_empty() {
                frame.notice = Some(format!(
                    "undo: restored {} file(s), skipped {} ({})",
                    restored.len(),
                    skipped.len(),
                    eprint_hint(&skipped.join(", "), 100)
                ));
            } else {
                frame.notice = Some(format!(
                    "undo: restored {} file(s): {}",
                    restored.len(),
                    eprint_hint(&restored.join(", "), 100)
                ));
            }
            CmdOutcome::Continue
        }
        "/diff" => {
            if !crate::git::is_repo(&cfg.workspace) {
                frame.notice = Some("git diff: not a git repository".to_string());
                return CmdOutcome::Continue;
            }
            match crate::git::diff(&cfg.workspace) {
                Ok(diff) if diff.trim().is_empty() => {
                    frame.notice = Some("git diff: no unstaged changes".to_string());
                }
                Ok(diff) => {
                    let total = diff.lines().count();
                    let mut lines: Vec<String> = diff.lines().take(400).map(|s| s.to_string()).collect();
                    if total > 400 {
                        lines.push(format!("… (+{} more diff lines)", total - 400));
                    }
                    frame.overlay = Overlay::Status {
                        title: "git diff".to_string(),
                        lines,
                        scroll: 0,
                    };
                }
                Err(e) => frame.notice = Some(format!("git diff failed: {e:?}")),
            }
            CmdOutcome::Continue
        }
        "/usage" => {
            frame.overlay = Overlay::Status {
                title: "Usage".to_string(),
                lines: usage_lines(agent),
                scroll: 0,
            };
            CmdOutcome::Continue
        }
        "/doctor" => {
            let lines: Vec<String> = crate::session::doctor(cfg).lines().map(|l| l.to_string()).collect();
            frame.overlay = Overlay::Status {
                title: "Doctor".to_string(),
                lines,
                scroll: 0,
            };
            CmdOutcome::Continue
        }
        "/tools" => {
            frame.overlay = Overlay::Status {
                title: "Tools".to_string(),
                lines: tool_lines(),
                scroll: 0,
            };
            CmdOutcome::Continue
        }
        "/traces" => match store.export_lines() {
            Ok(lines) => {
                frame.overlay = Overlay::Status {
                    title: "Traces".to_string(),
                    lines: if lines.is_empty() { vec!["(no traces)".to_string()] } else { lines },
                    scroll: 0,
                };
                CmdOutcome::Continue
            }
            Err("blocked") => {
                frame.notice = Some(
                    "traces: session store blocked (symlinked, non-regular, or unreadable path); nothing exported".to_string(),
                );
                CmdOutcome::Continue
            }
            Err(other) => {
                frame.notice = Some(format!("traces: {other}"));
                CmdOutcome::Continue
            }
        },
        "/theme" => {
            let lines: Vec<String> = crate::theme::palette()
                .iter()
                .map(|(role, hex)| format!("{role:<16} {hex}"))
                .collect();
            frame.overlay = Overlay::Status {
                title: "Theme".to_string(),
                lines,
                scroll: 0,
            };
            CmdOutcome::Continue
        }
        "/deep" | "/swarm" => {
            if args.is_empty() {
                frame.notice = Some(format!("usage: {cmd} <task>"));
                CmdOutcome::Continue
            } else {
                CmdOutcome::Run(format!("{cmd} {args}"))
            }
        }
        other => {
            frame.notice = Some(format!("unknown command {other} — try /help"));
            CmdOutcome::Continue
        }
    }
}

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Char(char),
    Enter,
    Esc,
    Backspace,
    Tab,
    BackTab,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    CtrlC,
    CtrlU,
}

#[cfg(unix)]
enum ReadByte {
    Byte(u8),
    Timeout,
    Eof,
}

#[cfg(unix)]
fn read_byte_raw(timeout_ms: i32) -> ReadByte {
    unsafe {
        let mut pfd: libc::pollfd = std::mem::zeroed();
        pfd.fd = libc::STDIN_FILENO;
        pfd.events = libc::POLLIN;
        let r = libc::poll(&mut pfd, 1, timeout_ms);
        if r <= 0 {
            return ReadByte::Timeout;
        }
        let mut b: u8 = 0;
        let n = libc::read(
            libc::STDIN_FILENO,
            &mut b as *mut u8 as *mut libc::c_void,
            1,
        );
        if n == 1 {
            ReadByte::Byte(b)
        } else if n == 0 {
            ReadByte::Eof
        } else {
            ReadByte::Timeout
        }
    }
}

#[cfg(unix)]
struct KeyReader {
    queue: std::collections::VecDeque<Key>,
    eof: bool,
}

#[cfg(unix)]
impl KeyReader {
    fn new() -> Self {
        Self {
            queue: std::collections::VecDeque::new(),
            eof: false,
        }
    }

    fn poll_fresh(&mut self, timeout_ms: i32) -> Option<Key> {
        match read_byte_raw(timeout_ms) {
            ReadByte::Timeout => None,
            ReadByte::Eof => {
                self.eof = true;
                None
            }
            ReadByte::Byte(b) => Some(self.decode_first(b)),
        }
    }

    fn poll_key(&mut self, timeout_ms: i32) -> Option<Key> {
        if let Some(k) = self.queue.pop_front() {
            return Some(k);
        }
        self.poll_fresh(timeout_ms)
    }

    fn decode_first(&mut self, b: u8) -> Key {
        match b {
            0x03 => Key::CtrlC,
            0x15 => Key::CtrlU,
            b'\r' | b'\n' => Key::Enter,
            b'\t' => Key::Tab,
            0x7f | 0x08 => Key::Backspace,
            0x1b => self.decode_escape(),
            c if c < 0x20 => Key::Char('\u{0}'),
            c if c < 0x80 => Key::Char(c as char),
            _ => self.decode_utf8(b).map(Key::Char).unwrap_or(Key::Char('\u{0}')),
        }
    }

    fn decode_escape(&mut self) -> Key {
        let second = match read_byte_raw(30) {
            ReadByte::Byte(b) => b,
            ReadByte::Timeout => return Key::Esc,
            ReadByte::Eof => {
                self.eof = true;
                return Key::Esc;
            }
        };
        if second != b'[' && second != b'O' {
            return Key::Char('\u{0}');
        }
        let mut seq = String::new();
        loop {
            match read_byte_raw(30) {
                ReadByte::Byte(b) => {
                    if seq.len() > 8 {
                        return Key::Char('\u{0}');
                    }
                    seq.push(b as char);
                    if (0x40..=0x7e).contains(&b) {
                        break;
                    }
                }
                ReadByte::Timeout => return Key::Esc,
                ReadByte::Eof => {
                    self.eof = true;
                    return Key::Esc;
                }
            }
        }
        match seq.as_str() {
            "A" => Key::Up,
            "B" => Key::Down,
            "C" => Key::Right,
            "D" => Key::Left,
            "H" | "1~" | "7~" => Key::Home,
            "F" | "4~" | "8~" => Key::End,
            "5~" => Key::PageUp,
            "6~" => Key::PageDown,
            "Z" => Key::BackTab,
            _ => Key::Char('\u{0}'),
        }
    }

    fn decode_utf8(&mut self, first: u8) -> Option<char> {
        let len = if first & 0xe0 == 0xc0 {
            2
        } else if first & 0xf0 == 0xe0 {
            3
        } else if first & 0xf8 == 0xf0 {
            4
        } else {
            return None;
        };
        let mut bytes = vec![first];
        for _ in 1..len {
            match read_byte_raw(50) {
                ReadByte::Byte(b) => bytes.push(b),
                _ => return None,
            }
        }
        std::str::from_utf8(&bytes).ok()?.chars().next()
    }
}

#[cfg(unix)]
struct TermGuard {
    orig: libc::termios,
}

#[cfg(unix)]
fn osc_safe(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && *c != '\u{7}')
        .take(120)
        .collect()
}

#[cfg(unix)]
impl TermGuard {
    fn enter(out: &mut dyn Write, title: &str) -> Option<Self> {
        let orig: libc::termios = unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(libc::STDIN_FILENO, &mut t) != 0 {
                return None;
            }
            let mut raw = t;
            libc::cfmakeraw(&mut raw);
            if libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw) != 0 {
                return None;
            }
            t
        };
        let _ = out.write_all(b"\x1b[?1049h\x1b[?25l");
        let _ = write!(
            out,
            "\x1b]0;{}\x07\x1b]7501;autobuild=idle\x07",
            osc_safe(title)
        );
        let _ = out.flush();
        Some(Self { orig })
    }
}

#[cfg(unix)]
impl Drop for TermGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &self.orig);
        }
        let mut so = std::io::stdout().lock();
        let _ = so.write_all(
            b"\x1b[0m\x1b[?25h\x1b[?1049l\x1b]7501;autobuild=exited\x07\x1b]0;\x07",
        );
        let _ = so.flush();
    }
}

fn color_enabled() -> bool {
    if std::env::var_os("NO_COLOR").is_some() {
        return false;
    }
    if std::env::var("TERM").map(|t| t == "dumb").unwrap_or(false) {
        return false;
    }
    true
}

fn render_runtime(out: &mut dyn Write, frame: &FrameState, color: bool) {
    let (w, h) = (tui::terminal_width(), tui::terminal_height());
    let body = render_frame(frame, w, h, color);
    let marker = if frame.running { "working" } else { "idle" };
    let _ = out.write_all(format!("\x1b]7501;autobuild={marker}\x07").as_bytes());
    let _ = out.write_all(cursor_move_home().as_bytes());
    let _ = out.write_all(body.as_bytes());
    let _ = out.flush();
}

#[cfg(unix)]
struct FsObserver<'a> {
    frame: &'a mut FrameState,
    out: &'a mut dyn Write,
    reader: &'a mut KeyReader,
    approve_all: bool,
    started: std::time::Instant,
    interrupt_requested: bool,
    color: bool,
}

#[cfg(unix)]
impl FsObserver<'_> {
    fn render(&mut self) {
        self.frame.elapsed_ms = self.started.elapsed().as_millis() as u64;
        render_runtime(self.out, self.frame, self.color);
    }

    fn set_approval_sel(&mut self, sel: usize) {
        if let Overlay::Approval { selected, .. } = &mut self.frame.overlay {
            *selected = sel;
        }
    }

    fn poll_key_or_esc(&mut self) -> Key {
        loop {
            if let Some(k) = self.reader.poll_key(-1) {
                return k;
            }
            if self.reader.eof {
                return Key::Esc;
            }
        }
    }
}

#[cfg(unix)]
impl crate::agent::RunObserver for FsObserver<'_> {
    fn approve(&mut self, call: &crate::provider::ToolCall) -> Option<bool> {
        if self.approve_all {
            return Some(true);
        }
        let summary = crate::agent::approval_summary(call);
        self.frame.overlay = Overlay::Approval {
            summary,
            selected: 0,
        };
        self.render();
        let choice;
        loop {
            let key = self.poll_key_or_esc();
            let selected = match &self.frame.overlay {
                Overlay::Approval { selected, .. } => *selected,
                _ => 0,
            };
            match key {
                Key::Up | Key::Char('k') => self.set_approval_sel((selected + 2) % 3),
                Key::Down | Key::Char('j') | Key::Tab => self.set_approval_sel((selected + 1) % 3),
                Key::BackTab => self.set_approval_sel((selected + 2) % 3),
                Key::Char('1') | Key::Char('y') | Key::Char('Y') => {
                    choice = 0;
                    break;
                }
                Key::Char('2') | Key::Char('a') | Key::Char('A') => {
                    choice = 1;
                    break;
                }
                Key::Char('3') | Key::Char('n') | Key::Char('N') | Key::Esc | Key::CtrlC => {
                    choice = 2;
                    break;
                }
                Key::Enter => {
                    choice = selected;
                    break;
                }
                _ => continue,
            }
            self.render();
        }
        self.frame.overlay = Overlay::None;
        self.render();
        match choice {
            0 => Some(true),
            1 => {
                self.approve_all = true;
                Some(true)
            }
            _ => Some(false),
        }
    }

    fn progress(&mut self, event: &str) {
        if let Some(rest) = event.strip_prefix("tool: ") {
            self.frame.live_tool = Some(rest.to_string());
        } else if !event.trim().is_empty() {
            self.frame.live_tool = Some(event.to_string());
        }
        self.render();
    }

    fn tool_hook(&mut self, update: &crate::timeline::ToolHook<'_>) {
        match update.phase {
            "requested" => {
                if let Some(last) = self.frame.plan.last_mut() {
                    if last.state == StepState::Running {
                        last.state = StepState::Done;
                    }
                }
                let label = crate::timeline::tool_action_label(update.tool, update.brief);
                let label = if label.trim().is_empty() {
                    format!("{} {}", update.tool, update.brief)
                } else {
                    label
                };
                self.frame.live_tool = Some(label.clone());
                self.frame.plan.push(PlanStep {
                    label: format!("Tool: {}", eprint_hint(&label, 110)),
                    state: StepState::Running,
                });
                self.render();
            }
            "completed" => {
                let failed = update.outcome == "error";
                if let Some(last) = self.frame.plan.last_mut() {
                    if last.state == StepState::Running {
                        last.state = if failed {
                            StepState::Failed
                        } else {
                            StepState::Done
                        };
                    }
                }
                self.frame.live_tool = None;
                self.render();
            }
            _ => {}
        }
    }

    fn interrupted(&mut self) -> bool {
        if self.interrupt_requested {
            return true;
        }
        loop {
            match self.reader.poll_fresh(0) {
                None => return false,
                Some(Key::Esc) | Some(Key::CtrlC) => {
                    self.interrupt_requested = true;
                    return true;
                }
                Some(k) => self.reader.queue.push_back(k),
            }
        }
    }
}

#[cfg(unix)]
struct RunCtx<'a> {
    cfg: &'a Config,
    frame: FrameState,
    agent: crate::agent::Agent<'a>,
    store: crate::session_store::SessionStore,
    ui: SessionUi,
    reader: KeyReader,
    color: bool,
}

fn key_needs_arg(cmd: &str) -> bool {
    matches!(cmd, "/deep" | "/swarm" | "/goal")
}

#[cfg(unix)]
fn run_turn(ctx: &mut RunCtx<'_>, out: &mut dyn Write, prompt: String) {
    ctx.frame.transcript.push(TranscriptItem::User(prompt.clone()));
    ctx.frame.running = true;
    ctx.frame.elapsed_ms = 0;
    ctx.frame.live_tool = None;
    ctx.frame.plan.clear();
    ctx.frame.notice = None;
    ctx.frame.overlay = Overlay::None;
    ctx.frame.scroll_back = 0;
    ctx.frame.palette_dismissed = false;
    ctx.frame.palette_sel = 0;
    ctx.frame.reasoning_dropped = ctx.agent.provider_reasoning_dropped();
    render_runtime(out, &ctx.frame, ctx.color);
    let agent_prompt = if ctx.ui.plan_mode && !prompt.starts_with('/') {
        format!("Plan first: outline your plan before editing files, then carry it out.\n{prompt}")
    } else {
        prompt.clone()
    };
    let RunCtx {
        cfg,
        frame,
        agent,
        store,
        ui,
        reader,
        color,
    } = ctx;
    let started = std::time::Instant::now();
    let mut obs = FsObserver {
        frame: &mut *frame,
        out: &mut *out,
        reader: &mut *reader,
        approve_all: ui.approve_all,
        started,
        interrupt_requested: false,
        color: *color,
    };
    let result = agent.run_with_observer(&agent_prompt, cfg.auto_approve, Some(&mut obs));
    let approve_all = obs.approve_all;
    drop(obs);
    ui.approve_all = approve_all;
    let events = crate::session::persist_events(agent, &cfg.workspace);
    let _ = store.append("user", &prompt);
    let _ = store.append("assistant", &result.summary);
    let timestamp = events
        .last()
        .map(|e| e.timestamp_ms)
        .unwrap_or_else(now_epoch_ms);
    let items = build_turn_items(&events, &result.summary, result.elapsed_ms, timestamp);
    frame.transcript.extend(items);
    let mut st = crate::progress_ui::state_from_turn(
        &prompt,
        &result.plan,
        &result.summary,
        result.elapsed_ms,
        result.tool_calls,
        result.prompt_tokens,
        result.completion_tokens,
        result.cost_usd,
        &cfg.provider,
        &cfg.model,
        agent.session_turns(),
        cfg.max_turns,
    );
    crate::progress_ui::enrich_from_events(&mut st, &events);
    frame.plan = st.steps;
    frame.elapsed_ms = result.elapsed_ms;
    frame.reasoning_dropped = result.reasoning_dropped || agent.provider_reasoning_dropped();
    frame.running = false;
    frame.live_tool = None;
    if result.summary.starts_with("Cancelled:") {
        frame.notice = Some("interrupted — partial transcript kept".to_string());
    }
    render_runtime(out, frame, *color);
}

#[cfg(unix)]
fn handle_trust_key(ctx: &mut RunCtx<'_>, key: Key, selected: usize) -> bool {
    let mut sel = selected.min(1);
    let mut action: Option<u8> = None;
    match key {
        Key::Up | Key::Char('k') => sel = sel.saturating_sub(1),
        Key::Down | Key::Char('j') | Key::Tab => sel = (sel + 1) % 2,
        Key::Char('1') => {
            sel = 0;
            action = Some(1);
        }
        Key::Char('2') => {
            sel = 1;
            action = Some(2);
        }
        Key::Enter => action = Some((sel + 1) as u8),
        Key::Esc | Key::CtrlC => return true,
        _ => {}
    }
    match action {
        Some(1) => match write_trust_marker(&ctx.cfg.workspace) {
            Ok(()) => {
                ctx.frame.overlay = Overlay::None;
                ctx.frame.notice = None;
            }
            Err(e) => {
                ctx.frame.notice = Some(format!("folder access: {e}"));
                ctx.frame.overlay = Overlay::Trust { selected: 0 };
            }
        },
        Some(2) => return true,
        _ => {
            ctx.frame.overlay = Overlay::Trust { selected: sel };
        }
    }
    false
}

#[cfg(unix)]
fn handle_key(ctx: &mut RunCtx<'_>, out: &mut dyn Write, key: Key) -> bool {
    let overlay = ctx.frame.overlay.clone();
    match overlay {
        Overlay::Trust { selected } => {
            let exit = handle_trust_key(ctx, key, selected);
            if !exit {
                render_runtime(out, &ctx.frame, ctx.color);
            }
            return exit;
        }
        Overlay::Shortcuts => {
            if matches!(key, Key::Esc | Key::Char('?') | Key::Char('q')) {
                ctx.frame.overlay = Overlay::None;
            }
            render_runtime(out, &ctx.frame, ctx.color);
            return false;
        }
        Overlay::Status { .. } => {
            match key {
                Key::Esc | Key::Char('q') => ctx.frame.overlay = Overlay::None,
                Key::Up | Key::Char('k') => {
                    if let Overlay::Status { scroll, .. } = &mut ctx.frame.overlay {
                        *scroll = scroll.saturating_sub(1);
                    }
                }
                Key::Down | Key::Char('j') => {
                    if let Overlay::Status { scroll, .. } = &mut ctx.frame.overlay {
                        *scroll = scroll.saturating_add(1);
                    }
                }
                Key::PageUp => {
                    if let Overlay::Status { scroll, .. } = &mut ctx.frame.overlay {
                        *scroll = scroll.saturating_sub(10);
                    }
                }
                Key::PageDown => {
                    if let Overlay::Status { scroll, .. } = &mut ctx.frame.overlay {
                        *scroll = scroll.saturating_add(10);
                    }
                }
                Key::Home => {
                    if let Overlay::Status { scroll, .. } = &mut ctx.frame.overlay {
                        *scroll = 0;
                    }
                }
                Key::End => {
                    if let Overlay::Status { scroll, .. } = &mut ctx.frame.overlay {
                        *scroll = 100_000;
                    }
                }
                _ => {}
            }
            render_runtime(out, &ctx.frame, ctx.color);
            return false;
        }
        Overlay::Approval { .. } => return false,
        Overlay::None => {}
    }

    let palette_on = palette_active(&ctx.frame);
    let mut exit = false;
    match key {
        Key::CtrlC => {
            if ctx.frame.composer.is_empty() {
                exit = true;
            } else {
                ctx.frame.composer.clear();
                ctx.frame.palette_dismissed = false;
                ctx.frame.palette_sel = 0;
                ctx.frame.notice = None;
            }
        }
        Key::CtrlU => {
            ctx.frame.composer.clear();
            ctx.frame.palette_dismissed = false;
            ctx.frame.palette_sel = 0;
        }
        Key::Esc => {
            if palette_on {
                ctx.frame.palette_dismissed = true;
            } else if !ctx.frame.composer.is_empty() {
                ctx.frame.composer.clear();
            } else {
                exit = true;
            }
        }
        Key::Enter => {
            let input = ctx.frame.composer.trim().to_string();
            if input.is_empty() {
                // ignore
            } else if palette_on {
                let cmds = filtered_commands(&ctx.frame.composer);
                if !cmds.is_empty() {
                    let sel = ctx.frame.palette_sel.min(cmds.len() - 1);
                    let cmd = cmds[sel].0;
                    if key_needs_arg(cmd) {
                        ctx.frame.composer = format!("{cmd} ");
                        ctx.frame.palette_dismissed = true;
                        ctx.frame.palette_sel = 0;
                    } else {
                        ctx.frame.composer.clear();
                        ctx.frame.palette_dismissed = false;
                        ctx.frame.palette_sel = 0;
                        ctx.frame.scroll_back = 0;
                        match execute_command(
                            cmd,
                            ctx.cfg,
                            &mut ctx.agent,
                            &ctx.store,
                            &mut ctx.frame,
                            &mut ctx.ui,
                        ) {
                            CmdOutcome::Exit => exit = true,
                            CmdOutcome::Run(prompt) => run_turn(ctx, out, prompt),
                            CmdOutcome::Continue => {}
                        }
                    }
                } else {
                    ctx.frame.composer.clear();
                    ctx.frame.palette_dismissed = false;
                    ctx.frame.palette_sel = 0;
                    match execute_command(
                        &input,
                        ctx.cfg,
                        &mut ctx.agent,
                        &ctx.store,
                        &mut ctx.frame,
                        &mut ctx.ui,
                    ) {
                        CmdOutcome::Exit => exit = true,
                        CmdOutcome::Run(prompt) => run_turn(ctx, out, prompt),
                        CmdOutcome::Continue => {}
                    }
                }
            } else {
                ctx.frame.composer.clear();
                ctx.frame.palette_dismissed = false;
                ctx.frame.palette_sel = 0;
                ctx.frame.scroll_back = 0;
                if input.starts_with('/') {
                    match execute_command(
                        &input,
                        ctx.cfg,
                        &mut ctx.agent,
                        &ctx.store,
                        &mut ctx.frame,
                        &mut ctx.ui,
                    ) {
                        CmdOutcome::Continue => {}
                        CmdOutcome::Exit => exit = true,
                        CmdOutcome::Run(prompt) => run_turn(ctx, out, prompt),
                    }
                } else {
                    run_turn(ctx, out, input);
                }
            }
        }
        Key::Backspace => {
            ctx.frame.composer.pop();
            ctx.frame.palette_dismissed = false;
            ctx.frame.palette_sel = 0;
        }
        Key::Tab => {
            if palette_on {
                let cmds = filtered_commands(&ctx.frame.composer);
                if !cmds.is_empty() {
                    let sel = ctx.frame.palette_sel.min(cmds.len() - 1);
                    let cmd = cmds[sel].0;
                    ctx.frame.composer = if key_needs_arg(cmd) {
                        format!("{cmd} ")
                    } else {
                        cmd.to_string()
                    };
                    ctx.frame.palette_dismissed = true;
                    ctx.frame.palette_sel = 0;
                }
            }
        }
        Key::BackTab => {
            if palette_on {
                let cmds = filtered_commands(&ctx.frame.composer);
                if !cmds.is_empty() {
                    let len = cmds.len();
                    ctx.frame.palette_sel = (ctx.frame.palette_sel.min(len - 1) + len - 1) % len;
                }
            }
        }
        Key::Up => {
            if palette_on {
                let cmds = filtered_commands(&ctx.frame.composer);
                if !cmds.is_empty() {
                    let len = cmds.len();
                    ctx.frame.palette_sel = ctx.frame.palette_sel.min(len - 1).saturating_sub(1);
                }
            } else {
                ctx.frame.scroll_back = ctx.frame.scroll_back.saturating_add(1);
            }
        }
        Key::Down => {
            if palette_on {
                let cmds = filtered_commands(&ctx.frame.composer);
                if !cmds.is_empty() {
                    let len = cmds.len();
                    let sel = ctx.frame.palette_sel.min(len - 1);
                    ctx.frame.palette_sel = (sel + 1).min(len - 1);
                }
            } else {
                ctx.frame.scroll_back = ctx.frame.scroll_back.saturating_sub(1);
            }
        }
        Key::PageUp => ctx.frame.scroll_back = ctx.frame.scroll_back.saturating_add(10),
        Key::PageDown => ctx.frame.scroll_back = ctx.frame.scroll_back.saturating_sub(10),
        Key::Home => ctx.frame.scroll_back = 100_000,
        Key::End => ctx.frame.scroll_back = 0,
        Key::Char(c) => {
            if c == '\u{0}' {
                // ignored control / unrecognized sequence
            } else if c == '?' && ctx.frame.composer.is_empty() && ctx.frame.overlay == Overlay::None {
                ctx.frame.overlay = Overlay::Shortcuts;
            } else if !c.is_control() {
                ctx.frame.composer.push(c);
                ctx.frame.palette_dismissed = false;
                ctx.frame.palette_sel = 0;
            }
        }
        Key::Left | Key::Right => {}
    }
    if !exit {
        render_runtime(out, &ctx.frame, ctx.color);
    }
    exit
}

/// Interactive full-screen session. Refuses honestly off-TTY.
pub fn run(cfg: &Config) {
    use std::io::IsTerminal as _;
    let mut out = std::io::stdout().lock();
    if !std::io::stdout().is_terminal() || !std::io::stdin().is_terminal() {
        let _ = writeln!(
            out,
            "fullscreen requires a terminal (stdin and stdout must both be TTYs; use --tui for framed piped sessions)"
        );
        return;
    }
    #[cfg(not(unix))]
    {
        let _ = writeln!(out, "fullscreen is currently supported on unix terminals");
    }
    #[cfg(unix)]
    run_unix(cfg, &mut out);
}

#[cfg(unix)]
fn run_unix(cfg: &Config, out: &mut impl Write) {
    let title = format!(
        "Autobuild — {}",
        cfg.workspace
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("workspace")
    );
    let Some(_guard) = TermGuard::enter(&mut *out, &title) else {
        let _ = writeln!(out, "fullscreen: cannot enter raw mode on this terminal");
        return;
    };
    let store = crate::session_store::SessionStore::new(&cfg.workspace);
    let mut agent = crate::agent::Agent::new(cfg);
    let restored = crate::session::seed_from_store(&mut agent, &store);
    let mut frame = FrameState::from_config(cfg);
    let mut ui = SessionUi {
        restored,
        ..Default::default()
    };
    if restored > 0 {
        let pairs = store.load_recent(12);
        for (role, content) in pairs {
            match role.as_str() {
                "user" => frame.transcript.push(TranscriptItem::User(content)),
                "assistant" => {
                    let (body, error, cancelled) = split_summary(&content, false);
                    if !body.is_empty() {
                        frame.transcript.push(TranscriptItem::Assistant {
                            text: body,
                            error,
                            cancelled,
                        });
                    }
                }
                _ => {}
            }
        }
        frame.notice = Some(format!(
            "resumed {restored} recent turn(s) from .autobuild/sessions/session.jsonl"
        ));
    }
    if !trust_marker_present(&cfg.workspace) {
        frame.overlay = Overlay::Trust { selected: 0 };
    }
    let mut ctx = RunCtx {
        cfg,
        frame,
        agent,
        store,
        ui,
        reader: KeyReader::new(),
        color: color_enabled(),
    };
    let out_dyn: &mut dyn Write = out;
    render_runtime(out_dyn, &ctx.frame, ctx.color);
    loop {
        match ctx.reader.poll_key(200) {
            Some(key) => {
                if handle_key(&mut ctx, out_dyn, key) {
                    break;
                }
            }
            None => {
                if ctx.reader.eof {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{Event, EventKind};
    use crate::timeline::{DiffLine, FileEdit, ToolActivity};

    fn strip_ansi(s: &str) -> String {
        let mut out = String::new();
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                if chars.peek() == Some(&'[') {
                    chars.next();
                    while let Some(x) = chars.next() {
                        if x.is_ascii_alphabetic() {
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

    fn sample_edit() -> FileEdit {
        FileEdit {
            path: "src/a.rs".into(),
            adds: 2,
            dels: 1,
            created: false,
            deleted: false,
            diff: vec![
                DiffLine { kind: '-', text: "old line".into() },
                DiffLine { kind: '+', text: "new line".into() },
                DiffLine { kind: '+', text: "extra".into() },
            ],
            truncated: false,
        }
    }

    fn sample_state() -> FrameState {
        let activity = ToolActivity {
            call_id: "c1".into(),
            tool: "edit_file".into(),
            brief: "path=src/a.rs".into(),
            outcome: "ok".into(),
            detail: "ok".into(),
            edits: vec![sample_edit()],
        };
        FrameState {
            version: "0.3.0".into(),
            provider: "http".into(),
            model: "zenkry/default".into(),
            cwd: "~/autobuild-demo".into(),
            shell_allowed: false,
            transcript: vec![
                TranscriptItem::User("fix the login bug".into()),
                TranscriptItem::Tool(activity),
                TranscriptItem::Verify { label: "cargo test".into() },
                TranscriptItem::Assistant {
                    text: "Fixed the login flow.".into(),
                    error: false,
                    cancelled: false,
                },
                TranscriptItem::Divider {
                    elapsed_ms: 84_000,
                    timestamp_ms: 0,
                },
            ],
            running: false,
            elapsed_ms: 84_000,
            live_tool: None,
            plan: vec![PlanStep { label: "read auth".into(), state: StepState::Done }],
            composer: String::new(),
            notice: None,
            overlay: Overlay::None,
            scroll_back: 0,
            palette_sel: 0,
            palette_dismissed: false,
            tick: 0,
            goal: None,
            plan_mode: false,
            reasoning_dropped: false,
            verify_command: "cargo test".into(),
            auto_approve: false,
            endpoint: "https://llm.zenkry.co.zw/v1/chat/completions".into(),
        }
    }

    fn cells_of(s: &str) -> usize {
        s.chars().map(cell_width).sum()
    }

    fn assert_exact_grid(out: &str, w: usize, h: usize) {
        let lines: Vec<&str> = out.split("\r\n").collect();
        assert_eq!(lines.len(), h, "height mismatch at {w}x{h}");
        for line in &lines {
            assert_eq!(cells_of(line), w, "width mismatch at {w}x{h}: {line:?}");
            assert!(!line.contains('\x07'), "raw BEL leaked: {line:?}");
        }
    }

    #[test]
    fn frame_exact_geometry_and_codex_tokens() {
        let st = sample_state();
        let out = render_frame(&st, 100, 34, true);
        assert_exact_grid(&strip_ansi(&out), 100, 34);
        let plain = strip_ansi(&out);
        for needle in [
            ">_ Autobuild (v0.3.0)",
            "~/autobuild-demo",
            "⢀⣤⣤⣤⣤⣤⡀",
            "fix the login bug",
            "Edited src/a.rs (+2 -1)",
            "Updated plan",
            "✓ Verified cargo test",
            "Fixed the login flow.",
            "Worked for 1m 24s •",
            "zenkry/default · ~/autobuild-demo",
            "for agents",
            "? for shortcuts",
            "Ask Autobuild to do anything",
        ] {
            assert!(plain.contains(needle), "missing {needle:?} in:\n{plain}");
        }
        for code in [
            "38;5;75",
            "48;5;238",
            "48;2;33;58;43",
            "48;2;74;34;29",
            "38;5;223",
            "38;5;151",
            "38;5;244",
        ] {
            assert!(out.contains(code), "missing SGR {code:?} in:\n{out}");
        }
        // Narrow terminal drops the braille mark but keeps the layout.
        let narrow = strip_ansi(&render_frame(&st, 60, 24, true));
        assert!(!narrow.contains("⢀⣤"));
        assert!(narrow.contains(">_ Autobuild (v0.3.0)"));
    }

    #[test]
    fn plain_mode_strips_controls_and_wide_text_stays_in_grid() {
        let mut st = sample_state();
        st.composer = "evil\u{1b}[2Jx\u{7}".into();
        st.notice = Some("note\u{1b}[31mred".into());
        st.transcript.push(TranscriptItem::User("日本語のテスト very long text that wraps across the narrow terminal width 60 definitely more words".into()));
        let out = render_frame(&st, 60, 24, false);
        assert!(!out.contains('\x1b'), "plain output had ESC: {out:?}");
        assert!(!out.contains('\x07'));
        assert_exact_grid(&out, 60, 24);
        assert!(out.contains("Ask Autobuild") || out.contains("evil") || out.contains("x"));

        let colored = render_frame(&st, 60, 24, true);
        let stripped = strip_ansi(&colored);
        assert!(!stripped.contains("\u{1b}[2J"));
        assert_exact_grid(&stripped, 60, 24);
        let lines: Vec<&str> = stripped.split("\r\n").collect();
        assert!(lines.iter().all(|l| cells_of(l) == 60));
    }

    fn ev(kind: EventKind, msg: &str, tool: &str, outcome: &str, id: &str, edits: &str) -> Event {
        let mut e = Event::new(1, 1, kind, "test", msg);
        e.data.insert("tool".into(), tool.into());
        e.data.insert("call_id".into(), id.into());
        if !outcome.is_empty() {
            e.data.insert("outcome".into(), outcome.into());
        }
        if !edits.is_empty() {
            e.data.insert("edits_json".into(), edits.into());
        }
        e
    }

    #[test]
    fn tool_cells_and_evidence_only_when_recorded() {
        let js = crate::timeline::edits_to_json(&[sample_edit()]);
        let events = vec![
            ev(EventKind::ToolRequested, "path=src/a.rs", "edit_file", "", "c1", ""),
            ev(EventKind::ToolCompleted, "ok edited", "edit_file", "ok", "c1", &js),
            ev(EventKind::ToolRequested, "path=missing", "read_file", "", "c2", ""),
            ev(EventKind::ToolCompleted, "ERROR missing", "read_file", "error", "c2", ""),
            ev(EventKind::EvidenceRecorded, "cargo test", "verify", "", "v1", ""),
        ];
        let items = build_turn_items(&events, "Provider (http / model): Done.\nVerified: `cargo test` passed.", 84_000, 0);
        let mut st = sample_state();
        st.transcript = vec![TranscriptItem::User("fix".into())];
        st.transcript.extend(items);
        let plain = strip_ansi(&render_frame(&st, 100, 40, true));
        assert!(plain.contains("Edited src/a.rs (+2 -1)"), "{plain}");
        assert!(plain.contains("+new line"), "{plain}");
        assert!(plain.contains("-old line"), "{plain}");
        assert!(plain.contains("Read missing"), "{plain}");
        assert!(plain.contains("✘ Read missing"), "{plain}");
        assert!(plain.contains("✓ Verified cargo test"), "{plain}");
        assert!(plain.contains("Done."), "{plain}");
        assert!(!plain.contains("Provider (http / model)"), "{plain}");
        assert!(plain.contains("Worked for 1m 24s •"), "{plain}");

        let no_evidence = vec![ev(EventKind::ToolRequested, "path=a", "read_file", "", "c9", ""), ev(EventKind::ToolCompleted, "ok", "read_file", "ok", "c9", "")];
        let items2 = build_turn_items(&no_evidence, "Provider (http / x): plain answer", 2_000, 0);
        let mut st2 = sample_state();
        st2.transcript = items2;
        let plain2 = strip_ansi(&render_frame(&st2, 100, 30, true));
        assert!(plain2.contains("Read a"), "{plain2}");
        assert!(!plain2.contains("Verified"), "{plain2}");
        let items3 = build_turn_items(&[], "answer\nVerified: NOT RUN - no consent.", 1_000, 0);
        let mut st3 = sample_state();
        st3.transcript = items3;
        let plain3 = strip_ansi(&render_frame(&st3, 100, 24, true));
        assert!(!plain3.contains("✓ Verified"), "{plain3}");
        let items4 = build_turn_items(&[], "answer\nVerified: `cargo test` passed.", 1_000, 0);
        let mut st4 = sample_state();
        st4.transcript = items4;
        let plain4 = strip_ansi(&render_frame(&st4, 100, 24, true));
        assert!(plain4.contains("✓ Verified cargo test"), "{plain4}");
    }

    #[test]
    fn palette_live_plan_and_scrollback() {
        let mut st = sample_state();
        st.transcript.clear();
        st.plan.clear();
        st.composer = "/sta".into();
        let plain = strip_ansi(&render_frame(&st, 100, 34, false));
        assert!(plain.contains("/status"), "{plain}");
        assert!(plain.contains("show current session configuration and usage"), "{plain}");
        assert!(plain.contains("› /sta▌"), "{plain}");
        assert_eq!(palette_rows("/s").iter().map(|c| c.0).collect::<Vec<_>>(), vec!["/status", "/swarm"]);
        st.composer = "/".into();
        let plain_all = strip_ansi(&render_frame(&st, 100, 34, false));
        assert!(plain_all.contains("more commands"), "{plain_all}");

        st.composer.clear();
        st.running = true;
        st.elapsed_ms = 3_000;
        st.live_tool = Some("edit_file src/a.rs".into());
        st.plan = vec![
            PlanStep { label: "read auth".into(), state: StepState::Done },
            PlanStep { label: "edit token".into(), state: StepState::Running },
            PlanStep { label: "test".into(), state: StepState::Pending },
        ];
        let live = strip_ansi(&render_frame(&st, 100, 34, false));
        assert!(live.contains("• Working (3s • esc to interrupt)"), "{live}");
        assert!(live.contains("└ edit_file src/a.rs"), "{live}");
        assert!(live.contains("Updated plan"), "{live}");
        assert!(live.contains("✓ read auth"), "{live}");
        assert!(live.contains("▶ edit token"), "{live}");
        assert!(live.contains("○ test"), "{live}");

        st.running = false;
        st.plan.clear();
        st.transcript = (0..40).map(|i| TranscriptItem::Assistant { text: format!("line {i}"), error: false, cancelled: false }).collect();
        let newest = strip_ansi(&render_frame(&st, 80, 14, false));
        assert!(newest.contains("earlier lines"), "{newest}");
        st.scroll_back = 100_000;
        let oldest = strip_ansi(&render_frame(&st, 80, 14, false));
        assert!(oldest.contains(">_ Autobuild"), "{oldest}");
        assert!(oldest.contains("later lines"), "{oldest}");
    }

    #[test]
    fn overlays_match_codex_hierarchy() {
        let mut st = sample_state();
        st.overlay = Overlay::Shortcuts;
        let plain = strip_ansi(&render_frame(&st, 100, 30, true));
        for needle in [
            "Keyboard shortcuts",
            "Compose",
            "Session",
            "Commands",
            "Mention files",
            "Agents (empty prompt)",
            "Transcript (open first)",
            "? / esc close",
        ] {
            assert!(plain.contains(needle), "missing {needle:?}:\n{plain}");
        }
        let small = strip_ansi(&render_frame(&st, 60, 12, false));
        assert!(small.contains("resize to see all"), "{small}");
        assert!(small.contains("? / esc close"), "{small}");

        st.overlay = Overlay::Status {
            title: "Status".into(),
            lines: (0..50).map(|i| format!("fact {i}")).collect(),
            scroll: 0,
        };
        let page = strip_ansi(&render_frame(&st, 80, 20, false));
        assert!(page.contains("Status"), "{page}");
        assert!(page.contains("fact 0"), "{page}");
        assert!(page.contains("esc close"), "{page}");
        assert!(page.contains("of 50"), "{page}");
        st.overlay = Overlay::Status {
            title: "Status".into(),
            lines: (0..50).map(|i| format!("fact {i}")).collect(),
            scroll: 100_000,
        };
        let end = strip_ansi(&render_frame(&st, 80, 20, false));
        assert!(end.contains("fact 49"), "{end}");

        st.overlay = Overlay::Approval {
            summary: "edit_file path=src/a.rs".into(),
            selected: 0,
        };
        let appr = strip_ansi(&render_frame(&st, 100, 24, true));
        for needle in [
            "Allow",
            "edit_file path=src/a.rs",
            "1. Yes, just this once (y)",
            "2. Yes, always for this session (a)",
            "3. No, tell Autobuild what to do differently (esc)",
            "Press enter to confirm or esc to cancel",
        ] {
            assert!(appr.contains(&needle), "missing {needle:?}:\n{appr}");
        }
        st.overlay = Overlay::Trust { selected: 0 };
        let trust = strip_ansi(&render_frame(&st, 100, 24, false));
        for needle in [
            "Folder access",
            "Trust and continue",
            "Back to Agent Command Center",
            "enter continue",
        ] {
            assert!(trust.contains(needle), "missing {needle:?}:\n{trust}");
        }
    }

    #[test]
    fn trust_marker_and_formatting_helpers() {
        assert_eq!(fmt_worked(84_000), "Worked for 1m 24s");
        assert_eq!(fmt_worked(2_000), "Worked for 2s");
        assert_eq!(fmt_worked(500), "Worked for 0.5s");
        let dir = std::env::temp_dir().join(format!("ab-fs-trust-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!trust_marker_present(&dir));
        write_trust_marker(&dir).unwrap();
        assert!(trust_marker_present(&dir));
        let _ = std::fs::remove_dir_all(&dir);

        #[cfg(unix)]
        {
            let dir2 = std::env::temp_dir().join(format!("ab-fs-trust-link-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir2);
            std::fs::create_dir_all(&dir2).unwrap();
            let target = std::env::temp_dir().join(format!("ab-fs-trust-target-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&target);
            std::fs::create_dir_all(&target).unwrap();
            std::os::unix::fs::symlink(&target, dir2.join(".autobuild")).unwrap();
            assert!(write_trust_marker(&dir2).is_err());
            assert!(!target.join("trust.json").exists());
            let _ = std::fs::remove_dir_all(&dir2);
            let _ = std::fs::remove_dir_all(&target);
        }
    }

    #[test]
    fn split_summary_strips_wrappers_and_verified_evidence() {
        let (body, err, cancelled) = split_summary("Provider (http / m): Hello\nVerified: `cargo test` passed.", true);
        assert_eq!(body, "Hello");
        assert!(!err && !cancelled);
        let (body2, err2, cancelled2) = split_summary("Local provider (mock / m): hi", false);
        assert_eq!(body2, "hi");
        assert!(!err2 && !cancelled2);
        let (_b, err3, cancelled3) = split_summary("Provider error: 503", false);
        assert!(err3 && !cancelled3);
        let (_b, err4, cancelled4) = split_summary("Cancelled: interrupted by user.", false);
        assert!(!err4 && cancelled4);
    }

    fn tmp_workspace(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ab-fs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn command_dispatch_backed_by_runtime_state() {
        let ws = tmp_workspace("cmds");
        let mut cfg = Config::default();
        cfg.workspace = ws.clone();
        cfg.provider = "mock".into();
        cfg.model = "mock-test".into();
        cfg.endpoint = "https://user:pass@example.test/v1".into();
        cfg.max_turns = 7;
        let mut agent = crate::agent::Agent::new(&cfg);
        let store = crate::session_store::SessionStore::new(&ws);
        let mut frame = FrameState::from_config(&cfg);
        let mut ui = SessionUi::default();

        execute_command("/status", &cfg, &mut agent, &store, &mut frame, &mut ui);
        match &frame.overlay {
            Overlay::Status { title, lines, .. } => {
                assert_eq!(title, "Status");
                let joined = lines.join("\n");
                for needle in ["model:", "provider:", "endpoint:", "directory:", "shell:", "verify:", "plan steps:", "goal:", "session store:", "event store:", "undo:", "repo-map:", "tools:"] {
                    assert!(joined.contains(needle), "missing {needle:?} in:\n{joined}");
                }
                assert!(!joined.contains("user:pass"), "endpoint credentials leaked: {joined}");
            }
            other => panic!("expected status overlay, got {other:?}"),
        }

        execute_command("/plan", &cfg, &mut agent, &store, &mut frame, &mut ui);
        assert!(ui.plan_mode);
        assert!(frame.notice.as_deref().unwrap_or("").contains("plan mode on"));
        execute_command("/goal", &cfg, &mut agent, &store, &mut frame, &mut ui);
        assert!(frame.notice.as_deref().unwrap_or("").contains("none set"));
        execute_command("/goal ship it", &cfg, &mut agent, &store, &mut frame, &mut ui);
        assert_eq!(ui.goal.as_deref(), Some("ship it"));
        assert!(frame.notice.as_deref().unwrap_or("").contains("goal set: ship it"));

        execute_command("/init", &cfg, &mut agent, &store, &mut frame, &mut ui);
        assert!(ws.join(".autobuild").join("repo-map.md").is_file());
        assert!(frame.notice.as_deref().unwrap_or("").contains("repo-map: wrote"));

        execute_command("/model", &cfg, &mut agent, &store, &mut frame, &mut ui);
        assert!(frame.notice.as_deref().unwrap_or("").contains("mock-test"));
        execute_command("/permissions", &cfg, &mut agent, &store, &mut frame, &mut ui);
        assert!(matches!(frame.overlay, Overlay::Status { ref title, .. } if title == "Permissions"));
        execute_command("/tools", &cfg, &mut agent, &store, &mut frame, &mut ui);
        match &frame.overlay {
            Overlay::Status { lines, .. } => assert!(lines.iter().any(|l| l.contains("read_file"))),
            other => panic!("expected tools overlay, got {other:?}"),
        }
        execute_command("/doctor", &cfg, &mut agent, &store, &mut frame, &mut ui);
        assert!(matches!(frame.overlay, Overlay::Status { ref title, .. } if title == "Doctor"));
        execute_command("/usage", &cfg, &mut agent, &store, &mut frame, &mut ui);
        assert!(matches!(frame.overlay, Overlay::Status { ref title, .. } if title == "Usage"));
        execute_command("/undo", &cfg, &mut agent, &store, &mut frame, &mut ui);
        assert!(frame.notice.as_deref().unwrap_or("").contains("nothing to undo"));
        execute_command("/nope", &cfg, &mut agent, &store, &mut frame, &mut ui);
        assert!(frame.notice.as_deref().unwrap_or("").contains("unknown command /nope"));
        assert_eq!(execute_command("/deep", &cfg, &mut agent, &store, &mut frame, &mut ui), CmdOutcome::Continue);
        assert!(frame.notice.as_deref().unwrap_or("").contains("usage: /deep <task>"));
        assert_eq!(execute_command("/deep survey auth", &cfg, &mut agent, &store, &mut frame, &mut ui), CmdOutcome::Run("/deep survey auth".into()));
        assert_eq!(execute_command("/swarm split work", &cfg, &mut agent, &store, &mut frame, &mut ui), CmdOutcome::Run("/swarm split work".into()));
        assert_eq!(execute_command("/exit", &cfg, &mut agent, &store, &mut frame, &mut ui), CmdOutcome::Exit);
        execute_command("/status extra", &cfg, &mut agent, &store, &mut frame, &mut ui);
        assert!(frame.notice.as_deref().unwrap_or("").contains("takes no arguments"));

        frame.transcript.push(TranscriptItem::User("old".into()));
        let _ = store.append("user", "old");
        execute_command("/clear", &cfg, &mut agent, &store, &mut frame, &mut ui);
        assert!(frame.transcript.is_empty());
        assert!(!store.path.exists());
        let _ = std::fs::remove_dir_all(&ws);
    }
}
