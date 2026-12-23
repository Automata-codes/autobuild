//! Typed runtime event bus and turn state machine.
//!
//! Every layer reports consequential actions as structured events:
//! turn lifecycle, policy decisions, tool requests/results, context
//! compaction, evidence, and recovery. The bus keeps an in-memory
//! ordered log (the trace spine) and fans out to optional sinks.
//! File sinks are append-only JSONL and refuse symlinked/non-regular
//! targets so a planted `.autobuild` path cannot redirect writes.

use crate::json::Json;
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    TurnStarted,
    ContractDrafted,
    StateChanged,
    PlanUpdated,
    ToolRequested,
    PolicyDecision,
    ApprovalRequested,
    ApprovalResolved,
    ToolStarted,
    ToolCompleted,
    ProviderStarted,
    ProviderDelta,
    ProviderCompleted,
    ContextCompacted,
    BudgetWarning,
    BudgetExhausted,
    CheckpointSaved,
    StuckDetected,
    RecoveryPlanned,
    VerificationStarted,
    EvidenceRecorded,
    CriticCompleted,
    TaskCompleted,
    TaskEscalated,
    TaskFailed,
    Cancelled,
    SessionResumed,
    Audit,
}

impl EventKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EventKind::TurnStarted => "turn_started",
            EventKind::ContractDrafted => "contract_drafted",
            EventKind::StateChanged => "state_changed",
            EventKind::PlanUpdated => "plan_updated",
            EventKind::ToolRequested => "tool_requested",
            EventKind::PolicyDecision => "policy_decision",
            EventKind::ApprovalRequested => "approval_requested",
            EventKind::ApprovalResolved => "approval_resolved",
            EventKind::ToolStarted => "tool_started",
            EventKind::ToolCompleted => "tool_completed",
            EventKind::ProviderStarted => "provider_started",
            EventKind::ProviderDelta => "provider_delta",
            EventKind::ProviderCompleted => "provider_completed",
            EventKind::ContextCompacted => "context_compacted",
            EventKind::BudgetWarning => "budget_warning",
            EventKind::BudgetExhausted => "budget_exhausted",
            EventKind::CheckpointSaved => "checkpoint_saved",
            EventKind::StuckDetected => "stuck_detected",
            EventKind::RecoveryPlanned => "recovery_planned",
            EventKind::VerificationStarted => "verification_started",
            EventKind::EvidenceRecorded => "evidence_recorded",
            EventKind::CriticCompleted => "critic_completed",
            EventKind::TaskCompleted => "task_completed",
            EventKind::TaskEscalated => "task_escalated",
            EventKind::TaskFailed => "task_failed",
            EventKind::Cancelled => "cancelled",
            EventKind::SessionResumed => "session_resumed",
            EventKind::Audit => "audit",
        }
    }
}

pub fn now_unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub seq: u64,
    pub timestamp_ms: u128,
    pub turn: usize,
    pub kind: EventKind,
    pub actor: String,
    pub message: String,
    pub data: BTreeMap<String, String>,
}

impl Event {
    pub fn new(
        seq: u64,
        turn: usize,
        kind: EventKind,
        actor: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            seq,
            timestamp_ms: now_unix_ms(),
            turn,
            kind,
            actor: actor.into(),
            message: message.into(),
            data: BTreeMap::new(),
        }
    }

    pub fn with_data(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.data.insert(key.into(), value.into());
        self
    }

    pub fn to_json(&self) -> String {
        let mut obj = Json::object();
        obj.insert("seq", Json::num(self.seq));
        obj.insert("ts_ms", Json::num(self.timestamp_ms));
        obj.insert("turn", Json::num(self.turn));
        obj.insert("kind", Json::str(self.kind.as_str()));
        obj.insert("actor", Json::str(crate::vault::redact(&self.actor)));
        obj.insert("message", Json::str(crate::vault::redact(&self.message)));
        let mut data = Json::object();
        for (k, v) in &self.data {
            data.insert(k.clone(), Json::str(crate::vault::redact(v)));
        }
        obj.insert("data", data);
        obj.to_string_compact()
    }
}

/// Append one JSON line to a local store. Missing parents are created;
/// symlinked parents/targets, non-directory parents, and non-regular
/// target files are refused before opening. Existing content is never
/// truncated.
pub fn append_jsonl_safe(path: &Path, line: &str) -> std::io::Result<()> {
    fn symlink(p: &Path) -> bool {
        p.symlink_metadata()
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
    }
    if symlink(path) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "refusing symlinked store file",
        ));
    }
    if let Some(parent) = path.parent() {
        if symlink(parent) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "refusing symlinked store directory",
            ));
        }
        if let Ok(meta) = parent.symlink_metadata() {
            if !meta.file_type().is_dir() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "store parent is not a directory",
                ));
            }
        }
        std::fs::create_dir_all(parent)?;
    }
    match path.symlink_metadata() {
        Ok(meta) if !meta.file_type().is_file() => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "refusing non-regular store file",
            ));
        }
        _ => {}
    }
    // Redact secrets at the persistence boundary (defense in depth for
    // every trace/audit/event caller), then keep oversized producer
    // strings bounded so one event cannot dominate the store.
    let redacted = crate::vault::redact(line);
    let line = redacted.as_str();
    // Keep oversized producer strings bounded so one event cannot
    // dominate the audit/trace file. Truncate on a UTF-8 boundary.
    let bounded = if line.len() > 64 * 1024 {
        let mut end = 64 * 1024;
        while end > 0 && !line.is_char_boundary(end) {
            end -= 1;
        }
        &line[..end]
    } else {
        line
    };
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    // Repair a torn tail: never concatenate a new record onto a
    // partial line from a crashed writer.
    let needs_newline = f
        .metadata()
        .ok()
        .filter(|m| m.len() > 0)
        .and_then(|_| {
            f.seek(SeekFrom::End(-1)).ok()?;
            let mut b = [0u8; 1];
            f.read_exact(&mut b).ok()?;
            Some(b[0] != b'\n')
        })
        .unwrap_or(false);
    if needs_newline {
        f.write_all(b"\n")?;
    }
    f.write_all(bounded.as_bytes())?;
    f.write_all(b"\n")?;
    f.sync_data()
}

pub trait EventSink {
    fn publish(&mut self, event: &Event);
}

pub struct MemorySink {
    pub events: Vec<Event>,
}

impl EventSink for MemorySink {
    fn publish(&mut self, event: &Event) {
        self.events.push(event.clone());
    }
}

pub struct FileSink {
    pub path: PathBuf,
    pub last_error: Option<String>,
}

impl EventSink for FileSink {
    fn publish(&mut self, event: &Event) {
        if let Err(e) = append_jsonl_safe(&self.path, &event.to_json()) {
            self.last_error = Some(e.to_string());
        }
    }
}

pub struct EventBus {
    next_seq: u64,
    events: Vec<Event>,
    sinks: Vec<Box<dyn EventSink>>,
    capacity: usize,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBus {
    pub fn new() -> Self {
        Self::with_capacity(4096)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            next_seq: 1,
            events: Vec::new(),
            sinks: Vec::new(),
            capacity: capacity.max(1),
        }
    }

    pub fn attach<S: EventSink + 'static>(&mut self, sink: S) {
        self.sinks.push(Box::new(sink));
    }

    pub fn emit(
        &mut self,
        turn: usize,
        kind: EventKind,
        actor: impl Into<String>,
        message: impl Into<String>,
    ) -> Event {
        self.emit_with_data(turn, kind, actor, message, BTreeMap::new())
    }

    pub fn emit_with_data(
        &mut self,
        turn: usize,
        kind: EventKind,
        actor: impl Into<String>,
        message: impl Into<String>,
        data: BTreeMap<String, String>,
    ) -> Event {
        let mut event = Event::new(self.next_seq, turn, kind, actor, message);
        event.data = data;
        self.next_seq = self.next_seq.saturating_add(1);
        if self.events.len() >= self.capacity {
            let drop = self.events.len() - self.capacity + 1;
            self.events.drain(0..drop);
        }
        self.events.push(event.clone());
        for sink in &mut self.sinks {
            sink.publish(&event);
        }
        event
    }

    pub fn emit_data(
        &mut self,
        turn: usize,
        kind: EventKind,
        actor: impl Into<String>,
        message: impl Into<String>,
        data: BTreeMap<String, String>,
    ) -> Event {
        self.emit_with_data(turn, kind, actor, message, data)
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }

    pub fn events_since(&self, seq_exclusive: u64) -> Vec<&Event> {
        self.events
            .iter()
            .filter(|e| e.seq > seq_exclusive)
            .collect()
    }

    /// Drain the in-memory log (persistence hand-off: session/main
    /// append these to the JSONL store). Sequence numbering keeps
    /// increasing across drains — the drained seqs are never reused.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn to_jsonl(&self) -> String {
        self.events
            .iter()
            .map(|e| e.to_json())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnState {
    Idle,
    Contracting,
    Planning,
    Executing,
    Verifying,
    Reviewing,
    Completed,
    Escalated,
    Failed,
    Cancelled,
}

impl TurnState {
    pub fn as_str(&self) -> &'static str {
        match self {
            TurnState::Idle => "idle",
            TurnState::Contracting => "contracting",
            TurnState::Planning => "planning",
            TurnState::Executing => "executing",
            TurnState::Verifying => "verifying",
            TurnState::Reviewing => "reviewing",
            TurnState::Completed => "completed",
            TurnState::Escalated => "escalated",
            TurnState::Failed => "failed",
            TurnState::Cancelled => "cancelled",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        Some(match s.trim() {
            "idle" => TurnState::Idle,
            "contracting" => TurnState::Contracting,
            "planning" => TurnState::Planning,
            "executing" => TurnState::Executing,
            "verifying" => TurnState::Verifying,
            "reviewing" => TurnState::Reviewing,
            "completed" => TurnState::Completed,
            "escalated" => TurnState::Escalated,
            "failed" => TurnState::Failed,
            "cancelled" => TurnState::Cancelled,
            _ => return None,
        })
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            TurnState::Completed
                | TurnState::Escalated
                | TurnState::Failed
                | TurnState::Cancelled
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionError {
    pub from: TurnState,
    pub to: TurnState,
}

impl std::fmt::Display for TransitionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "invalid turn transition: {} -> {}",
            self.from.as_str(),
            self.to.as_str()
        )
    }
}

impl std::error::Error for TransitionError {}

pub fn valid_transition(from: TurnState, to: TurnState) -> bool {
    use TurnState::*;
    match from {
        Idle => matches!(to, Contracting | Planning | Executing | Cancelled),
        Contracting => matches!(to, Planning | Failed | Escalated | Cancelled),
        Planning => matches!(to, Executing | Escalated | Failed | Cancelled),
        Executing => matches!(
            to,
            Planning | Verifying | Reviewing | Escalated | Failed | Cancelled | Completed
        ),
        Verifying => matches!(
            to,
            Reviewing | Executing | Escalated | Failed | Cancelled
        ),
        Reviewing => matches!(
            to,
            Completed | Executing | Escalated | Failed | Cancelled
        ),
        Completed | Escalated | Failed | Cancelled => matches!(to, Idle | Contracting | Planning),
    }
}

#[derive(Debug, Clone)]
pub struct TurnStateMachine {
    state: TurnState,
    history: Vec<(TurnState, TurnState)>,
}

impl Default for TurnStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl TurnStateMachine {
    pub fn new() -> Self {
        Self {
            state: TurnState::Idle,
            history: Vec::new(),
        }
    }

    pub fn state(&self) -> TurnState {
        self.state
    }

    pub fn history(&self) -> &[(TurnState, TurnState)] {
        &self.history
    }

    pub fn transition(&mut self, to: TurnState) -> Result<TurnState, TransitionError> {
        let from = self.state;
        if !valid_transition(from, to) {
            return Err(TransitionError { from, to });
        }
        self.history.push((from, to));
        self.state = to;
        Ok(from)
    }

    pub fn reset_for_new_turn(&mut self) -> Result<(), TransitionError> {
        if self.state == TurnState::Idle {
            return Ok(());
        }
        if self.state.is_terminal() {
            self.transition(TurnState::Idle)?;
            return Ok(());
        }
        // An interrupted in-flight turn is cancelled before the new one.
        self.transition(TurnState::Cancelled)?;
        self.transition(TurnState::Idle)?;
        Ok(())
    }
}

/// Append-only audit trail for policy decisions. The file lives under
/// `.autobuild/audit.jsonl` inside the workspace; writes are best-effort
/// so a broken/blocked audit path degrades to in-memory records instead
/// of blocking the session.
#[derive(Debug, Clone)]
pub struct AuditRecord {
    pub timestamp_ms: u128,
    pub actor: String,
    pub action: String,
    pub detail: String,
}

impl AuditRecord {
    pub fn to_json(&self) -> String {
        let mut obj = Json::object();
        obj.insert("ts_ms", Json::num(self.timestamp_ms));
        obj.insert("actor", Json::str(crate::vault::redact(&self.actor)));
        obj.insert("action", Json::str(&self.action));
        obj.insert("detail", Json::str(crate::vault::redact(&self.detail)));
        obj.to_string_compact()
    }
}

 #[derive(Debug, Default)]
pub struct AuditLog {
    pub path: Option<PathBuf>,
    entries: Vec<AuditRecord>,
}

impl AuditLog {
    pub fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            entries: Vec::new(),
        }
    }

    pub fn record(&mut self, actor: &str, action: &str, detail: &str) -> AuditRecord {
        let record = AuditRecord {
            timestamp_ms: now_unix_ms(),
            actor: actor.to_string(),
            action: action.to_string(),
            detail: crate::vault::redact(detail),
        };
        self.entries.push(record.clone());
        if let Some(path) = &self.path {
            let _ = append_jsonl_safe(path, &record.to_json());
        }
        record
    }

    pub fn entries(&self) -> &[AuditRecord] {
        &self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bus_sequences_fans_out_and_bounds_memory() {
        let mut bus = EventBus::with_capacity(3);
        bus.attach(MemorySink { events: Vec::new() });
        let e1 = bus.emit(1, EventKind::TurnStarted, "agent", "start");
        let mut data = BTreeMap::new();
        data.insert("path".into(), "a.txt".into());
        let e2 = bus.emit_data(1, EventKind::ToolRequested, "model", "write_file", data);
        bus.emit(1, EventKind::ToolCompleted, "runtime", "ok");
        let e4 = bus.emit(2, EventKind::TaskCompleted, "agent", "done");
        assert_eq!(e1.seq, 1);
        assert_eq!(e2.seq, 2);
        assert_eq!(e4.seq, 4);
        assert_eq!(bus.len(), 3, "capacity bound not enforced");
        assert!(bus.events_since(1).iter().all(|e| e.seq > 1));
        let json = e2.to_json();
        assert!(json.contains("\"kind\":\"tool_requested\""), "{json}");
        let parsed = Json::parse(&json).unwrap();
        assert_eq!(parsed.get("data").unwrap().get("path").unwrap().as_str(), Some("a.txt"));
    }

    #[test]
    fn take_events_drains_but_sequence_stays_monotonic() {
        let mut bus = EventBus::new();
        bus.emit(1, EventKind::TurnStarted, "agent", "a");
        bus.emit(1, EventKind::TaskCompleted, "agent", "b");
        let drained = bus.take_events();
        assert_eq!(drained.len(), 2);
        assert!(bus.is_empty());
        let e3 = bus.emit(2, EventKind::TurnStarted, "agent", "c");
        assert_eq!(e3.seq, 3, "seq must never restart across drains");
        assert_eq!(bus.take_events().len(), 1);
    }

    #[test]
    fn file_sink_appends_jsonl_and_refuses_symlink() {
        let base = std::env::temp_dir().join(format!("ab-events-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let path = base.join(".autobuild").join("events.jsonl");
        let mut bus = EventBus::new();
        bus.attach(FileSink {
            path: path.clone(),
            last_error: None,
        });
        bus.emit(1, EventKind::TurnStarted, "agent", "hello TOKEN=supersecretvalue");
        bus.emit(1, EventKind::TaskCompleted, "agent", "done");
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("turn_started"));
        assert!(lines[1].contains("task_completed"));
        assert!(!text.contains("supersecretvalue"), "event sink leaked secret: {text}");
        for line in lines {
            assert!(Json::parse(line).is_ok(), "bad jsonl line: {line}");
        }
        // Symlinked target refuses and leaves outside file untouched.
        #[cfg(unix)]
        {
            let outside = base.join("outside.txt");
            std::fs::write(&outside, "victim\n").unwrap();
            let link = base.join("link.jsonl");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert!(append_jsonl_safe(&link, "{\"x\":1}").is_err());
            assert_eq!(std::fs::read_to_string(&outside).unwrap(), "victim\n");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn state_machine_enforces_lifecycle() {
        let mut sm = TurnStateMachine::new();
        assert_eq!(sm.state(), TurnState::Idle);
        assert!(sm.transition(TurnState::Verifying).is_err());
        sm.transition(TurnState::Contracting).unwrap();
        sm.transition(TurnState::Planning).unwrap();
        sm.transition(TurnState::Executing).unwrap();
        sm.transition(TurnState::Verifying).unwrap();
        sm.transition(TurnState::Reviewing).unwrap();
        sm.transition(TurnState::Completed).unwrap();
        assert!(sm.state().is_terminal());
        assert!(sm.transition(TurnState::Executing).is_err());
        sm.reset_for_new_turn().unwrap();
        assert_eq!(sm.state(), TurnState::Idle);
        sm.transition(TurnState::Executing).unwrap();
        sm.reset_for_new_turn().unwrap();
        assert_eq!(sm.state(), TurnState::Idle);
        assert!(sm.history().iter().any(|(_, to)| *to == TurnState::Cancelled));
    }

    #[test]
    fn audit_log_is_append_only_and_redacts() {
        let base = std::env::temp_dir().join(format!("ab-audit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let path = base.join("audit.jsonl");
        let mut log = AuditLog::new(Some(path.clone()));
        log.record("operator", "allow", "command echo AKIAABCDEFGHIJKLMNOP");
        log.record("model", "refuse", "eval obfuscation");
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(!text.contains("AKIAABCDEFGHIJKLMNOP"), "audit leaked secret: {text}");
        assert_eq!(log.entries().len(), 2);
        let _ = std::fs::remove_dir_all(&base);
    }
}
