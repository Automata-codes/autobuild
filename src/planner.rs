//! Cognition state: durable todo ledger, planner/critic status, the
//! stuck-state classifier, and bounded hypothesis branches.
//!
//! The ledger is plan state (not chat prose): items carry status,
//! dependencies, and evidence links, serialize durably so compaction
//! cannot erase them, and render as a deterministic plan panel.
//!
//! The classifier consumes structured observations (turn, action
//! signature, progress/blocked flags) rather than magic loop counters,
//! classifies each stall class, and routes it to a recovery playbook.
//! Every recovery is recorded for later failure mining.

use crate::events::{Event, EventKind};
use crate::json::Json;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoStatus {
    Todo,
    Active,
    Blocked,
    Done,
    Abandoned,
}

impl TodoStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            TodoStatus::Todo => "todo",
            TodoStatus::Active => "active",
            TodoStatus::Blocked => "blocked",
            TodoStatus::Done => "done",
            TodoStatus::Abandoned => "abandoned",
        }
    }

    pub fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "todo" => Ok(TodoStatus::Todo),
            "active" => Ok(TodoStatus::Active),
            "blocked" => Ok(TodoStatus::Blocked),
            "done" => Ok(TodoStatus::Done),
            "abandoned" => Ok(TodoStatus::Abandoned),
            other => Err(format!("unknown todo status: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoRole {
    Planner,
    Executor,
    Critic,
}

impl TodoRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            TodoRole::Planner => "planner",
            TodoRole::Executor => "executor",
            TodoRole::Critic => "critic",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoItem {
    pub id: String,
    pub title: String,
    pub status: TodoStatus,
    pub deps: Vec<String>,
    /// Evidence ids / summaries linked to this item. A Done item must
    /// have at least one evidence entry; the critic can reopen it.
    pub evidence: Vec<String>,
    pub note: String,
}

impl TodoItem {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            status: TodoStatus::Todo,
            deps: Vec::new(),
            evidence: Vec::new(),
            note: String::new(),
        }
    }

    pub fn with_deps(mut self, deps: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.deps = deps.into_iter().map(Into::into).collect();
        self
    }

    fn to_json(&self) -> Json {
        let mut obj = Json::object();
        obj.insert("id", Json::str(&self.id));
        obj.insert("title", Json::str(&self.title));
        obj.insert("status", Json::str(self.status.as_str()));
        obj.insert(
            "deps",
            Json::Array(self.deps.iter().map(|d| Json::str(d)).collect()),
        );
        obj.insert(
            "evidence",
            Json::Array(self.evidence.iter().map(|e| Json::str(e)).collect()),
        );
        obj.insert("note", Json::str(&self.note));
        obj
    }

    fn from_json(v: &Json) -> Result<Self, String> {
        let id = v
            .get("id")
            .and_then(|x| x.as_str())
            .ok_or("todo missing id")?
            .to_string();
        let title = v
            .get("title")
            .and_then(|x| x.as_str())
            .ok_or("todo missing title")?
            .to_string();
        let status = TodoStatus::from_str(
            v.get("status").and_then(|x| x.as_str()).unwrap_or("todo"),
        )?;
        let list = |key: &str| -> Vec<String> {
            v.get(key)
                .and_then(|x| x.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|e| e.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default()
        };
        Ok(Self {
            id,
            title,
            status,
            deps: list("deps"),
            evidence: list("evidence"),
            note: v.get("note").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TodoLedger {
    pub items: Vec<TodoItem>,
    pub revision: u64,
}

impl TodoLedger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, item: TodoItem) -> Result<(), String> {
        if item.id.trim().is_empty() {
            return Err("todo id must not be empty".into());
        }
        if self.items.iter().any(|i| i.id == item.id) {
            return Err(format!("duplicate todo id: {}", item.id));
        }
        if item.title.trim().is_empty() {
            return Err(format!("todo {} has empty title", item.id));
        }
        for dep in &item.deps {
            if dep == &item.id {
                return Err(format!("todo {} depends on itself", item.id));
            }
            if !self.items.iter().any(|i| &i.id == dep) {
                return Err(format!("todo {} depends on missing item {dep}", item.id));
            }
        }
        self.items.push(item);
        self.revision += 1;
        self.validate()?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&TodoItem> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut TodoItem> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    /// Validate dependency DAG and evidence-before-done invariant.
    pub fn validate(&self) -> Result<(), String> {
        let mut state: BTreeMap<&str, u8> = BTreeMap::new();
        fn visit<'a>(
            ledger: &'a TodoLedger,
            id: &'a str,
            state: &mut BTreeMap<&'a str, u8>,
        ) -> Result<(), String> {
            match state.get(id).copied() {
                Some(1) => return Err(format!("dependency cycle involving {id}")),
                Some(2) => return Ok(()),
                _ => {}
            }
            state.insert(id, 1);
            let item = ledger
                .items
                .iter()
                .find(|i| i.id == id)
                .ok_or_else(|| format!("missing todo item {id}"))?;
            for dep in &item.deps {
                visit(ledger, dep, state)?;
            }
            state.insert(id, 2);
            Ok(())
        }
        for item in &self.items {
            if item.status == TodoStatus::Done && item.evidence.is_empty() {
                return Err(format!(
                    "todo {} is marked done without linked evidence",
                    item.id
                ));
            }
            visit(self, &item.id, &mut state)?;
            for dep in &item.deps {
                if !self.items.iter().any(|i| &i.id == dep) {
                    return Err(format!("todo {} depends on missing item {dep}", item.id));
                }
            }
        }
        Ok(())
    }

    fn deps_done(&self, item: &TodoItem) -> bool {
        item.deps.iter().all(|d| {
            self.items
                .iter()
                .find(|i| &i.id == d)
                .map(|i| i.status == TodoStatus::Done)
                .unwrap_or(false)
        })
    }

    pub fn start(&mut self, id: &str) -> Result<(), String> {
        let idx = self
            .items
            .iter()
            .position(|i| i.id == id)
            .ok_or_else(|| format!("unknown todo {id}"))?;
        let item = &self.items[idx];
        if item.status == TodoStatus::Done {
            return Err(format!("todo {id} is already done"));
        }
        if !self.deps_done(item) {
            return Err(format!("todo {id} has unfinished dependencies"));
        }
        // Single active item makes the plan panel unambiguous.
        for other in &mut self.items {
            if other.status == TodoStatus::Active && other.id != id {
                other.status = TodoStatus::Todo;
            }
        }
        self.items[idx].status = TodoStatus::Active;
        self.revision += 1;
        Ok(())
    }

    pub fn complete(&mut self, id: &str, evidence: impl Into<String>) -> Result<(), String> {
        let evidence = evidence.into();
        if evidence.trim().is_empty() {
            return Err(format!("todo {id} cannot be completed without evidence"));
        }
        let idx = self
            .items
            .iter()
            .position(|i| i.id == id)
            .ok_or_else(|| format!("unknown todo {id}"))?;
        if !self.deps_done(&self.items[idx]) {
            return Err(format!("todo {id} has unfinished dependencies"));
        }
        if self.items[idx].status == TodoStatus::Abandoned {
            return Err(format!("todo {id} is abandoned; replan instead of completing"));
        }
        self.items[idx].evidence.push(evidence);
        self.items[idx].status = TodoStatus::Done;
        self.revision += 1;
        self.validate()?;
        Ok(())
    }

    pub fn block(&mut self, id: &str, reason: impl Into<String>) -> Result<(), String> {
        let item = self
            .items
            .iter_mut()
            .find(|i| i.id == id)
            .ok_or_else(|| format!("unknown todo {id}"))?;
        if item.status == TodoStatus::Done {
            return Err(format!("todo {id} is done; reopen before blocking"));
        }
        item.status = TodoStatus::Blocked;
        item.note = reason.into();
        self.revision += 1;
        Ok(())
    }

    pub fn abandon(&mut self, id: &str, reason: impl Into<String>) -> Result<(), String> {
        let item = self
            .items
            .iter_mut()
            .find(|i| i.id == id)
            .ok_or_else(|| format!("unknown todo {id}"))?;
        if item.status == TodoStatus::Done {
            return Err(format!("todo {id} is done; cannot abandon"));
        }
        item.status = TodoStatus::Abandoned;
        item.note = reason.into();
        self.revision += 1;
        Ok(())
    }

    /// Critic pass: reopen a done item when review finds a gap. The
    /// existing evidence stays as history; the item returns to Todo.
    pub fn reopen(&mut self, id: &str, reason: impl Into<String>) -> Result<(), String> {
        let item = self
            .items
            .iter_mut()
            .find(|i| i.id == id)
            .ok_or_else(|| format!("unknown todo {id}"))?;
        item.status = TodoStatus::Todo;
        item.note = reason.into();
        self.revision += 1;
        Ok(())
    }

    pub fn all_done(&self) -> bool {
        !self.items.is_empty() && self.items.iter().all(|i| i.status == TodoStatus::Done)
    }

    pub fn render_panel(&self) -> String {
        if self.items.is_empty() {
            return "Plan: (empty)\n".to_string();
        }
        let mut out = String::new();
        out.push_str(&format!("Plan (rev {}):\n", self.revision));
        for item in &self.items {
            let mark = match item.status {
                TodoStatus::Todo => "[ ]",
                TodoStatus::Active => "[>]",
                TodoStatus::Blocked => "[!]",
                TodoStatus::Done => "[x]",
                TodoStatus::Abandoned => "[-]",
            };
            out.push_str(&format!("{mark} {}: {} ({})", item.id, item.title, item.status.as_str()));
            if !item.deps.is_empty() {
                out.push_str(&format!(" deps={}", item.deps.join(",")));
            }
            if !item.evidence.is_empty() {
                out.push_str(&format!(" evidence={}", item.evidence.join(",")));
            }
            if !item.note.is_empty() {
                out.push_str(&format!(" note={:?}", item.note));
            }
            out.push('\n');
        }
        out
    }

    pub fn to_json(&self) -> Json {
        let mut obj = Json::object();
        obj.insert("revision", Json::num(self.revision));
        obj.insert(
            "items",
            Json::Array(self.items.iter().map(|i| i.to_json()).collect()),
        );
        obj
    }

    pub fn from_json(v: &Json) -> Result<Self, String> {
        let revision = v.get("revision").and_then(|x| x.as_u64()).unwrap_or(0);
        let items = v
            .get("items")
            .and_then(|x| x.as_array())
            .ok_or("ledger missing items")?
            .iter()
            .map(TodoItem::from_json)
            .collect::<Result<Vec<_>, _>>()?;
        let ledger = Self { items, revision };
        // Structural validation only (dependency graph); abandoned/done
        // evidence invariant checked as well.
        ledger.validate()?;
        Ok(ledger)
    }

    pub fn to_json_string(&self) -> String {
        self.to_json().to_string_compact()
    }

    pub fn from_json_str(s: &str) -> Result<Self, String> {
        Self::from_json(&Json::parse(s)?)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepObservation {
    pub turn: usize,
    /// Stable fingerprint of the action/tool call attempted.
    pub action_sig: String,
    pub succeeded: bool,
    pub made_progress: bool,
    pub blocked_external: bool,
    pub waiting_input: bool,
    pub budget_exhausted: bool,
}

impl StepObservation {
    pub fn tool(turn: usize, sig: impl Into<String>, succeeded: bool, made_progress: bool) -> Self {
        Self {
            turn,
            action_sig: sig.into(),
            succeeded,
            made_progress,
            blocked_external: false,
            waiting_input: false,
            budget_exhausted: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StallClass {
    Repetition,
    NoProgress,
    Oscillation,
    BlockedExternal,
    WaitingInput,
    BudgetExhausted,
}

impl StallClass {
    pub fn as_str(&self) -> &'static str {
        match self {
            StallClass::Repetition => "repetition",
            StallClass::NoProgress => "no-progress",
            StallClass::Oscillation => "oscillation",
            StallClass::BlockedExternal => "blocked-on-external",
            StallClass::WaitingInput => "waiting-on-input",
            StallClass::BudgetExhausted => "budget-exhausted",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAction {
    Backtrack,
    Replan,
    ChangeStrategy,
    RequestEscalation,
    StopWithSummary,
}

impl RecoveryAction {
    pub fn as_str(&self) -> &'static str {
        match self {
            RecoveryAction::Backtrack => "backtrack",
            RecoveryAction::Replan => "replan",
            RecoveryAction::ChangeStrategy => "change-strategy",
            RecoveryAction::RequestEscalation => "request-escalation",
            RecoveryAction::StopWithSummary => "stop-with-summary",
        }
    }
}

impl StallClass {
    pub fn recovery(&self) -> RecoveryAction {
        match self {
            StallClass::Repetition => RecoveryAction::Backtrack,
            StallClass::NoProgress => RecoveryAction::ChangeStrategy,
            StallClass::Oscillation => RecoveryAction::Backtrack,
            StallClass::BlockedExternal => RecoveryAction::RequestEscalation,
            StallClass::WaitingInput => RecoveryAction::RequestEscalation,
            StallClass::BudgetExhausted => RecoveryAction::StopWithSummary,
        }
    }

    pub fn playbook(&self) -> &'static str {
        match self {
            StallClass::Repetition => "abandon the repeated branch and try an alternative hypothesis",
            StallClass::NoProgress => "change strategy: write a failing test, read another file, or switch tool",
            StallClass::Oscillation => "backtrack to the last known-good state and pick one direction",
            StallClass::BlockedExternal => "request operator escalation with a decision packet",
            StallClass::WaitingInput => "ask the operator for the missing input instead of waiting",
            StallClass::BudgetExhausted => "stop with a summary and checkpoint notes; resume with a larger budget",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StuckSignal {
    pub class: StallClass,
    pub turn: usize,
    pub recovery: RecoveryAction,
    pub playbook: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryRecord {
    pub turn: usize,
    pub class: StallClass,
    pub action: RecoveryAction,
    pub detail: String,
    pub resolved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassifierConfig {
    pub repeated_failure_limit: usize,
    pub repeated_success_limit: usize,
    pub no_progress_limit: usize,
    pub oscillation_window: usize,
}

impl Default for ClassifierConfig {
    fn default() -> Self {
        Self {
            repeated_failure_limit: 3,
            repeated_success_limit: 2,
            no_progress_limit: 4,
            oscillation_window: 4,
        }
    }
}

pub struct StuckClassifier {
    config: ClassifierConfig,
    observations: Vec<StepObservation>,
    failed_sig_counts: BTreeMap<String, usize>,
    success_runs: BTreeMap<String, usize>,
    consecutive_no_progress: usize,
    emitted_turns: Vec<(usize, StallClass)>,
    recoveries: Vec<RecoveryRecord>,
}

impl Default for StuckClassifier {
    fn default() -> Self {
        Self::new(ClassifierConfig::default())
    }
}

impl StuckClassifier {
    pub fn new(config: ClassifierConfig) -> Self {
        Self {
            config,
            observations: Vec::new(),
            failed_sig_counts: BTreeMap::new(),
            success_runs: BTreeMap::new(),
            consecutive_no_progress: 0,
            emitted_turns: Vec::new(),
            recoveries: Vec::new(),
        }
    }

    pub fn observations(&self) -> &[StepObservation] {
        &self.observations
    }

    pub fn recoveries(&self) -> &[RecoveryRecord] {
        &self.recoveries
    }

    /// Observe one step and return a stall signal when a classifier
    /// threshold is crossed. Signals are edge-triggered per episode to
    /// avoid spamming one recovery per identical step.
    pub fn observe(&mut self, obs: StepObservation) -> Option<StuckSignal> {
        self.observations.push(obs.clone());
        if obs.budget_exhausted {
            return self.emit(obs.turn, StallClass::BudgetExhausted, "budget exhaustion reported", &obs);
        }
        if obs.waiting_input {
            return self.emit(obs.turn, StallClass::WaitingInput, "agent is waiting on operator input", &obs);
        }
        if obs.blocked_external {
            return self.emit(obs.turn, StallClass::BlockedExternal, "dependency/service blocked externally", &obs);
        }
        if obs.succeeded {
            self.failed_sig_counts.clear();
            self.consecutive_no_progress = 0;
            let run = self.success_runs.entry(obs.action_sig.clone()).or_insert(0);
            // A successful identical action repeated still makes no
            // progress if the observation says so; otherwise reset the
            // success run so ordinary repeated reads don't false-fire.
            if !obs.made_progress {
                *run += 1;
            } else {
                *run = 0;
            }
            if *run >= self.config.repeated_success_limit {
                let detail = format!(
                    "identical successful action {:?} repeated {} times without progress",
                    obs.action_sig, *run
                );
                *run = 0;
                return self.emit(obs.turn, StallClass::Repetition, detail, &obs);
            }
            return None;
        }
        // Failed step.
        self.success_runs.clear();
        if !obs.made_progress {
            self.consecutive_no_progress += 1;
        } else {
            self.consecutive_no_progress = 0;
        }
        let count = self.failed_sig_counts.entry(obs.action_sig.clone()).or_insert(0);
        *count += 1;
        let fail_count = *count;
        if fail_count >= self.config.repeated_failure_limit {
            *count = 0;
            self.consecutive_no_progress = 0;
            let detail = format!(
                "identical failed action {:?} repeated {} times",
                obs.action_sig, fail_count
            );
            return self.emit(obs.turn, StallClass::Repetition, detail, &obs);
        }
        // Oscillation: window of action signatures alternates A,B,A,B.
        if self.config.oscillation_window >= 4 && self.observations.len() >= self.config.oscillation_window {
            let window = &self.observations[self.observations.len() - self.config.oscillation_window..];
            let sigs: Vec<&str> = window.iter().map(|o| o.action_sig.as_str()).collect();
            let a = sigs[0];
            let b = sigs[1];
            if a != b
                && sigs.iter().enumerate().all(|(i, s)| if i % 2 == 0 { *s == a } else { *s == b })
                && window.iter().all(|o| !o.succeeded)
            {
                let detail = format!("oscillation between {:?} and {:?}", a, b);
                self.consecutive_no_progress = 0;
                return self.emit(obs.turn, StallClass::Oscillation, detail, &obs);
            }
        }
        if self.consecutive_no_progress >= self.config.no_progress_limit {
            self.consecutive_no_progress = 0;
            self.failed_sig_counts.clear();
            let detail = format!(
                "{} consecutive steps made no progress",
                self.config.no_progress_limit
            );
            return self.emit(obs.turn, StallClass::NoProgress, detail, &obs);
        }
        None
    }

    fn emit(
        &mut self,
        turn: usize,
        class: StallClass,
        detail: impl Into<String>,
        _obs: &StepObservation,
    ) -> Option<StuckSignal> {
        let detail = detail.into();
        if self.emitted_turns.iter().any(|(t, c)| *t == turn && *c == class) {
            return None;
        }
        self.emitted_turns.push((turn, class));
        let signal = StuckSignal {
            class,
            turn,
            recovery: class.recovery(),
            playbook: class.playbook(),
            detail: detail.clone(),
        };
        self.recoveries.push(RecoveryRecord {
            turn,
            class,
            action: signal.recovery,
            detail,
            resolved: false,
        });
        Some(signal)
    }

    /// Record an externally routed recovery (for example a branch
    /// budget exhaustion) in the same recovery journal as classifier
    /// signals. Returns the journal index.
    pub fn record_recovery(
        &mut self,
        turn: usize,
        class: StallClass,
        action: RecoveryAction,
        detail: impl Into<String>,
    ) -> usize {
        self.recoveries.push(RecoveryRecord {
            turn,
            class,
            action,
            detail: detail.into(),
            resolved: false,
        });
        self.recoveries.len() - 1
    }

    /// Record that a recovery playbook was applied/resolved. This is
    /// the data the improvement engine mines later.
    pub fn note_resolution(&mut self, index: usize, resolved: bool) {
        if let Some(r) = self.recoveries.get_mut(index) {
            r.resolved = resolved;
        }
    }

    /// Replay a sequence and return the first signal, if any.
    pub fn classify_sequence(config: ClassifierConfig, observations: &[StepObservation]) -> Option<StuckSignal> {
        let mut classifier = Self::new(config);
        for obs in observations {
            if let Some(sig) = classifier.observe(obs.clone()) {
                return Some(sig);
            }
        }
        None
    }

    /// Convert typed runtime events (from the event bus) into stall
    /// observations for the replay/event-driven path. Only tool
    /// completion / policy / budget events are relevant.
    pub fn from_events(events: &[Event]) -> Vec<StepObservation> {
        let mut out = Vec::new();
        for e in events {
            let turn = e.turn;
            match e.kind {
                EventKind::ToolCompleted => {
                    let sig = e
                        .data
                        .get("signature")
                        .cloned()
                        .or_else(|| e.data.get("tool").cloned())
                        .unwrap_or_else(|| e.message.clone());
                    let ok = e.data.get("ok").map(|v| v == "true").unwrap_or(false);
                    let progress = e.data.get("progress").map(|v| v == "true").unwrap_or(ok);
                    out.push(StepObservation::tool(turn, sig, ok, progress));
                }
                EventKind::BudgetExhausted => {
                    let mut o = StepObservation::tool(turn, "budget", false, false);
                    o.budget_exhausted = true;
                    out.push(o);
                }
                _ => {}
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchStatus {
    Active,
    Succeeded,
    Abandoned,
}

impl BranchStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            BranchStatus::Active => "active",
            BranchStatus::Succeeded => "succeeded",
            BranchStatus::Abandoned => "abandoned",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HypothesisBranch {
    pub id: String,
    pub hypothesis: String,
    pub status: BranchStatus,
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchDecision {
    /// Branch abandoned; retry with a fresh alternative within budget.
    Retry {
        abandoned_id: String,
        attempts_used: usize,
        attempts_remaining: usize,
        recovery: RecoveryAction,
    },
    /// Branch abandoned and the branch budget is exhausted: stop
    /// looping, escalate/replan with all abandoned evidence attached.
    Exhausted {
        abandoned_ids: Vec<String>,
        evidence: Vec<String>,
        recovery: RecoveryAction,
    },
}

/// Bounded branch exploration for one ledger item: each failed
/// hypothesis is marked abandoned with its evidence, replaced by a new
/// branch while budget remains, and finally yields an escalation signal
/// instead of grinding forever.
#[derive(Debug, Clone)]
pub struct BranchTracker {
    pub budget: usize,
    pub branches: Vec<HypothesisBranch>,
    active: Option<usize>,
    next_id: usize,
}

impl BranchTracker {
    pub fn new(budget: usize) -> Self {
        Self {
            budget: budget.max(1),
            branches: Vec::new(),
            active: None,
            next_id: 1,
        }
    }

    pub fn active(&self) -> Option<&HypothesisBranch> {
        self.active.and_then(|i| self.branches.get(i))
    }

    pub fn abandoned_count(&self) -> usize {
        self.branches
            .iter()
            .filter(|b| b.status == BranchStatus::Abandoned)
            .count()
    }

    pub fn start_branch(&mut self, hypothesis: impl Into<String>) -> Result<String, String> {
        if self.active.is_some() {
            return Err("a branch is already active; fail or succeed it first".into());
        }
        if self.abandoned_count() >= self.budget {
            return Err("branch budget exhausted; replan or escalate".into());
        }
        let id = format!("b{}", self.next_id);
        self.next_id += 1;
        self.branches.push(HypothesisBranch {
            id: id.clone(),
            hypothesis: hypothesis.into(),
            status: BranchStatus::Active,
            evidence: Vec::new(),
        });
        self.active = Some(self.branches.len() - 1);
        Ok(id)
    }

    pub fn fail_active(&mut self, evidence: impl Into<String>) -> Result<BranchDecision, String> {
        let Some(idx) = self.active else {
            return Err("no active branch to fail".into());
        };
        let evidence = evidence.into();
        if evidence.trim().is_empty() {
            return Err("failed branch requires evidence".into());
        }
        self.active = None;
        self.branches[idx].status = BranchStatus::Abandoned;
        self.branches[idx].evidence.push(evidence.clone());
        let abandoned_id = self.branches[idx].id.clone();
        let used = self.abandoned_count();
        if used >= self.budget {
            let abandoned_ids = self
                .branches
                .iter()
                .filter(|b| b.status == BranchStatus::Abandoned)
                .map(|b| b.id.clone())
                .collect();
            let evidence = self
                .branches
                .iter()
                .filter(|b| b.status == BranchStatus::Abandoned)
                .flat_map(|b| b.evidence.iter().cloned())
                .collect();
            Ok(BranchDecision::Exhausted {
                abandoned_ids,
                evidence,
                recovery: RecoveryAction::RequestEscalation,
            })
        } else {
            Ok(BranchDecision::Retry {
                abandoned_id,
                attempts_used: used,
                attempts_remaining: self.budget - used,
                recovery: RecoveryAction::Backtrack,
            })
        }
    }

    pub fn succeed_active(&mut self, evidence: impl Into<String>) -> Result<String, String> {
        let Some(idx) = self.active else {
            return Err("no active branch to succeed".into());
        };
        let evidence = evidence.into();
        if evidence.trim().is_empty() {
            return Err("successful branch requires evidence".into());
        }
        self.active = None;
        self.branches[idx].status = BranchStatus::Succeeded;
        self.branches[idx].evidence.push(evidence);
        Ok(self.branches[idx].id.clone())
    }

    pub fn abandoned_summary(&self) -> Vec<String> {
        self.branches
            .iter()
            .filter(|b| b.status == BranchStatus::Abandoned)
            .map(|b| format!("{}: {} [{}]", b.id, b.hypothesis, b.evidence.join("; ")))
            .collect()
    }
}

/// Critic pass result used before any done claim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CriticVerdict {
    pub passed: bool,
    pub findings: Vec<String>,
    pub reopen_items: Vec<String>,
}

impl CriticVerdict {
    pub fn pass(findings: Vec<String>) -> Self {
        Self {
            passed: true,
            findings,
            reopen_items: Vec::new(),
        }
    }

    pub fn fail(findings: Vec<String>, reopen_items: Vec<String>) -> Self {
        Self {
            passed: false,
            findings,
            reopen_items,
        }
    }
}

/// Deterministic critic over contract + ledger + evidence ids. It is
/// the always-available baseline; a model critic can supplement it but
/// cannot waive its checks.
pub fn deterministic_critic(
    contract: &crate::contract::TaskContract,
    ledger: &TodoLedger,
    evidence_ids: &[String],
    diff_touched_paths: &[String],
) -> CriticVerdict {
    let mut findings = Vec::new();
    let mut reopen = Vec::new();
    if contract.validate().is_err() {
        findings.push("contract is invalid".to_string());
    }
    if ledger.items.is_empty() {
        findings.push("todo ledger has no items".to_string());
    }
    for item in &ledger.items {
        if item.status == TodoStatus::Done && item.evidence.is_empty() {
            findings.push(format!("item {} is done without evidence", item.id));
            reopen.push(item.id.clone());
        }
    }
    if !ledger.items.is_empty() && !ledger.all_done() {
        findings.push("ledger has unfinished items".to_string());
    }
    if evidence_ids.is_empty() {
        findings.push("no evidence recorded".to_string());
    }
    for c in &contract.criteria {
        if !evidence_ids.iter().any(|e| e.contains(&c.id)) {
            findings.push(format!("criterion {} has no evidence link", c.id));
        }
    }
    for path in diff_touched_paths {
        if !path
            .trim_start_matches("./")
            .is_empty()
            && path.starts_with('/')
        {
            findings.push(format!("diff touches absolute path {path}"));
        }
    }
    if findings.is_empty() {
        CriticVerdict::pass(vec!["deterministic checks passed".to_string()])
    } else {
        CriticVerdict::fail(findings, reopen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{draft_contract, DraftContext};

    #[test]
    fn ledger_dependencies_evidence_and_panel() {
        let mut ledger = TodoLedger::new();
        ledger.add(TodoItem::new("t1", "inspect repo")).unwrap();
        ledger
            .add(TodoItem::new("t2", "implement change").with_deps(["t1"]))
            .unwrap();
        // Cannot start before dependency done.
        assert!(ledger.start("t2").is_err());
        ledger.start("t1").unwrap();
        // Done requires evidence.
        assert!(ledger.complete("t1", "").is_err());
        ledger.complete("t1", "ev:read:abc").unwrap();
        assert!(ledger.start("t2").is_ok());
        assert!(ledger.complete("t2", "ev:edit:def").is_ok());
        assert!(ledger.all_done());
        // Critic can reopen a done item.
        ledger.reopen("t2", "critic found missing test").unwrap();
        assert_eq!(ledger.get("t2").unwrap().status, TodoStatus::Todo);
        assert!(!ledger.all_done());
        // Cycle detection.
        let mut cyclic = TodoLedger::new();
        cyclic
            .items
            .push(TodoItem::new("a", "a").with_deps(["b"]));
        cyclic
            .items
            .push(TodoItem::new("b", "b").with_deps(["a"]));
        assert!(cyclic.validate().unwrap_err().contains("cycle"));
        // Duplicate ids and missing deps refused.
        let mut dup = TodoLedger::new();
        dup.add(TodoItem::new("x", "one")).unwrap();
        assert!(dup.add(TodoItem::new("x", "two")).is_err());
        assert!(dup.add(TodoItem::new("y", "y").with_deps(["nope"])).is_err());
        let panel = ledger.render_panel();
        assert!(panel.contains("Plan (rev"));
        assert!(panel.contains("t1: inspect repo"));
        assert!(panel.contains("t2: implement change"));
    }

    #[test]
    fn ledger_survives_compaction_round_trip() {
        let mut ledger = TodoLedger::new();
        ledger.add(TodoItem::new("t1", "draft contract")).unwrap();
        ledger
            .add(TodoItem::new("t2", "apply patch").with_deps(["t1"]))
            .unwrap();
        ledger.start("t1").unwrap();
        ledger.complete("t1", "contract:draft").unwrap();
        ledger.start("t2").unwrap();
        let json = ledger.to_json_string();
        let restored = TodoLedger::from_json_str(&json).expect("restore ledger");
        assert_eq!(restored, ledger);
        assert_eq!(restored.render_panel(), ledger.render_panel());
        // A compacted transcript only keeps 6 turns of chat; the ledger
        // round-trip above is the state that survives by construction.
        let mut compacted_context = String::from("[compacted summary]\n");
        compacted_context.push_str(&restored.render_panel());
        assert!(compacted_context.contains("[>]"));
        // Malformed JSON fails closed.
        assert!(TodoLedger::from_json_str("{}").is_err());
        assert!(TodoLedger::from_json_str("not json").is_err());
    }

    #[test]
    fn classifier_resolves_each_stall_class_within_bounded_turns() {
        // Every class has a deterministic route and a bounded turn.
        let mut budget = StuckClassifier::new(ClassifierConfig::default());
        let mut o = StepObservation::tool(1, "run_shell", false, false);
        o.budget_exhausted = true;
        let s = budget.observe(o).expect("budget signal");
        assert_eq!(s.class, StallClass::BudgetExhausted);
        assert_eq!(s.recovery, RecoveryAction::StopWithSummary);
        assert_eq!(s.turn, 1);

        let mut wait = StuckClassifier::default();
        let mut o = StepObservation::tool(1, "approval", false, false);
        o.waiting_input = true;
        let s = wait.observe(o).expect("waiting signal");
        assert_eq!(s.class, StallClass::WaitingInput);
        assert_eq!(s.recovery, RecoveryAction::RequestEscalation);

        let mut blocked = StuckClassifier::default();
        let mut o = StepObservation::tool(1, "mcp_call", false, false);
        o.blocked_external = true;
        let s = blocked.observe(o).expect("blocked signal");
        assert_eq!(s.class, StallClass::BlockedExternal);
        assert_eq!(s.recovery, RecoveryAction::RequestEscalation);

        // Repetition: 3 identical failed signatures reach threshold on
        // turn 3 (bounded by repeated_failure_limit).
        let repeat_obs: Vec<_> = (1..=3)
            .map(|t| StepObservation::tool(t, "edit:a=>b", false, false))
            .collect();
        let s = StuckClassifier::classify_sequence(ClassifierConfig::default(), &repeat_obs)
            .expect("repetition signal");
        assert_eq!(s.class, StallClass::Repetition);
        assert_eq!(s.turn, 3);
        assert_eq!(s.recovery, RecoveryAction::Backtrack);
        assert!(s.playbook.contains("alternative"));

        // Oscillation: A,B,A,B failures detected within window on turn 4.
        let osc: Vec<_> = [(1, "A"), (2, "B"), (3, "A"), (4, "B")]
            .into_iter()
            .map(|(t, sig)| StepObservation::tool(t, sig, false, false))
            .collect();
        let s = StuckClassifier::classify_sequence(ClassifierConfig::default(), &osc)
            .expect("oscillation signal");
        assert_eq!(s.class, StallClass::Oscillation);
        assert_eq!(s.turn, 4);
        assert_eq!(s.recovery, RecoveryAction::Backtrack);

        // No-progress: 4 distinct failed actions that never advance.
        let no_prog: Vec<_> = (1..=4)
            .map(|t| StepObservation::tool(t, format!("probe-{t}"), false, false))
            .collect();
        let s = StuckClassifier::classify_sequence(ClassifierConfig::default(), &no_prog)
            .expect("no-progress signal");
        assert_eq!(s.class, StallClass::NoProgress);
        assert_eq!(s.turn, 4);
        assert_eq!(s.recovery, RecoveryAction::ChangeStrategy);
        assert!(s.playbook.contains("another file"));
    }

    #[test]
    fn classifier_records_and_resolves_recoveries() {
        let mut c = StuckClassifier::default();
        for t in 1..=3 {
            let sig = c.observe(StepObservation::tool(t, "edit:x", false, false));
            if t < 3 {
                assert!(sig.is_none());
            } else {
                let s = sig.unwrap();
                assert_eq!(s.class, StallClass::Repetition);
            }
        }
        assert_eq!(c.recoveries().len(), 1);
        let rec = &c.recoveries()[0];
        assert_eq!(rec.action, RecoveryAction::Backtrack);
        assert!(!rec.resolved);
        c.note_resolution(0, true);
        assert!(c.recoveries()[0].resolved);
        // Successful progress resets failure counters.
        let mut fresh = StuckClassifier::default();
        assert!(fresh.observe(StepObservation::tool(1, "edit", false, false)).is_none());
        assert!(fresh.observe(StepObservation::tool(2, "edit", false, false)).is_none());
        assert!(fresh.observe(StepObservation::tool(3, "read", true, true)).is_none());
        assert!(fresh.observe(StepObservation::tool(4, "edit", false, false)).is_none());
    }

    #[test]
    fn classifier_builds_observations_from_event_bus() {
        let mut bus = crate::events::EventBus::new();
        let mut data = BTreeMap::new();
        data.insert("tool".into(), "edit_file".into());
        data.insert("ok".into(), "true".into());
        data.insert("progress".into(), "true".into());
        bus.emit_data(1, EventKind::ToolCompleted, "runtime", "ok", data);
        let events = bus.events().to_vec();
        let obs = StuckClassifier::from_events(&events);
        assert_eq!(obs.len(), 1);
        assert_eq!(obs[0].action_sig, "edit_file");
        assert!(obs[0].succeeded);
        assert!(obs[0].made_progress);
    }

    #[test]
    fn branch_budget_abandons_failing_branch_and_records_recovery() {
        // Replay a loop case that defeats old signature guards: every
        // attempt is a different action signature, so an identical-call
        // guard never fires. BranchTracker still bounds the grinding
        // and replaces each failed branch until budget exhaustion.
        let mut tracker = BranchTracker::new(3);
        let mut classifier = StuckClassifier::default();
        let mut turn = 0usize;
        let mut decisions = Vec::new();
        let mut exhausted = false;
        for hypothesis in [
            "edit anchor A",
            "edit anchor B",
            "edit anchor C",
            "edit anchor D",
        ] {
            turn += 1;
            if tracker.start_branch(hypothesis).is_err() {
                break;
            }
            let decision = tracker
                .fail_active(format!("attempt {turn} failed: test still red"))
                .unwrap();
            decisions.push(decision.clone());
            if let BranchDecision::Exhausted {
                abandoned_ids,
                evidence,
                recovery,
            } = &decision
            {
                assert_eq!(abandoned_ids.len(), 3);
                assert_eq!(evidence.len(), 3);
                assert_eq!(*recovery, RecoveryAction::RequestEscalation);
                let idx = classifier.record_recovery(
                    turn,
                    StallClass::NoProgress,
                    *recovery,
                    format!("branch budget exhausted: {}", abandoned_ids.join(",")),
                );
                classifier.note_resolution(idx, true);
                exhausted = true;
                break;
            }
        }
        assert!(exhausted, "branch budget never stopped the loop: {decisions:?}");
        assert_eq!(tracker.abandoned_count(), 3);
        assert_eq!(tracker.abandoned_summary().len(), 3);
        // All branches marked abandoned, none active, no 4th attempt.
        assert!(tracker.branches.iter().all(|b| b.status == BranchStatus::Abandoned));
        assert!(tracker.start_branch("edit anchor D").is_err());
        // Failed branch without evidence is refused.
        let mut t2 = BranchTracker::new(2);
        t2.start_branch("h").unwrap();
        assert!(t2.fail_active("").is_err());
        // Success path.
        t2.succeed_active("verification green").unwrap();
        assert_eq!(t2.branches[0].status, BranchStatus::Succeeded);
        assert!(t2.active().is_none());
    }

    #[test]
    fn deterministic_critic_blocks_done_without_evidence() {
        let contract = draft_contract(
            "write a.txt: hello",
            &DraftContext {
                verify_command: Some("cargo test".into()),
                constraints: Default::default(),
            },
        )
        .unwrap();
        let mut ledger = TodoLedger::new();
        ledger.add(TodoItem::new("t1", "write a.txt")).unwrap();
        ledger.start("t1").unwrap();
        ledger.complete("t1", "ev:write").unwrap();
        let bad = deterministic_critic(&contract, &ledger, &["ev:write".into()], &[]);
        assert!(!bad.passed);
        assert!(bad.findings.iter().any(|f| f.contains("no evidence link")));
        // Open item reopens.
        ledger.reopen("t1", "reopened").unwrap();
        let bad2 = deterministic_critic(&contract, &ledger, &[], &["/etc/passwd".into()]);
        assert!(!bad2.passed);
        assert!(bad2.findings.iter().any(|f| f.contains("unfinished")));
        assert!(bad2.findings.iter().any(|f| f.contains("absolute path")));
        // Evidence linked for every criterion and done ledger passes.
        let mut good_ledger = TodoLedger::new();
        good_ledger.add(TodoItem::new("t1", "write a.txt")).unwrap();
        good_ledger.start("t1").unwrap();
        good_ledger.complete("t1", "evidence: c1 c2").unwrap();
        let evidence = vec![
            "criterion:c1=pass".to_string(),
            "criterion:c2=pass".to_string(),
        ];
        let good = deterministic_critic(&contract, &good_ledger, &evidence, &["a.txt".into()]);
        assert!(good.passed, "{:?}", good.findings);
    }
}
