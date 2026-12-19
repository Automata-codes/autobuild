//! Durable task checkpoints: structured resumption that survives a
//! timeout, crash, or max-turn stop.
//!
//! After every turn the runtime persists one atomically-replaced JSON
//! document under `.autobuild/checkpoint.json` containing the task
//! contract, todo ledger, context summary (provenance preserved), undo
//! journal pointer, provider usage totals, last turn outcome, state
//! machine phase, and operator notes. A later process resumes from
//! this structured state instead of replaying a truncated chat window.
//!
//! Durability rules:
//! - temp file + fsync + rename (never in-place truncation);
//! - mode 0600 (context summaries may contain workspace text);
//! - integrity checksum so a partially written/edited file is rejected
//!   instead of silently resuming corrupted plan state;
//! - `.autobuild` symlink escapes refuse to write.

use crate::context::ContextLedger;
use crate::contract::TaskContract;
use crate::events::{now_unix_ms, EventKind, TurnState};
use crate::json::Json;
use crate::planner::{TodoLedger, TodoStatus};
use crate::vault;
use std::path::{Path, PathBuf};

pub const CHECKPOINT_VERSION: u64 = 1;
pub const CHECKPOINT_DIR: &str = ".autobuild";
pub const CHECKPOINT_FILE: &str = "checkpoint.json";

#[derive(Debug, Clone, PartialEq)]
pub struct UsageSnapshot {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cached_tokens: u64,
    pub reasoning_tokens: u64,
    pub cost_usd: f64,
    pub elapsed_ms: u64,
    pub turns: usize,
}

impl Default for UsageSnapshot {
    fn default() -> Self {
        Self {
            prompt_tokens: 0,
            completion_tokens: 0,
            cached_tokens: 0,
            reasoning_tokens: 0,
            cost_usd: 0.0,
            elapsed_ms: 0,
            turns: 0,
        }
    }
}

impl UsageSnapshot {
    pub fn to_json(&self) -> Json {
        let mut o = Json::object();
        o.insert("prompt_tokens", Json::num(self.prompt_tokens));
        o.insert("completion_tokens", Json::num(self.completion_tokens));
        o.insert("cached_tokens", Json::num(self.cached_tokens));
        o.insert("reasoning_tokens", Json::num(self.reasoning_tokens));
        o.insert("cost_usd", Json::num(self.cost_usd));
        o.insert("elapsed_ms", Json::num(self.elapsed_ms));
        o.insert("turns", Json::num(self.turns));
        o
    }

    pub fn from_json(v: &Json) -> Self {
        Self {
            prompt_tokens: v.get("prompt_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
            completion_tokens: v
                .get("completion_tokens")
                .and_then(|x| x.as_u64())
                .unwrap_or(0),
            cached_tokens: v.get("cached_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
            reasoning_tokens: v
                .get("reasoning_tokens")
                .and_then(|x| x.as_u64())
                .unwrap_or(0),
            cost_usd: v.get("cost_usd").and_then(|x| x.as_f64()).unwrap_or(0.0),
            elapsed_ms: v.get("elapsed_ms").and_then(|x| x.as_u64()).unwrap_or(0),
            turns: v.get("turns").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Checkpoint {
    pub version: u64,
    pub task_id: String,
    pub goal: String,
    pub turn: usize,
    /// Turn state machine phase at save time.
    pub phase: String,
    /// Last turn outcome label (`completed`, `cancelled`, ...).
    pub last_outcome: Option<String>,
    /// Durable task contract, if drafted.
    pub contract: Option<TaskContract>,
    /// Durable todo ledger, if planned/executed.
    pub ledger: Option<TodoLedger>,
    /// Rendered context summary preserved across compaction.
    pub context_summary: String,
    pub context_summary_tokens: usize,
    /// Workspace-relative path to the undo journal file.
    pub undo_journal_path: Option<String>,
    pub undo_frames: usize,
    pub usage: UsageSnapshot,
    pub notes: Vec<String>,
    /// Last event sequence number reflected in this checkpoint.
    pub event_seq: u64,
    pub created_ms: u128,
    pub updated_ms: u128,
}

impl Checkpoint {
    pub fn new(task_id: impl Into<String>, goal: impl Into<String>) -> Self {
        let now = now_unix_ms();
        Self {
            version: CHECKPOINT_VERSION,
            task_id: task_id.into(),
            goal: goal.into(),
            turn: 0,
            phase: TurnState::Idle.as_str().to_string(),
            last_outcome: None,
            contract: None,
            ledger: None,
            context_summary: String::new(),
            context_summary_tokens: 0,
            undo_journal_path: None,
            undo_frames: 0,
            usage: UsageSnapshot::default(),
            notes: Vec::new(),
            event_seq: 0,
            created_ms: now,
            updated_ms: now,
        }
    }

    pub fn with_contract(mut self, contract: TaskContract) -> Self {
        self.contract = Some(contract);
        self
    }

    pub fn with_ledger(mut self, ledger: TodoLedger) -> Self {
        self.ledger = Some(ledger);
        self
    }

    /// Capture a context ledger's durable state: all pinned summary
    /// text plus a compact inventory of what currently exists. Sensitive
    /// values are redacted before persistence.
    pub fn with_context(mut self, ledger: &ContextLedger) -> Self {
        let entries = ledger.entries();
        let summary = ledger
            .compactions()
            .last()
            .map(|c| c.ui_line())
            .unwrap_or_else(|| ledger.context_meter_line());
        let pinned_ids: Vec<u64> = entries.iter().filter(|e| e.pinned).map(|e| e.id).collect();
        let mut out = String::new();
        out.push_str(&summary);
        out.push('\n');
        out.push_str(&format!(
            "entries={} pinned={:?} accounted_tokens={} limit={}\n",
            entries.len(),
            pinned_ids,
            ledger.accounted_tokens(),
            ledger.model_limit_tokens()
        ));
        for e in entries.iter().filter(|e| e.pinned) {
            out.push_str(&format!(
                "- {}[{}] ({}): {}\n",
                e.kind.as_str(),
                e.role,
                e.provenance,
                e.preview(200)
            ));
        }
        self.context_summary = vault::redact(&out);
        self.context_summary_tokens = crate::context::estimate_tokens(&self.context_summary);
        self
    }

    pub fn with_usage(mut self, usage: UsageSnapshot) -> Self {
        self.usage = usage;
        self
    }

    pub fn with_phase(mut self, phase: TurnState) -> Self {
        self.phase = phase.as_str().to_string();
        self
    }

    pub fn with_notes(mut self, notes: Vec<String>) -> Self {
        self.notes = notes
            .into_iter()
            .map(|n| vault::redact(&n))
            .collect();
        self
    }

    pub fn with_turn(mut self, turn: usize, outcome: impl Into<String>) -> Self {
        self.turn = turn;
        self.last_outcome = Some(outcome.into());
        self
    }

    pub fn with_undo_journal(mut self, workspace: &Path, frames: usize) -> Self {
        self.undo_journal_path = Some(
            workspace
                .join(".autobuild")
                .join("undo-journal.jsonl")
                .to_string_lossy()
                .into_owned(),
        );
        self.undo_frames = frames;
        self
    }

    pub fn with_event_seq(mut self, seq: u64) -> Self {
        self.event_seq = seq;
        self
    }

    pub fn phase_state(&self) -> Option<TurnState> {
        TurnState::from_str(&self.phase)
    }

    pub fn finish_reason(&self) -> String {
        if let Some(outcome) = &self.last_outcome {
            if let Some(phase) = self.phase_state() {
                if phase.is_terminal() {
                    return format!("stopped at {} ({})", phase.as_str(), outcome);
                }
            }
        }
        format!("in progress at turn {}", self.turn)
    }

    /// One-screen resumption summary shown to the operator and fed to
    /// the model after a crash/timeout/max-turn stop.
    pub fn resume_summary(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "Resuming task {} from checkpoint (version {}, turn {}, phase {}): {}\n",
            self.task_id, self.version, self.turn, self.phase, self.goal
        ));
        out.push_str(&format!("Last stop: {}\n", self.finish_reason()));
        if let Some(c) = &self.contract {
            out.push_str("Contract criteria:\n");
            for line in c.criteria_summary() {
                out.push_str(&format!("- {line}\n"));
            }
        } else {
            out.push_str("Contract: (not drafted)\n");
        }
        if let Some(l) = &self.ledger {
            let done = l
                .items
                .iter()
                .filter(|i| i.status == TodoStatus::Done)
                .count();
            out.push_str(&format!(
                "Ledger: {}/{} done (revision {})\n",
                done,
                l.items.len(),
                l.revision
            ));
            let panel = l.render_panel();
            for line in panel.lines() {
                out.push_str(line);
                out.push('\n');
            }
        } else {
            out.push_str("Ledger: (not planned)\n");
        }
        if !self.context_summary.is_empty() {
            out.push_str("Context summary:\n");
            out.push_str(&self.context_summary);
            if !self.context_summary.ends_with('\n') {
                out.push('\n');
            }
        }
        if !self.notes.is_empty() {
            out.push_str("Notes:\n");
            for n in &self.notes {
                out.push_str(&format!("- {n}\n"));
            }
        }
        out.push_str(&format!(
            "Usage: {} turns, {} prompt + {} completion tokens, ${:.4}, {} ms\n",
            self.usage.turns,
            self.usage.prompt_tokens,
            self.usage.completion_tokens,
            self.usage.cost_usd,
            self.usage.elapsed_ms
        ));
        out
    }

    pub fn to_json(&self) -> Json {
        let mut o = Json::object();
        o.insert("version", Json::num(self.version));
        o.insert("task_id", Json::str(&self.task_id));
        o.insert("goal", Json::str(vault::redact(&self.goal)));
        o.insert("turn", Json::num(self.turn));
        o.insert("phase", Json::str(&self.phase));
        if let Some(out) = &self.last_outcome {
            o.insert("last_outcome", Json::str(out));
        }
        if let Some(c) = &self.contract {
            o.insert("contract", c.to_json());
        }
        if let Some(l) = &self.ledger {
            o.insert("ledger", l.to_json());
        }
        o.insert("context_summary", Json::str(vault::redact(&self.context_summary)));
        o.insert("context_summary_tokens", Json::num(self.context_summary_tokens));
        if let Some(p) = &self.undo_journal_path {
            o.insert("undo_journal_path", Json::str(p));
        }
        o.insert("undo_frames", Json::num(self.undo_frames));
        o.insert("usage", self.usage.to_json());
        o.insert(
            "notes",
            Json::Array(self.notes.iter().map(|n| Json::str(vault::redact(n))).collect()),
        );
        o.insert("event_seq", Json::num(self.event_seq));
        o.insert("created_ms", Json::num(self.created_ms));
        o.insert("updated_ms", Json::num(self.updated_ms));
        o
    }

    pub fn from_json(v: &Json) -> Result<Self, String> {
        let version = v
            .get("version")
            .and_then(|x| x.as_u64())
            .ok_or("checkpoint missing version")?;
        if version != CHECKPOINT_VERSION {
            return Err(format!(
                "unsupported checkpoint version {version} (expected {CHECKPOINT_VERSION})"
            ));
        }
        let task_id = v
            .get("task_id")
            .and_then(|x| x.as_str())
            .ok_or("checkpoint missing task_id")?
            .to_string();
        let goal = v
            .get("goal")
            .and_then(|x| x.as_str())
            .ok_or("checkpoint missing goal")?
            .to_string();
        let turn = v.get("turn").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        let phase = v
            .get("phase")
            .and_then(|x| x.as_str())
            .unwrap_or("idle")
            .to_string();
        if TurnState::from_str(&phase).is_none() {
            return Err(format!("checkpoint has unknown phase: {phase}"));
        }
        let last_outcome = v.get("last_outcome").and_then(|x| x.as_str()).map(str::to_string);
        let contract = match v.get("contract") {
            Some(c) => Some(TaskContract::from_json(c)?),
            None => None,
        };
        let ledger = match v.get("ledger") {
            Some(l) => Some(TodoLedger::from_json(l)?),
            None => None,
        };
        let context_summary = v
            .get("context_summary")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let context_summary_tokens = v
            .get("context_summary_tokens")
            .and_then(|x| x.as_u64())
            .unwrap_or(0) as usize;
        let undo_journal_path = v
            .get("undo_journal_path")
            .and_then(|x| x.as_str())
            .map(str::to_string);
        let undo_frames = v.get("undo_frames").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        let usage = v.get("usage").map(UsageSnapshot::from_json).unwrap_or_default();
        let notes = v
            .get("notes")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|n| n.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let event_seq = v.get("event_seq").and_then(|x| x.as_u64()).unwrap_or(0);
        let created_ms = v.get("created_ms").and_then(|x| x.as_u64()).unwrap_or(0) as u128;
        let updated_ms = v.get("updated_ms").and_then(|x| x.as_u64()).unwrap_or(0) as u128;
        Ok(Self {
            version,
            task_id,
            goal,
            turn,
            phase,
            last_outcome,
            contract,
            ledger,
            context_summary,
            context_summary_tokens,
            undo_journal_path,
            undo_frames,
            usage,
            notes,
            event_seq,
            created_ms,
            updated_ms,
        })
    }
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn envelope(payload: &Json) -> Json {
    let payload_str = payload.to_string_compact();
    let mut root = Json::object();
    root.insert("checksum", Json::str(format!("fnv1a64:{:016x}", fnv1a64(payload_str.as_bytes()))));
    root.insert("payload", payload.clone());
    root
}

fn unwrap_envelope(root: &Json) -> Result<Json, String> {
    let checksum = root
        .get("checksum")
        .and_then(|x| x.as_str())
        .ok_or("checkpoint envelope missing checksum")?;
    let payload = root
        .get("payload")
        .ok_or("checkpoint envelope missing payload")?;
    let expected = format!("fnv1a64:{:016x}", fnv1a64(payload.to_string_compact().as_bytes()));
    if checksum != expected {
        return Err(format!(
            "checkpoint checksum mismatch (got {checksum}, expected {expected}); refusing corrupted state"
        ));
    }
    Ok(payload.clone())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckpointError {
    Io(String),
    Corrupt(String),
    UnsafePath(String),
}

impl std::fmt::Display for CheckpointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CheckpointError::Io(m) => write!(f, "checkpoint io error: {m}"),
            CheckpointError::Corrupt(m) => write!(f, "checkpoint corrupt: {m}"),
            CheckpointError::UnsafePath(m) => write!(f, "checkpoint path refused: {m}"),
        }
    }
}

impl std::error::Error for CheckpointError {}

/// Store path `<workspace>/.autobuild/checkpoint.json` after refusing a
/// symlinked `.autobuild` directory or file (mirrors init/traces guards).
pub fn checkpoint_path(workspace: &Path) -> Result<PathBuf, CheckpointError> {
    let dir = workspace.join(CHECKPOINT_DIR);
    if let Ok(meta) = std::fs::symlink_metadata(&dir) {
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(CheckpointError::UnsafePath(
                ".autobuild is a symlink or not a directory".into(),
            ));
        }
    }
    let file = dir.join(CHECKPOINT_FILE);
    if let Ok(meta) = std::fs::symlink_metadata(&file) {
        if !meta.file_type().is_file() {
            return Err(CheckpointError::UnsafePath(
                "checkpoint.json is not a regular file".into(),
            ));
        }
    }
    Ok(file)
}

pub struct CheckpointStore {
    path: PathBuf,
}

impl CheckpointStore {
    pub fn new(workspace: &Path) -> Result<Self, CheckpointError> {
        Ok(Self {
            path: checkpoint_path(workspace)?,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn exists(&self) -> bool {
        self.path.is_file()
    }

    /// Atomically persist a checkpoint (temp file same directory, fsync,
    /// rename). Returns an error without touching any existing checkpoint
    /// on failure.
    pub fn save(&self, checkpoint: &Checkpoint) -> Result<(), CheckpointError> {
        let dir = self
            .path
            .parent()
            .ok_or_else(|| CheckpointError::UnsafePath("checkpoint has no parent".into()))?;
        std::fs::create_dir_all(dir).map_err(|e| CheckpointError::Io(e.to_string()))?;
        // Re-check after create in case of races/links.
        if let Ok(meta) = std::fs::symlink_metadata(dir) {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(CheckpointError::UnsafePath(
                    ".autobuild changed to symlink/non-directory".into(),
                ));
            }
        }
        let mut payload = checkpoint.clone();
        payload.updated_ms = now_unix_ms();
        // Redact once more at the persistence boundary (defense in depth
        // against callers that built state manually).
        payload.goal = vault::redact(&payload.goal);
        payload.context_summary = vault::redact(&payload.context_summary);
        let text = envelope(&payload.to_json()).to_string_compact();
        let tmp = dir.join(format!(
            ".checkpoint.{}.{}.tmp",
            std::process::id(),
            now_unix_ms()
        ));
        use std::io::Write as _;
        let write_res = (|| -> std::io::Result<()> {
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt as _;
                opts.mode(0o600);
            }
            let mut f = opts.open(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.write_all(b"\n")?;
            f.sync_all()?;
            Ok(())
        })();
        if let Err(e) = write_res {
            let _ = std::fs::remove_file(&tmp);
            return Err(CheckpointError::Io(e.to_string()));
        }
        if let Err(e) = std::fs::rename(&tmp, &self.path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(CheckpointError::Io(format!("atomic rename failed: {e}")));
        }
        // Best-effort directory fsync for crash durability of the rename.
        if let Ok(d) = std::fs::File::open(dir) {
            let _ = d.sync_all();
        }
        Ok(())
    }

    /// Load and validate a checkpoint. Missing file = `Ok(None)`;
    /// corrupt/invalid file = explicit error (never silently ignored).
    pub fn load(&self) -> Result<Option<Checkpoint>, CheckpointError> {
        let meta = match std::fs::symlink_metadata(&self.path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(CheckpointError::Io(e.to_string())),
        };
        if !meta.file_type().is_file() {
            return Err(CheckpointError::UnsafePath(
                "checkpoint.json is not a regular file".into(),
            ));
        }
        let text = std::fs::read_to_string(&self.path)
            .map_err(|e| CheckpointError::Io(e.to_string()))?;
        let root = Json::parse(&text).map_err(CheckpointError::Corrupt)?;
        let payload = unwrap_envelope(&root).map_err(CheckpointError::Corrupt)?;
        let cp = Checkpoint::from_json(&payload).map_err(CheckpointError::Corrupt)?;
        if let Some(c) = &cp.contract {
            c.validate()
                .map_err(|e| CheckpointError::Corrupt(format!("contract invalid: {e}")))?;
        }
        if let Some(l) = &cp.ledger {
            l.validate()
                .map_err(|e| CheckpointError::Corrupt(format!("ledger invalid: {e}")))?;
        }
        Ok(Some(cp))
    }

    pub fn clear(&self) -> Result<(), CheckpointError> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(CheckpointError::Io(e.to_string())),
        }
    }
}

/// Event kind helper for the runtime to emit a checkpoint event on the
/// bus without context/checkpoint coupling to a live bus instance.
pub const CHECKPOINT_EVENT_KIND: EventKind = EventKind::CheckpointSaved;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{ContextKind, ContextLedger};
    use crate::contract::{draft_contract, DraftContext};
    use crate::planner::{TodoItem, TodoLedger};

    fn tmp(name: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ab-checkpoint-{name}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_checkpoint() -> (Checkpoint, PathBuf) {
        let ws = tmp("sample");
        let contract = draft_contract(
            "write notes.txt: shipped",
            &DraftContext {
                verify_command: Some("cargo test".into()),
                constraints: Default::default(),
            },
        )
        .unwrap();
        let mut ledger = TodoLedger::new();
        ledger.add(TodoItem::new("t1", "draft contract")).unwrap();
        ledger.add(TodoItem::new("t2", "apply patch").with_deps(["t1"])).unwrap();
        ledger.start("t1").unwrap();
        ledger.complete("t1", "evidence:contract").unwrap();
        ledger.start("t2").unwrap();
        let mut ctx = ContextLedger::new(1000);
        ctx.add(ContextKind::System, "system", "rules", "system", 0);
        let cp = Checkpoint::new("ctr-test", "write notes.txt: shipped")
            .with_contract(contract)
            .with_ledger(ledger)
            .with_context(&ctx)
            .with_usage(UsageSnapshot {
                prompt_tokens: 120,
                completion_tokens: 45,
                cost_usd: 0.25,
                elapsed_ms: 900,
                turns: 3,
                ..Default::default()
            })
            .with_phase(TurnState::Verifying)
            .with_turn(3, "timeout")
            .with_notes(vec!["token=sk-secretvalue1234567890".into()])
            .with_undo_journal(&ws, 2);
        (cp, ws)
    }

    #[test]
    fn round_trips_and_restores_contract_ledger_context() {
        let (cp, ws) = sample_checkpoint();
        let store = CheckpointStore::new(&ws).unwrap();
        assert!(!store.exists());
        store.save(&cp).unwrap();
        assert!(store.exists());
        let loaded = store.load().unwrap().expect("checkpoint present");
        // Updated timestamp changes on save; all resumable state intact.
        assert_eq!(loaded.contract, cp.contract);
        assert_eq!(loaded.ledger, cp.ledger);
        assert_eq!(loaded.context_summary, cp.context_summary);
        assert_eq!(loaded.usage, cp.usage);
        assert_eq!(loaded.turn, 3);
        assert_eq!(loaded.phase, "verifying");
        assert_eq!(loaded.undo_frames, 2);
        assert_eq!(loaded.notes.len(), 1);
        assert!(!loaded.notes[0].contains("sk-secretvalue"), "{:?}", loaded.notes);
        let summary = loaded.resume_summary();
        assert!(summary.contains("Resuming task ctr-test"), "{summary}");
        assert!(summary.contains("Contract criteria:"), "{summary}");
        assert!(summary.contains("write notes.txt"), "{summary}");
        assert!(summary.contains("Ledger:"), "{summary}");
        assert!(summary.contains("t2: apply patch"), "{summary}");
        assert!(summary.contains("Context summary:"), "{summary}");
        // Contract and ledger still validate after restore.
        loaded.contract.as_ref().unwrap().validate().unwrap();
        loaded.ledger.as_ref().unwrap().validate().unwrap();
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn atomic_save_replaces_previous_and_cleans_temp_files() {
        let (mut cp, ws) = sample_checkpoint();
        let store = CheckpointStore::new(&ws).unwrap();
        store.save(&cp).unwrap();
        cp.turn = 4;
        cp.last_outcome = Some("completed".into());
        store.save(&cp).unwrap();
        let loaded = store.load().unwrap().unwrap();
        assert_eq!(loaded.turn, 4);
        assert_eq!(loaded.last_outcome.as_deref(), Some("completed"));
        let leftovers: Vec<_> = std::fs::read_dir(ws.join(".autobuild"))
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temp files leaked: {leftovers:?}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(store.path()).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "checkpoint must be private, got {mode:o}");
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn corrupt_or_tampered_checkpoint_is_rejected_not_resumed() {
        let (cp, ws) = sample_checkpoint();
        let store = CheckpointStore::new(&ws).unwrap();
        store.save(&cp).unwrap();
        let text = std::fs::read_to_string(store.path()).unwrap();
        // Tamper without updating checksum.
        let tampered = text.replace("shipped", "hijacked");
        assert_ne!(tampered, text);
        std::fs::write(store.path(), tampered).unwrap();
        match store.load() {
            Err(CheckpointError::Corrupt(m)) => assert!(m.contains("checksum"), "{m}"),
            other => panic!("tampered checkpoint not rejected: {other:?}"),
        }
        // Truncated write.
        std::fs::write(store.path(), "{\"checksum\":\"fnv").unwrap();
        assert!(matches!(store.load(), Err(CheckpointError::Corrupt(_))));
        // Missing file is normal start, not an error.
        store.clear().unwrap();
        assert!(store.load().unwrap().is_none());
        store.clear().unwrap();
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn symlinked_state_dir_or_file_is_refused() {
        let ws = tmp("symlink");
        let outside = tmp("outside");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, ws.join(".autobuild")).unwrap();
        }
        assert!(matches!(
            CheckpointStore::new(&ws),
            Err(CheckpointError::UnsafePath(_))
        ));
        #[cfg(unix)]
        {
            std::fs::remove_file(ws.join(".autobuild")).unwrap();
            std::fs::create_dir_all(ws.join(".autobuild")).unwrap();
            std::fs::write(outside.join("evil.json"), "keep").unwrap();
            std::os::unix::fs::symlink(
                outside.join("evil.json"),
                ws.join(".autobuild").join("checkpoint.json"),
            )
            .unwrap();
            assert!(matches!(
                CheckpointStore::new(&ws),
                Err(CheckpointError::UnsafePath(_))
            ));
            assert_eq!(
                std::fs::read_to_string(outside.join("evil.json")).unwrap(),
                "keep"
            );
        }
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn resuming_from_interrupted_turn_keeps_phase_semantics() {
        // A budget/timeout stop persists a terminal phase; resumption
        // summary tells the next session exactly where it stopped.
        let (mut cp, ws) = sample_checkpoint();
        cp.phase = TurnState::Cancelled.as_str().to_string();
        cp.last_outcome = Some("budget exhausted".into());
        let store = CheckpointStore::new(&ws).unwrap();
        store.save(&cp).unwrap();
        let loaded = store.load().unwrap().unwrap();
        assert_eq!(loaded.phase_state(), Some(TurnState::Cancelled));
        assert!(loaded.resume_summary().contains("budget exhausted"));
        // Reject unknown phase values on load.
        let raw = cp.to_json();
        let mut bad = raw;
        bad.insert("phase", Json::str("exploded"));
        let bad_text = envelope(&bad).to_string_compact();
        std::fs::write(store.path(), bad_text).unwrap();
        assert!(matches!(store.load(), Err(CheckpointError::Corrupt(_))));
        let _ = std::fs::remove_dir_all(&ws);
    }
}
