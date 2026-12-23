//! Web UI server for the Codex-style browser app (`autobuild web`).
//!
//! Stdlib HTTP/1.1 on a loopback bind by default
//! (`AUTOBUILD_WEB_ADDR`/`AUTOBUILD_WEB_PORT` override; non-loopback
//! requires `AUTOBUILD_WEB_TOKEN`, compared against the
//! `X-Autobuild-Token` header). `GET /` is ungated and serves the
//! embedded app; every `/api/*` route is token-gated when a token is
//! configured.
//!
//! State contract (backwards compatible + additive, see
//! `docs/CODEX_CLONE_SPEC.md`): existing keys (`provider`, `model`,
//! `workspace`, `shell_allowed`, `turns_total`, `state`, `turns`,
//! `events`) are kept and extended with `rev`, `running`,
//! `active_prompt`, `active_elapsed_ms`, `active`, `version`,
//! `verify_command`, `auto_approve`; each turn carries real durations,
//! usage, tool activity, captured diff previews, verification evidence,
//! plan lines and a `restored` flag for turns loaded from the on-disk
//! session store.
//!
//! `POST /api/prompt` stays synchronous for the requesting client but
//! releases the state mutex while the agent runs; live observers update
//! `active`/`rev` so concurrent `GET /api/state` polls see real work.
//! A second concurrent prompt gets `409 {"error":"turn already running"}`.
//! `POST /api/new` clears turns/events and the session store.

use crate::config::Config;
use crate::json::Json;
use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const INDEX_HTML: &str = include_str!("../assets/webui.html");

fn jpush(arr: &mut Json, v: Json) {
    if let Json::Array(a) = arr {
        a.push(v);
    }
}

const MAX_REQUEST_BYTES: usize = 64 * 1024;
const MAX_EVENTS_KEPT: usize = 200;
const MAX_TURNS_KEPT: usize = 50;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub struct TurnRecord {
    pub prompt: String,
    pub summary: String,
    pub elapsed_ms: u64,
    pub tool_calls: usize,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cost_usd: f64,
    pub timestamp_ms: u128,
    pub activity: Vec<crate::timeline::ToolActivity>,
    pub edits: Vec<crate::timeline::FileEdit>,
    pub verify: Option<(String, bool)>,
    pub plan: Vec<String>,
    pub restored: bool,
}

impl TurnRecord {
    pub fn to_json(&self) -> Json {
        let mut o = Json::object();
        o.insert("prompt", Json::str(self.prompt.clone()));
        o.insert("summary", Json::str(self.summary.clone()));
        o.insert("elapsed_ms", Json::num(self.elapsed_ms));
        o.insert("tool_calls", Json::num(self.tool_calls));
        o.insert("prompt_tokens", Json::num(self.prompt_tokens));
        o.insert("completion_tokens", Json::num(self.completion_tokens));
        o.insert("cost_usd", Json::num(format!("{:.6}", self.cost_usd)));
        o.insert("timestamp_ms", Json::num(self.timestamp_ms));
        let mut activity = Json::array();
        for a in &self.activity {
            jpush(&mut activity, a.to_json());
        }
        o.insert("activity", activity);
        let mut edits = Json::array();
        for e in &self.edits {
            jpush(&mut edits, e.to_json());
        }
        o.insert("edits", edits);
        match &self.verify {
            Some((label, passed)) => {
                let mut v = Json::object();
                v.insert("label", Json::str(label.clone()));
                v.insert("passed", Json::bool(*passed));
                o.insert("verify", v);
            }
            None => {
                o.insert("verify", Json::str(""));
            }
        }
        let mut plan = Json::array();
        for line in &self.plan {
            jpush(&mut plan, Json::str(line.clone()));
        }
        o.insert("plan", plan);
        o.insert("restored", Json::bool(self.restored));
        o
    }
}

#[derive(Debug)]
struct ActiveLive {
    prompt: String,
    started: Instant,
    live_tool: String,
    progress: Vec<crate::progress_ui::PlanStep>,
}

#[derive(Debug)]
pub struct ServerState {
    cfg: Config,
    turns: Vec<TurnRecord>,
    events: Vec<Json>,
    last_state: crate::progress_ui::ProgressState,
    turns_total: usize,
    rev: u64,
    running: bool,
    active: Option<ActiveLive>,
}

fn step_state_name(state: crate::progress_ui::StepState) -> &'static str {
    use crate::progress_ui::StepState;
    match state {
        StepState::Done => "done",
        StepState::Running => "running",
        StepState::Pending => "pending",
        StepState::Failed => "failed",
        StepState::Blocked => "blocked",
    }
}

fn normalize_verify_label(label: &str) -> String {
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

fn default_progress(cfg: &Config) -> crate::progress_ui::ProgressState {
    crate::progress_ui::ProgressState {
        provider: cfg.provider.clone(),
        model: cfg.model.clone(),
        max_turns: cfg.max_turns,
        ..Default::default()
    }
}

impl ServerState {
    pub fn new(cfg: Config) -> Self {
        let mut st = Self {
            cfg: cfg.clone(),
            turns: Vec::new(),
            events: Vec::new(),
            last_state: default_progress(&cfg),
            turns_total: 0,
            rev: 0,
            running: false,
            active: None,
        };
        st.restore_turns();
        if !st.turns.is_empty() {
            st.rev = 1;
        }
        st
    }

    fn restore_turns(&mut self) {
        let store = crate::session_store::SessionStore::new(&self.cfg.workspace);
        if store.blocked() {
            return;
        }
        let entries = store.load_recent(MAX_TURNS_KEPT * 2);
        let mut restored: Vec<TurnRecord> = Vec::new();
        let mut i = 0usize;
        while i < entries.len() {
            let (role, content) = &entries[i];
            if role == "user" {
                let mut summary = String::new();
                if i + 1 < entries.len() && entries[i + 1].0 == "assistant" {
                    summary = entries[i + 1].1.clone();
                    i += 1;
                }
                let verify = crate::timeline::verify_from_events(&[], &summary).map(|(l, p)| {
                    (normalize_verify_label(&l), p)
                });
                restored.push(TurnRecord {
                    prompt: content.clone(),
                    summary,
                    elapsed_ms: 0,
                    tool_calls: 0,
                    prompt_tokens: 0,
                    completion_tokens: 0,
                    cost_usd: 0.0,
                    timestamp_ms: 0,
                    activity: Vec::new(),
                    edits: Vec::new(),
                    verify,
                    plan: Vec::new(),
                    restored: true,
                });
            }
            i += 1;
        }
        if restored.len() > MAX_TURNS_KEPT {
            let drop = restored.len() - MAX_TURNS_KEPT;
            restored.drain(0..drop);
        }
        self.turns = restored;
    }

    /// Mark a turn as running (called with the mutex held; released
    /// immediately afterwards so observers/polls can proceed).
    fn begin_prompt(&mut self, prompt: &str) -> bool {
        if self.running {
            return false;
        }
        self.running = true;
        self.active = Some(ActiveLive {
            prompt: prompt.to_string(),
            started: Instant::now(),
            live_tool: String::new(),
            progress: vec![crate::progress_ui::PlanStep {
                label: format!("Understand: {}", prompt.trim()),
                state: crate::progress_ui::StepState::Running,
            }],
        });
        self.rev = self.rev.wrapping_add(1);
        true
    }

    fn finish_prompt(
        &mut self,
        turn: TurnRecord,
        events: &[crate::events::Event],
        turns_total: usize,
        last_state: crate::progress_ui::ProgressState,
    ) {
        for ev in events {
            if let Ok(j) = Json::parse(&ev.to_json()) {
                self.events.push(j);
            }
        }
        if self.events.len() > MAX_EVENTS_KEPT {
            let drop = self.events.len() - MAX_EVENTS_KEPT;
            self.events.drain(0..drop);
        }
        self.last_state = last_state;
        self.turns_total = turns_total;
        self.turns.push(turn);
        if self.turns.len() > MAX_TURNS_KEPT {
            let drop = self.turns.len() - MAX_TURNS_KEPT;
            self.turns.drain(0..drop);
        }
        self.running = false;
        self.active = None;
        self.rev = self.rev.wrapping_add(1);
    }

    fn reset_conversation(&mut self) {
        self.turns.clear();
        self.events.clear();
        self.last_state = default_progress(&self.cfg);
        self.turns_total = 0;
        self.active = None;
        self.running = false;
        self.rev = self.rev.wrapping_add(1);
    }

    pub fn state_json(&self) -> Json {
        let mut root = Json::object();
        root.insert("provider", Json::str(self.cfg.provider.clone()));
        root.insert("model", Json::str(self.cfg.model.clone()));
        root.insert(
            "workspace",
            Json::str(self.cfg.workspace.display().to_string()),
        );
        root.insert("shell_allowed", Json::bool(self.cfg.allow_shell));
        root.insert("turns_total", Json::num(self.turns_total));
        root.insert("state", progress_state_json(&self.last_state));
        let mut turns = Json::array();
        for t in &self.turns {
            jpush(&mut turns, t.to_json());
        }
        root.insert("turns", turns);
        let mut evs = Json::array();
        for e in self.events.iter().rev().take(100) {
            jpush(&mut evs, e.clone());
        }
        root.insert("events", evs);
        root.insert("rev", Json::num(self.rev));
        root.insert("running", Json::bool(self.running));
        let (active_prompt, active_elapsed) = match &self.active {
            Some(a) => (
                a.prompt.clone(),
                a.started.elapsed().as_millis() as u64,
            ),
            None => (String::new(), 0),
        };
        root.insert("active_prompt", Json::str(active_prompt));
        root.insert("active_elapsed_ms", Json::num(active_elapsed));
        match &self.active {
            Some(a) => {
                let mut ao = Json::object();
                ao.insert("prompt", Json::str(a.prompt.clone()));
                ao.insert(
                    "elapsed_ms",
                    Json::num(a.started.elapsed().as_millis() as u64),
                );
                ao.insert("live_tool", Json::str(a.live_tool.clone()));
                let mut steps = Json::array();
                for s in &a.progress {
                    let mut so = Json::object();
                    so.insert("label", Json::str(s.label.clone()));
                    so.insert("state", Json::str(step_state_name(s.state)));
                    jpush(&mut steps, so);
                }
                ao.insert("progress", steps);
                root.insert("active", ao);
            }
            None => {
                root.insert("active", Json::Null);
            }
        }
        root.insert("version", Json::str(VERSION));
        root.insert("verify_command", Json::str(self.cfg.verify_command.clone()));
        root.insert("auto_approve", Json::bool(self.cfg.auto_approve));
        root
    }
}

/// Serialize the shared progress state (single shape for TUI + web).
pub fn progress_state_json(p: &crate::progress_ui::ProgressState) -> Json {
    use crate::progress_ui::StepState;
    let mut o = Json::object();
    o.insert("goal", Json::str(p.goal.clone()));
    o.insert("provider", Json::str(p.provider.clone()));
    o.insert("model", Json::str(p.model.clone()));
    o.insert("turn", Json::num(p.turn));
    o.insert("max_turns", Json::num(p.max_turns));
    o.insert("tool_calls", Json::num(p.tool_calls));
    o.insert("prompt_tokens", Json::num(p.prompt_tokens));
    o.insert("completion_tokens", Json::num(p.completion_tokens));
    o.insert("cost_usd", Json::num(format!("{:.6}", p.cost_usd)));
    o.insert("elapsed_ms", Json::num(p.elapsed_ms));
    o.insert(
        "live_tool",
        p.live_tool.clone().map(Json::str).unwrap_or(Json::str("")),
    );
    let mut steps = Json::array();
    for s in &p.steps {
        let mut so = Json::object();
        so.insert("label", Json::str(s.label.clone()));
        let state = match s.state {
            StepState::Done => "done",
            StepState::Running => "running",
            StepState::Pending => "pending",
            StepState::Failed => "failed",
            StepState::Blocked => "blocked",
        };
        so.insert("state", Json::str(state));
        jpush(&mut steps, so);
    }
    o.insert("steps", steps);
    let mut workers = Json::array();
    for w in &p.workers {
        let mut wo = Json::object();
        wo.insert("id", Json::str(w.id.clone()));
        wo.insert("role", Json::str(w.role.clone()));
        wo.insert("detail", Json::str(w.detail.clone()));
        let state = match w.state {
            StepState::Done => "done",
            StepState::Running => "running",
            StepState::Pending => "pending",
            StepState::Failed => "failed",
            StepState::Blocked => "blocked",
        };
        wo.insert("state", Json::str(state));
        jpush(&mut workers, wo);
    }
    o.insert("workers", workers);
    match &p.verify {
        Some((label, passed)) => {
            let mut v = Json::object();
            v.insert("label", Json::str(label.clone()));
            v.insert("passed", Json::bool(*passed));
            o.insert("verify", v);
        }
        None => {
            o.insert("verify", Json::str(""));
        }
    }
    o
}

struct Shared {
    cfg: Config,
    state: Mutex<ServerState>,
}

/// Observer bridging the blocking agent loop to atomic shared-state
/// updates (the mutex is only held for the assignment, never across a
/// provider call or tool execution).
struct WebObserver {
    shared: Arc<Shared>,
}

impl WebObserver {
    fn update_active<F: FnOnce(&mut ActiveLive)>(&self, f: F) {
        let mut st = self.shared.state.lock().unwrap();
        let mut changed = false;
        if let Some(active) = st.active.as_mut() {
            f(active);
            changed = true;
        }
        if changed {
            st.rev = st.rev.wrapping_add(1);
        }
    }
}

fn tool_hook_label(update: &crate::timeline::ToolHook<'_>) -> String {
    let label = crate::timeline::tool_action_label(update.tool, update.brief);
    if label.trim().is_empty() {
        format!("{} {}", update.tool, update.brief)
    } else {
        label
    }
}

impl crate::agent::RunObserver for WebObserver {
    fn progress(&mut self, event: &str) {
        let label = event
            .strip_prefix("tool: ")
            .unwrap_or(event)
            .trim()
            .to_string();
        if label.is_empty() {
            return;
        }
        self.update_active(|active| {
            active.live_tool = label;
        });
    }

    fn tool_hook(&mut self, update: &crate::timeline::ToolHook<'_>) {
        match update.phase {
            "requested" => {
                let label = tool_hook_label(update);
                self.update_active(|active| {
                    if let Some(last) = active.progress.last_mut() {
                        if last.state == crate::progress_ui::StepState::Running {
                            last.state = crate::progress_ui::StepState::Done;
                        }
                    }
                    active.live_tool = label.clone();
                    active.progress.push(crate::progress_ui::PlanStep {
                        label: format!("Tool: {label}"),
                        state: crate::progress_ui::StepState::Running,
                    });
                });
            }
            "completed" => {
                let failed = update.outcome == "error";
                self.update_active(|active| {
                    if let Some(last) = active.progress.last_mut() {
                        if last.state == crate::progress_ui::StepState::Running {
                            last.state = if failed {
                                crate::progress_ui::StepState::Failed
                            } else {
                                crate::progress_ui::StepState::Done
                            };
                        }
                    }
                    active.live_tool.clear();
                });
            }
            _ => {}
        }
    }
}

fn run_prompt_blocking(shared: &Arc<Shared>, prompt: &str) -> Result<Json, (&'static str, &'static str)> {
    {
        let mut st = shared.state.lock().unwrap();
        if !st.begin_prompt(prompt) {
            return Err(("busy", "turn already running"));
        }
    }
    // Mutex released: the agent runs with only snapshot/observer locks.
    let cfg = shared.cfg.clone();
    let store = crate::session_store::SessionStore::new(&cfg.workspace);
    let mut agent = crate::agent::Agent::new(&cfg);
    let _ = crate::session::seed_from_store(&mut agent, &store);
    let mut observer = WebObserver {
        shared: Arc::clone(shared),
    };
    let result = agent.run_with_observer(prompt, cfg.auto_approve, Some(&mut observer));
    let events = crate::session::persist_events(&mut agent, &cfg.workspace);
    let _ = store.append("user", prompt);
    let _ = store.append("assistant", &result.summary);
    let timestamp_ms = events
        .last()
        .map(|e| e.timestamp_ms)
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        });
    let activity = crate::timeline::build_activities(&events);
    let edits = crate::timeline::edits_from_events(&events);
    let verify = crate::timeline::verify_from_events(&events, &result.summary)
        .map(|(label, passed)| (normalize_verify_label(&label), passed));
    let turn = TurnRecord {
        prompt: prompt.to_string(),
        summary: result.summary.clone(),
        elapsed_ms: result.elapsed_ms,
        tool_calls: result.tool_calls,
        prompt_tokens: result.prompt_tokens,
        completion_tokens: result.completion_tokens,
        cost_usd: result.cost_usd,
        timestamp_ms,
        activity,
        edits,
        verify,
        plan: result.plan.clone(),
        restored: false,
    };
    let mut st = crate::progress_ui::ProgressState {
        goal: prompt.to_string(),
        ..default_progress(&cfg)
    };
    let (pt, ct, _ca, _re, cost) = agent.usage_totals();
    let mut derived = crate::progress_ui::state_from_turn(
        prompt,
        &result.plan,
        &result.summary,
        result.elapsed_ms,
        result.tool_calls,
        pt,
        ct,
        cost,
        &cfg.provider,
        &cfg.model,
        agent.session_turns(),
        cfg.max_turns,
    );
    crate::progress_ui::enrich_from_events(&mut derived, &events);
    derived.live_tool = None;
    st = derived;
    let turns_total = agent.session_turns();
    let mut guard = shared.state.lock().unwrap();
    guard.finish_prompt(turn, &events, turns_total, st);
    Ok(guard.state_json())
}

fn new_conversation(shared: &Arc<Shared>) -> Result<Json, String> {
    let mut guard = shared.state.lock().unwrap();
    if guard.running {
        return Err("turn already running".to_string());
    }
    let store = crate::session_store::SessionStore::new(&shared.cfg.workspace);
    store
        .clear()
        .map_err(|e| format!("session store could not be cleared: {e}"))?;
    guard.reset_conversation();
    Ok(guard.state_json())
}

struct Request {
    method: String,
    path: String,
    token: Option<String>,
    body: String,
}

fn parse_request(raw: &str) -> Option<Request> {
    let (head, body) = match raw.split_once("\r\n\r\n") {
        Some(pair) => pair,
        None => (raw, ""),
    };
    let mut lines = head.lines();
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let mut token = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("x-autobuild-token") {
                token = Some(v.trim().to_string());
            }
        }
    }
    Some(Request {
        method,
        path,
        token,
        body: body.to_string(),
    })
}

fn header_content_length(head: &str) -> Option<usize> {
    let mut lines = head.lines();
    lines.next()?;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                return v.trim().parse::<usize>().ok();
            }
        }
    }
    Some(0)
}

fn respond(stream: &mut TcpStream, status: u16, content_type: &str, body: &str) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        500 => "Internal Server Error",
        _ => "Error",
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.flush();
}

fn respond_json(stream: &mut TcpStream, status: u16, body: &str) {
    respond(stream, status, "application/json", body);
}

fn err_json(msg: &str) -> String {
    let mut o = Json::object();
    o.insert("error", Json::str(msg));
    o.to_string_compact()
}

fn handle_conn(mut stream: TcpStream, shared: &Arc<Shared>, token: Option<String>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_pos = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break Some(pos);
        }
        if buf.len() >= MAX_REQUEST_BYTES {
            break None;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    };
    let Some(head_end) = header_pos else {
        respond_json(&mut stream, 400, &err_json("bad request"));
        return;
    };
    let head_str = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let content_length = header_content_length(&head_str).unwrap_or(0);
    let body_start = head_end + 4;
    if content_length > MAX_REQUEST_BYTES.saturating_sub(body_start) {
        respond_json(&mut stream, 400, &err_json("request too large"));
        return;
    }
    while buf.len() < body_start + content_length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let body_end = (body_start + content_length).min(buf.len());
    let body = String::from_utf8_lossy(&buf[body_start..body_end]).to_string();
    let raw = format!("{head_str}\r\n\r\n{body}");
    let Some(req) = parse_request(&raw) else {
        respond_json(&mut stream, 400, &err_json("bad request"));
        return;
    };
    // The landing page itself is ungated (it carries no data; its
    // token field is how browser users authenticate). Every API
    // route — state, prompt and new — stays gated.
    let is_page = req.method == "GET"
        && matches!(
            req.path.split('?').next().unwrap_or("/"),
            "/" | "/index.html"
        );
    let _ = &req.body;
    if !is_page {
        if let Some(want) = &token {
            if req.token.as_deref() != Some(want.as_str()) {
                respond_json(&mut stream, 401, &err_json("unauthorized"));
                return;
            }
        }
    }
    let path = req.path.split('?').next().unwrap_or("/").to_string();
    match (req.method.as_str(), path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => {
            respond(&mut stream, 200, "text/html; charset=utf-8", INDEX_HTML);
        }
        ("GET", "/api/state") => {
            let body = shared
                .state
                .lock()
                .unwrap()
                .state_json()
                .to_string_compact();
            respond_json(&mut stream, 200, &body);
        }
        ("POST", "/api/prompt") => {
            let prompt = Json::parse(body.trim())
                .ok()
                .and_then(|v| v.get("prompt").and_then(|p| p.as_str()).map(|s| s.to_string()))
                .filter(|s| !s.trim().is_empty());
            match prompt {
                Some(prompt) => match run_prompt_blocking(shared, prompt.trim()) {
                    Ok(state) => {
                        respond_json(&mut stream, 200, &state.to_string_compact());
                    }
                    Err((_kind, msg)) => {
                        respond_json(&mut stream, 409, &err_json(msg));
                    }
                },
                None => respond_json(&mut stream, 400, &err_json("missing prompt")),
            }
        }
        ("POST", "/api/new") => match new_conversation(shared) {
            Ok(state) => respond_json(&mut stream, 200, &state.to_string_compact()),
            Err(e) if e == "turn already running" => {
                respond_json(&mut stream, 409, &err_json(&e));
            }
            Err(e) => respond_json(&mut stream, 500, &err_json(&e)),
        },
        ("GET", _) | ("POST", _) => {
            respond_json(&mut stream, 404, &err_json("not found"));
        }
        _ => {
            respond_json(&mut stream, 405, &err_json("method not allowed"));
        }
    }
}

/// Bind address/port from env (loopback default). Non-loopback without
/// a token refuses: the prompt endpoint runs agent turns.
pub fn bind_addr() -> (String, u16, Option<String>) {
    let addr = std::env::var("AUTOBUILD_WEB_ADDR")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let port: u16 = std::env::var("AUTOBUILD_WEB_PORT")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(7677);
    let token = std::env::var("AUTOBUILD_WEB_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    (addr, port, token)
}

fn is_loopback(addr: &str) -> bool {
    addr == "127.0.0.1" || addr == "::1" || addr == "localhost"
}

fn serve_shared(listener: TcpListener, shared: Arc<Shared>, token: Option<String>) {
    for conn in listener.incoming() {
        match conn {
            Ok(stream) => {
                let sh = Arc::clone(&shared);
                let tk = token.clone();
                let _ = std::thread::spawn(move || handle_conn(stream, &sh, tk));
            }
            Err(_) => continue,
        }
    }
}

/// Serve forever on `listener` (tests pass an ephemeral listener).
pub fn serve_on(listener: TcpListener, cfg: Config, token: Option<String>) {
    let shared = Arc::new(Shared {
        state: Mutex::new(ServerState::new(cfg.clone())),
        cfg,
    });
    serve_shared(listener, shared, token);
}

/// Blocking server entry (`autobuild web`). Prints the bind line.
pub fn serve(cfg: &Config) -> std::io::Result<()> {
    let (addr, port, token) = bind_addr();
    if !is_loopback(&addr) && token.is_none() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "refusing non-loopback bind without AUTOBUILD_WEB_TOKEN (the prompt endpoint runs agent turns)",
        ));
    }
    let listener = TcpListener::bind((addr.as_str(), port))?;
    eprintln!(
        "autobuild web: http://{addr}:{port}/ (token {}) shell={}",
        if token.is_some() { "required" } else { "not set (loopback)" },
        if cfg.allow_shell { "allowed" } else { "off" }
    );
    serve_on(listener, cfg.clone(), token);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_get(addr: std::net::SocketAddr, path: &str, token: Option<&str>) -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        let mut req = format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n");
        if let Some(t) = token {
            req.push_str(&format!("X-Autobuild-Token: {t}\r\n"));
        }
        req.push_str("\r\n");
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    fn http_post(addr: std::net::SocketAddr, path: &str, body: &str, token: Option<&str>) -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        let mut req = format!(
            "POST {path} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len()
        );
        if let Some(t) = token {
            req.push_str(&format!("X-Autobuild-Token: {t}\r\n"));
        }
        req.push_str("\r\n");
        req.push_str(body);
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    fn body_of(resp: &str) -> &str {
        resp.split_once("\r\n\r\n").map(|p| p.1).unwrap_or(resp)
    }

    fn spawn_test_server_with(
        token: Option<String>,
        seed: Option<Vec<(&str, &str)>>,
    ) -> (std::net::SocketAddr, std::path::PathBuf, Arc<Shared>) {
        static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("ab-webui-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello web\n").unwrap();
        if let Some(entries) = seed {
            let store = crate::session_store::SessionStore::new(&dir);
            for (role, content) in entries {
                store.append(role, content).unwrap();
            }
        }
        let mut cfg = Config::default();
        cfg.workspace = dir.clone();
        cfg.provider = "mock".to_string();
        cfg.model = "mock-model".to_string();
        let shared = Arc::new(Shared {
            state: Mutex::new(ServerState::new(cfg.clone())),
            cfg,
        });
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let sh = Arc::clone(&shared);
        std::thread::spawn(move || serve_shared(listener, sh, token));
        std::thread::sleep(Duration::from_millis(30));
        (addr, dir, shared)
    }

    fn spawn_test_server(token: Option<String>) -> (std::net::SocketAddr, std::path::PathBuf) {
        let (addr, dir, _) = spawn_test_server_with(token, None);
        (addr, dir)
    }

    #[test]
    fn web_serves_app_and_state_and_runs_mock_turn() {
        let (addr, dir) = spawn_test_server(None);
        let index = http_get(addr, "/", None);
        assert!(index.contains("200"), "{index}");
        assert!(index.contains("<title>Autobuild</title>"), "app page missing:\n{}", &index[..300.min(index.len())]);
        let state = http_get(addr, "/api/state", None);
        assert!(state.contains("\"provider\":\"mock\""), "{state}");
        assert!(state.contains("\"steps\""), "{state}");
        assert!(state.contains("\"rev\":"), "{state}");
        assert!(state.contains("\"running\":false"), "{state}");
        assert!(state.contains("\"active\":null"), "{state}");
        assert!(state.contains("\"version\":\"0.3.0\""), "{state}");
        assert!(state.contains("\"auto_approve\":false"), "{state}");
        assert!(state.contains("\"verify_command\":\"\""), "{state}");
        let after = http_post(addr, "/api/prompt", r#"{"prompt":"read a.txt"}"#, None);
        assert!(after.contains("200"), "{after}");
        let body = body_of(&after);
        assert!(body.contains("Read a.txt (10 bytes shown)."), "mock turn summary missing:\n{after}");
        assert!(body.contains("turn_started"), "events stream missing:\n{after}");
        assert!(body.contains("\"turns\":[{"), "{after}");
        for key in [
            "\"elapsed_ms\":",
            "\"tool_calls\":",
            "\"prompt_tokens\":",
            "\"completion_tokens\":",
            "\"cost_usd\":",
            "\"timestamp_ms\":",
            "\"activity\":",
            "\"edits\":",
            "\"verify\":",
            "\"plan\":",
            "\"restored\":false",
            "\"running\":false",
            "\"active\":null",
        ] {
            assert!(body.contains(key), "missing {key} in:\n{body}");
        }
        // Honest verify surface: mock read recorded no verification.
        assert!(body.contains("\"verify\":\"\"") || body.contains("\"verify\":{\"label\""), "{after}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn web_token_gates_everything_but_landing_page() {
        let (addr, dir) = spawn_test_server(Some("sekret".into()));
        let page = http_get(addr, "/", None);
        assert!(page.contains("200"), "landing page must stay ungated: {page}");
        let denied = http_get(addr, "/api/state", None);
        assert!(denied.contains("401"), "{denied}");
        let wrong = http_get(addr, "/api/state", Some("nope"));
        assert!(wrong.contains("401"), "{wrong}");
        let ok = http_get(addr, "/api/state", Some("sekret"));
        assert!(ok.contains("200"), "{ok}");
        let post_denied = http_post(addr, "/api/prompt", r#"{"prompt":"read a.txt"}"#, None);
        assert!(post_denied.contains("401"), "{post_denied}");
        let new_denied = http_post(addr, "/api/new", "{}", None);
        assert!(new_denied.contains("401"), "{new_denied}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn busy_prompt_returns_409_and_live_state_json_updates() {
        let (addr, dir, shared) = spawn_test_server_with(None, None);
        // Mark the state busy directly (releases lock immediately after).
        {
            let mut st = shared.state.lock().unwrap();
            assert!(st.begin_prompt("long task"));
        }
        let busy = http_post(addr, "/api/prompt", r#"{"prompt":"other"}"#, None);
        assert!(busy.contains("409"), "{busy}");
        assert!(busy.contains("turn already running"), "{busy}");
        let new_busy = http_post(addr, "/api/new", "{}", None);
        assert!(new_busy.contains("409"), "{new_busy}");
        let live = http_get(addr, "/api/state", None);
        let body = body_of(&live);
        assert!(body.contains("\"running\":true"), "{body}");
        assert!(body.contains("\"active_prompt\":\"long task\""), "{body}");
        assert!(body.contains("\"active\":{"), "{body}");

        // Observer updates flow into the live active state + rev.
        let rev_before = {
            let st = shared.state.lock().unwrap();
            st.rev
        };
        let mut obs = WebObserver {
            shared: Arc::clone(&shared),
        };
        use crate::agent::RunObserver as _;
        obs.progress("tool: edit_file path=src/a.rs");
        let call = crate::provider::ToolCall {
            id: "c1".into(),
            name: "edit_file".into(),
            arguments: r#"{"path":"src/a.rs"}"#.into(),
        };
        let edit = crate::timeline::FileEdit {
            path: "src/a.rs".into(),
            adds: 1,
            dels: 0,
            created: false,
            deleted: false,
            diff: vec![crate::timeline::DiffLine { kind: '+', text: "x".into() }],
            truncated: false,
        };
        obs.tool_hook(&crate::timeline::ToolHook {
            phase: "requested",
            tool: &call.name,
            call_id: &call.id,
            brief: "path=src/a.rs",
            outcome: "",
            detail: "",
            edits: &[],
        });
        let (live2, rev_after) = {
            let st = shared.state.lock().unwrap();
            (st.state_json().to_string_compact(), st.rev)
        };
        assert!(rev_after > rev_before, "rev must advance on live updates");
        assert!(live2.contains("\"live_tool\":\"Edited src/a.rs\""), "{live2}");
        assert!(live2.contains("\"progress\":[{\"label\":\"Understand: long task\",\"state\":\"done\"},{\"label\":\"Tool: Edited src/a.rs\",\"state\":\"running\"}]"), "{live2}");
        obs.tool_hook(&crate::timeline::ToolHook {
            phase: "completed",
            tool: &call.name,
            call_id: &call.id,
            brief: "path=src/a.rs",
            outcome: "ok",
            detail: "ok",
            edits: &[edit],
        });
        let live3 = shared.state.lock().unwrap().state_json().to_string_compact();
        assert!(live3.contains("\"state\":\"done\""), "{live3}");
        assert!(live3.contains("\"live_tool\":\"\""), "{live3}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restored_turns_load_from_session_store() {
        let seed = vec![
            ("user", "previous question"),
            ("assistant", "Provider (mock / m): previous answer"),
        ];
        let (addr, dir, _shared) = spawn_test_server_with(None, Some(seed));
        let state = http_get(addr, "/api/state", None);
        let body = body_of(&state);
        assert!(body.contains("\"prompt\":\"previous question\""), "{body}");
        assert!(body.contains("\"restored\":true"), "{body}");
        assert!(body.contains("\"rev\":1"), "{body}");
        let new = http_post(addr, "/api/new", "{}", None);
        assert!(new.contains("200"), "{new}");
        let body2 = body_of(&new);
        assert!(body2.contains("\"turns\":[]"), "{body2}");
        assert!(!dir.join(".autobuild").join("sessions").join("session.jsonl").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn new_clears_turns_events_and_store() {
        let (addr, dir) = spawn_test_server(None);
        let after = http_post(addr, "/api/prompt", r#"{"prompt":"read a.txt"}"#, None);
        assert!(after.contains("200"), "{after}");
        let before_rev = {
            let v = Json::parse(body_of(&after)).unwrap();
            v.get("rev").and_then(|r| r.as_u64()).unwrap_or(0)
        };
        assert!(dir.join(".autobuild").join("sessions").join("session.jsonl").exists());
        let cleared = http_post(addr, "/api/new", "{}", None);
        assert!(cleared.contains("200"), "{cleared}");
        let body = body_of(&cleared);
        assert!(body.contains("\"turns\":[]"), "{body}");
        assert!(body.contains("\"events\":[]"), "{body}");
        let v = Json::parse(body).unwrap();
        let new_rev = v.get("rev").and_then(|r| r.as_u64()).unwrap_or(0);
        assert!(new_rev > before_rev, "{body}");
        assert!(!dir.join(".autobuild").join("sessions").join("session.jsonl").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prompt_validation_and_content_length_body_reading() {
        let (addr, dir) = spawn_test_server(None);
        let empty = http_post(addr, "/api/prompt", r#"{"prompt":"   "}"#, None);
        assert!(empty.contains("400"), "{empty}");
        let bad = http_post(addr, "/api/prompt", "not json", None);
        assert!(bad.contains("400"), "{bad}");
        // Content-Length reading across a delayed body write.
        let listener = TcpStream::connect(addr).unwrap();
        let mut s = listener;
        let body = r#"{"prompt":"read a.txt"}"#;
        let head = format!(
            "POST /api/prompt HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        s.write_all(head.as_bytes()).unwrap();
        s.flush().unwrap();
        std::thread::sleep(Duration::from_millis(40));
        s.write_all(body.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        assert!(out.contains("200"), "{out}");
        assert!(out.contains("Read a.txt"), "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_state_json_shape() {
        let mut p = crate::progress_ui::ProgressState::default();
        p.goal = "g".into();
        p.verify = Some(("cargo test".into(), true));
        let j = progress_state_json(&p);
        let s = j.to_string_compact();
        assert!(s.contains("\"goal\":\"g\""), "{s}");
        assert!(s.contains("\"passed\":true"), "{s}");
        let bare = progress_state_json(&crate::progress_ui::ProgressState::default());
        assert!(bare.to_string_compact().contains("\"verify\":\"\""), "absent verify honest");
    }

    #[test]
    fn non_loopback_requires_token() {
        assert!(is_loopback("127.0.0.1") && is_loopback("localhost"));
        assert!(!is_loopback("0.0.0.0"));
    }
}
