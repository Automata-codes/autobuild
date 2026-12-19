//! Durable task contract: goal, checkable acceptance criteria, and
//! constraints. Every later layer (planner, evidence gate, critic,
//! evaluation) reads this structure instead of inferring intent from
//! chat prose.
//!
//! Contract drafting is deliberately strict: when a request does not
//! yield at least one mechanically checkable criterion, drafting
//! returns an `Escalation` decision packet rather than guessing. A
//! contract is also validated before any execution; empty goals,
//! vague criteria, and escaping paths fail closed.

use crate::json::Json;
use std::collections::BTreeSet;
use std::path::{Component, Path};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CriterionCheck {
    FileExists {
        path: String,
    },
    FileContains {
        path: String,
        needle: String,
    },
    FileNotContains {
        path: String,
        needle: String,
    },
    VerifyCommand {
        command: String,
    },
    CommandExit {
        command: String,
        expected_code: i32,
    },
}

impl CriterionCheck {
    pub fn is_checkable(&self) -> bool {
        match self {
            CriterionCheck::FileExists { path } => valid_rel_path(path),
            CriterionCheck::FileContains { path, needle }
            | CriterionCheck::FileNotContains { path, needle } => {
                valid_rel_path(path) && !needle.is_empty()
            }
            CriterionCheck::VerifyCommand { command } => !command.trim().is_empty(),
            CriterionCheck::CommandExit { command, .. } => !command.trim().is_empty(),
        }
    }

    pub fn describe(&self) -> String {
        match self {
            CriterionCheck::FileExists { path } => format!("{path} exists"),
            CriterionCheck::FileContains { path, needle } => {
                format!("{path} contains {:?}", truncate(needle, 60))
            }
            CriterionCheck::FileNotContains { path, needle } => {
                format!("{path} does not contain {:?}", truncate(needle, 60))
            }
            CriterionCheck::VerifyCommand { command } => {
                format!("verify `{}` exits 0", truncate(command, 80))
            }
            CriterionCheck::CommandExit {
                command,
                expected_code,
            } => format!("`{}` exits {}", truncate(command, 80), expected_code),
        }
    }

    pub fn to_json(&self) -> Json {
        let mut obj = Json::object();
        match self {
            CriterionCheck::FileExists { path } => {
                obj.insert("kind", Json::str("file_exists"));
                obj.insert("path", Json::str(path));
            }
            CriterionCheck::FileContains { path, needle } => {
                obj.insert("kind", Json::str("file_contains"));
                obj.insert("path", Json::str(path));
                obj.insert("needle", Json::str(needle));
            }
            CriterionCheck::FileNotContains { path, needle } => {
                obj.insert("kind", Json::str("file_not_contains"));
                obj.insert("path", Json::str(path));
                obj.insert("needle", Json::str(needle));
            }
            CriterionCheck::VerifyCommand { command } => {
                obj.insert("kind", Json::str("verify"));
                obj.insert("command", Json::str(command));
            }
            CriterionCheck::CommandExit {
                command,
                expected_code,
            } => {
                obj.insert("kind", Json::str("command_exit"));
                obj.insert("command", Json::str(command));
                obj.insert("expected_code", Json::num(expected_code));
            }
        }
        obj
    }

    pub fn from_json(v: &Json) -> Result<Self, String> {
        let kind = v.get("kind").and_then(|k| k.as_str()).ok_or("criterion missing kind")?;
        let req_str = |key: &str| -> Result<String, String> {
            v.get(key)
                .and_then(|s| s.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| format!("criterion {kind} missing {key}"))
        };
        match kind {
            "file_exists" => Ok(CriterionCheck::FileExists { path: req_str("path")? }),
            "file_contains" => Ok(CriterionCheck::FileContains {
                path: req_str("path")?,
                needle: req_str("needle")?,
            }),
            "file_not_contains" => Ok(CriterionCheck::FileNotContains {
                path: req_str("path")?,
                needle: req_str("needle")?,
            }),
            "verify" => Ok(CriterionCheck::VerifyCommand {
                command: req_str("command")?,
            }),
            "command_exit" => {
                let code = v
                    .get("expected_code")
                    .and_then(|c| c.as_i64())
                    .ok_or("criterion command_exit missing expected_code")?;
                Ok(CriterionCheck::CommandExit {
                    command: req_str("command")?,
                    expected_code: code as i32,
                })
            }
            other => Err(format!("unknown criterion kind: {other}")),
        }
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}...", s.chars().take(max).collect::<String>())
    }
}

fn valid_rel_path(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty() || Path::new(trimmed).is_absolute() {
        return false;
    }
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            _ => return false,
        }
    }
    true
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptanceCriterion {
    pub id: String,
    pub description: String,
    pub check: CriterionCheck,
}

impl AcceptanceCriterion {
    pub fn new(id: impl Into<String>, description: impl Into<String>, check: CriterionCheck) -> Self {
        Self {
            id: id.into(),
            description: description.into(),
            check,
        }
    }

    pub fn to_json(&self) -> Json {
        let mut obj = Json::object();
        obj.insert("id", Json::str(&self.id));
        obj.insert("description", Json::str(&self.description));
        obj.insert("check", self.check.to_json());
        obj
    }

    pub fn from_json(v: &Json) -> Result<Self, String> {
        let id = v
            .get("id")
            .and_then(|x| x.as_str())
            .ok_or("criterion missing id")?
            .to_string();
        let description = v
            .get("description")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let check = CriterionCheck::from_json(v.get("check").ok_or("criterion missing check")?)?;
        Ok(Self {
            id,
            description,
            check,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContractConstraints {
    pub paths: Vec<String>,
    pub languages: Vec<String>,
    pub sandbox_tier: u8,
    pub network_allowlist: Vec<String>,
    pub wall_clock_ms: Option<u64>,
    pub max_tokens: Option<u64>,
    pub max_cost_usd: Option<f64>,
}

impl Default for ContractConstraints {
    fn default() -> Self {
        Self {
            paths: Vec::new(),
            languages: Vec::new(),
            sandbox_tier: 1,
            network_allowlist: Vec::new(),
            wall_clock_ms: None,
            max_tokens: None,
            max_cost_usd: None,
        }
    }
}

impl ContractConstraints {
    pub fn validate(&self) -> Result<(), ContractError> {
        if !(1..=3).contains(&self.sandbox_tier) {
            return Err(ContractError::InvalidConstraint(format!(
                "sandbox_tier must be 1..=3, got {}",
                self.sandbox_tier
            )));
        }
        for p in &self.paths {
            if !valid_rel_path(p) {
                return Err(ContractError::InvalidConstraint(format!(
                    "constraint path must stay inside workspace: {p}"
                )));
            }
        }
        if let Some(ms) = self.wall_clock_ms {
            if ms == 0 {
                return Err(ContractError::InvalidConstraint(
                    "wall_clock_ms must be > 0".into(),
                ));
            }
        }
        if let Some(t) = self.max_tokens {
            if t == 0 {
                return Err(ContractError::InvalidConstraint(
                    "max_tokens must be > 0".into(),
                ));
            }
        }
        if let Some(c) = self.max_cost_usd {
            if !c.is_finite() || c <= 0.0 {
                return Err(ContractError::InvalidConstraint(
                    "max_cost_usd must be finite and > 0".into(),
                ));
            }
        }
        for h in &self.network_allowlist {
            if h.trim().is_empty() {
                return Err(ContractError::InvalidConstraint(
                    "network_allowlist entries must be non-empty".into(),
                ));
            }
        }
        Ok(())
    }

    pub fn to_json(&self) -> Json {
        let mut obj = Json::object();
        obj.insert(
            "paths",
            Json::Array(self.paths.iter().map(|p| Json::str(p)).collect()),
        );
        obj.insert(
            "languages",
            Json::Array(self.languages.iter().map(|l| Json::str(l)).collect()),
        );
        obj.insert("sandbox_tier", Json::num(self.sandbox_tier));
        obj.insert(
            "network_allowlist",
            Json::Array(self.network_allowlist.iter().map(|h| Json::str(h)).collect()),
        );
        if let Some(ms) = self.wall_clock_ms {
            obj.insert("wall_clock_ms", Json::num(ms));
        }
        if let Some(t) = self.max_tokens {
            obj.insert("max_tokens", Json::num(t));
        }
        if let Some(c) = self.max_cost_usd {
            obj.insert("max_cost_usd", Json::num(c));
        }
        obj
    }

    pub fn from_json(v: &Json) -> Result<Self, String> {
        let strs = |key: &str| -> Vec<String> {
            v.get(key)
                .and_then(|a| a.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default()
        };
        Ok(Self {
            paths: strs("paths"),
            languages: strs("languages"),
            sandbox_tier: v.get("sandbox_tier").and_then(|x| x.as_u64()).unwrap_or(1) as u8,
            network_allowlist: strs("network_allowlist"),
            wall_clock_ms: v.get("wall_clock_ms").and_then(|x| x.as_u64()),
            max_tokens: v.get("max_tokens").and_then(|x| x.as_u64()),
            max_cost_usd: v.get("max_cost_usd").and_then(|x| x.as_f64()),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaskContract {
    pub id: String,
    pub goal: String,
    pub criteria: Vec<AcceptanceCriterion>,
    pub constraints: ContractConstraints,
    /// Evidence kinds the finish gate requires in addition to criterion
    /// checks, e.g. `"verification_green"`, `"critic_pass"`.
    pub evidence_required: Vec<String>,
    pub created_ms: u128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContractError {
    EmptyGoal,
    MissingCriteria,
    NonCheckable(String),
    DuplicateCriterion(String),
    VagueCriteria(String),
    InvalidConstraint(String),
    Malformed(String),
}

impl std::fmt::Display for ContractError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ContractError::EmptyGoal => write!(f, "contract goal is empty"),
            ContractError::MissingCriteria => write!(f, "contract has no acceptance criteria"),
            ContractError::NonCheckable(c) => write!(f, "acceptance criterion is not checkable: {c}"),
            ContractError::DuplicateCriterion(c) => write!(f, "duplicate criterion id: {c}"),
            ContractError::VagueCriteria(c) => write!(f, "criterion is vague: {c}"),
            ContractError::InvalidConstraint(c) => write!(f, "invalid contract constraint: {c}"),
            ContractError::Malformed(c) => write!(f, "malformed contract: {c}"),
        }
    }
}

impl std::error::Error for ContractError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Escalation {
    pub reason: String,
    pub state: String,
    pub options: Vec<String>,
    pub cost_estimate: String,
}

impl Escalation {
    pub fn packet(&self) -> String {
        let mut out = String::new();
        out.push_str("ESCALATION REQUIRED\n");
        out.push_str(&format!("state: {}\n", self.state));
        out.push_str(&format!("reason: {}\n", self.reason));
        out.push_str("options:\n");
        for o in &self.options {
            out.push_str(&format!("- {o}\n"));
        }
        out.push_str(&format!("cost estimate: {}", self.cost_estimate));
        out
    }
}

impl TaskContract {
    pub fn new(goal: impl Into<String>, criteria: Vec<AcceptanceCriterion>) -> Self {
        let goal = goal.into();
        let mut evidence_required = Vec::new();
        if criteria
            .iter()
            .any(|c| matches!(c.check, CriterionCheck::VerifyCommand { .. } | CriterionCheck::CommandExit { .. }))
            && !evidence_required.iter().any(|e: &String| e == "verification_green")
        {
            evidence_required.push("verification_green".to_string());
        }
        if !criteria.is_empty() {
            evidence_required.push("critic_pass".to_string());
        }
        Self {
            id: contract_id(&goal),
            goal,
            criteria,
            constraints: ContractConstraints::default(),
            evidence_required,
            created_ms: crate::events::now_unix_ms(),
        }
    }

    pub fn with_constraints(mut self, constraints: ContractConstraints) -> Self {
        self.constraints = constraints;
        self
    }

    pub fn validate(&self) -> Result<(), ContractError> {
        if self.goal.trim().is_empty() {
            return Err(ContractError::EmptyGoal);
        }
        if self.criteria.is_empty() {
            return Err(ContractError::MissingCriteria);
        }
        if self.evidence_required.is_empty() {
            // A contract without an explicit evidence gate cannot prove
            // completion; default to the universal gates.
            return Err(ContractError::VagueCriteria(
                "evidence_required must include at least verification and critic evidence".into(),
            ));
        }
        self.constraints.validate()?;
        let mut seen = BTreeSet::new();
        for c in &self.criteria {
            if c.id.trim().is_empty() {
                return Err(ContractError::NonCheckable("empty criterion id".into()));
            }
            if !seen.insert(c.id.clone()) {
                return Err(ContractError::DuplicateCriterion(c.id.clone()));
            }
            if c.description.trim().is_empty() {
                return Err(ContractError::VagueCriteria(format!(
                    "criterion {} has no description",
                    c.id
                )));
            }
            if !c.check.is_checkable() {
                return Err(ContractError::NonCheckable(format!(
                    "{}: {}",
                    c.id,
                    c.check.describe()
                )));
            }
        }
        Ok(())
    }

    pub fn criteria_summary(&self) -> Vec<String> {
        self.criteria
            .iter()
            .map(|c| format!("{}: {} [{}]", c.id, c.description, c.check.describe()))
            .collect()
    }

    pub fn to_json(&self) -> Json {
        let mut obj = Json::object();
        obj.insert("id", Json::str(&self.id));
        obj.insert("goal", Json::str(&self.goal));
        obj.insert(
            "criteria",
            Json::Array(self.criteria.iter().map(|c| c.to_json()).collect()),
        );
        obj.insert("constraints", self.constraints.to_json());
        obj.insert(
            "evidence_required",
            Json::Array(self.evidence_required.iter().map(|e| Json::str(e)).collect()),
        );
        obj.insert("created_ms", Json::num(self.created_ms));
        obj
    }

    pub fn to_json_string(&self) -> String {
        self.to_json().to_string_compact()
    }

    pub fn from_json(v: &Json) -> Result<Self, String> {
        let id = v
            .get("id")
            .and_then(|x| x.as_str())
            .ok_or("contract missing id")?
            .to_string();
        let goal = v
            .get("goal")
            .and_then(|x| x.as_str())
            .ok_or("contract missing goal")?
            .to_string();
        let criteria = v
            .get("criteria")
            .and_then(|x| x.as_array())
            .ok_or("contract missing criteria")?
            .iter()
            .map(AcceptanceCriterion::from_json)
            .collect::<Result<Vec<_>, _>>()?;
        let constraints = match v.get("constraints") {
            Some(c) => ContractConstraints::from_json(c)?,
            None => ContractConstraints::default(),
        };
        let evidence_required = v
            .get("evidence_required")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|e| e.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let created_ms = v.get("created_ms").and_then(|x| x.as_u64()).unwrap_or(0) as u128;
        Ok(Self {
            id,
            goal,
            criteria,
            constraints,
            evidence_required,
            created_ms,
        })
    }

    pub fn from_json_str(s: &str) -> Result<Self, String> {
        let v = Json::parse(s)?;
        Self::from_json(&v)
    }
}

fn add_criterion(
    criteria: &mut Vec<AcceptanceCriterion>,
    id: &str,
    description: String,
    check: CriterionCheck,
) {
    if !criteria.iter().any(|c| c.id == id) {
        criteria.push(AcceptanceCriterion::new(id, description, check));
    }
}

fn contract_id(goal: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in goal.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("ctr-{hash:016x}")
}

#[derive(Debug, Clone, Default)]
pub struct DraftContext {
    /// Optional pinned verification command. If present, the draft
    /// includes a checkable `VerifyCommand` criterion.
    pub verify_command: Option<String>,
    pub constraints: ContractConstraints,
}

const VAGUE_REQUESTS: &[&str] = &[
    "continue",
    "continue the work",
    "investigate",
    "investigate it",
    "hi",
    "hello",
    "help",
    "fix it",
    "fix stuff",
    "fix the stuff",
    "do it",
    "do something",
    "anything",
    "make it better",
    "improve it",
    "improve this",
    "make this good",
    "handle it",
];

fn looks_vague(request: &str) -> bool {
    let normalized: String = request
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || c.is_ascii_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if normalized.is_empty() {
        return true;
    }
    if VAGUE_REQUESTS.contains(&normalized.as_str()) {
        return true;
    }
    let words: Vec<&str> = normalized.split_whitespace().collect();
    words.len() <= 2 && words.iter().all(|w| matches!(*w, "fix" | "do" | "improve" | "continue" | "investigate" | "help" | "hi" | "hello" | "change" | "update"))
}

fn first_path_token(s: &str) -> Option<String> {
    for tok in s.split_whitespace() {
        let t = tok.trim_matches(|c: char| {
            matches!(c, '"' | '\'' | '`' | ',' | '.' | ';' | ':' | '(' | ')' | '[' | ']')
        });
        if t.is_empty() || t.starts_with('-') {
            continue;
        }
        if t.contains('/') || t.contains('.') && !t.starts_with('.') {
            let candidate = t.trim_end_matches('.');
            if valid_rel_path(candidate) && candidate != "." && candidate != ".." {
                return Some(candidate.to_string());
            }
        }
    }
    None
}

fn find_arrow_replacement(rest: &str) -> Option<String> {
    let (_, repl) = rest.split_once("=>")?;
    let r = repl.trim();
    if r.is_empty() {
        None
    } else {
        Some(r.to_string())
    }
}

/// Draft a contract from a user request. Deterministic, checkable
/// criteria only; otherwise returns the escalation packet.
pub fn draft_contract(request: &str, ctx: &DraftContext) -> Result<TaskContract, Escalation> {
    let goal = request.trim();
    let escalate = |reason: &str| Escalation {
        reason: reason.to_string(),
        state: format!("goal: {}", truncate(goal, 120)),
        options: vec![
            "Provide a concrete acceptance command (--verify \"...\")".to_string(),
            "Name the exact workspace file(s) and expected state".to_string(),
            "State checkable acceptance criteria explicitly".to_string(),
        ],
        cost_estimate: "one clarification round; no tool execution has occurred".to_string(),
    };
    if goal.is_empty() || looks_vague(goal) {
        return Err(escalate(
            "request is ambiguous and yields no checkable acceptance criterion",
        ));
    }
    let lower = goal.to_ascii_lowercase();
    let mut criteria: Vec<AcceptanceCriterion> = Vec::new();

    // Direct grammar forms: write/create/append/edit/change path: ...
    let first = lower.split_whitespace().next().unwrap_or("");
    if matches!(first, "write" | "create" | "append" | "edit" | "change" | "fix" | "update") {
        if let Some((left, right)) = goal.split_once(':') {
            let path_part = left
                .split_whitespace()
                .skip(1)
                .collect::<Vec<_>>()
                .join(" ");
            let path = path_part.trim().trim_matches('"');
            if valid_rel_path(path) && !path.is_empty() {
                if first == "write" || first == "create" || first == "append" {
                    let content = right.trim();
                    if content.is_empty() {
                        add_criterion(&mut criteria, 
                            "c1",
                            format!("{path} exists"),
                            CriterionCheck::FileExists { path: path.to_string() },
                        );
                    } else {
                        let needle = content.lines().next().unwrap_or("").to_string();
                        add_criterion(&mut criteria, 
                            "c1",
                            format!("{path} contains the requested content"),
                            CriterionCheck::FileContains {
                                path: path.to_string(),
                                needle,
                            },
                        );
                    }
                } else if let Some(repl) = find_arrow_replacement(right) {
                    add_criterion(&mut criteria, 
                        "c1",
                        format!("{path} contains the replacement text"),
                        CriterionCheck::FileContains {
                            path: path.to_string(),
                            needle: repl,
                        },
                    );
                } else {
                    add_criterion(&mut criteria, 
                        "c1",
                        format!("{path} exists after the change"),
                        CriterionCheck::FileExists { path: path.to_string() },
                    );
                }
            }
        }
        // "fix a.txt" style: concrete path without colon still yields
        // FileExists only when verify is absent; with verify we use
        // verification as the primary criterion plus path presence.
        if criteria.is_empty() {
            if let Some(path) = first_path_token(goal) {
                add_criterion(&mut criteria, 
                    "c1",
                    format!("{path} exists"),
                    CriterionCheck::FileExists { path },
                );
            }
        }
    }
    if let Some(cmd) = ctx.verify_command.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if !criteria.iter().any(|c| matches!(c.check, CriterionCheck::VerifyCommand { .. })) {
            let id = format!("c{}", criteria.len() + 1);
            add_criterion(&mut criteria, 
                &id,
                format!("verification command `{}` passes", truncate(cmd, 60)),
                CriterionCheck::VerifyCommand { command: cmd.to_string() },
            );
        }
    }
    if criteria.is_empty() {
        if let Some(path) = first_path_token(goal) {
            // Concrete path mentioned in a free-form request: define
            // existence plus verification when configured.
            add_criterion(&mut criteria, 
                "c1",
                format!("{path} exists"),
                CriterionCheck::FileExists { path },
            );
        }
    }
    if criteria.is_empty() {
        return Err(escalate(
            "no checkable acceptance criterion could be derived from the request",
        ));
    }
    let mut contract = TaskContract::new(goal, criteria).with_constraints(ctx.constraints.clone());
    contract.evidence_required = if contract
        .criteria
        .iter()
        .any(|c| matches!(c.check, CriterionCheck::VerifyCommand { .. } | CriterionCheck::CommandExit { .. }))
    {
        vec!["verification_green".to_string(), "critic_pass".to_string()]
    } else {
        vec!["verification_green".to_string(), "critic_pass".to_string()]
    };
    contract.validate().map_err(|e| Escalation {
        reason: format!("drafted contract invalid: {e}"),
        state: format!("goal: {}", truncate(goal, 120)),
        options: vec![
            "Provide a concrete acceptance command (--verify \"...\")".to_string(),
            "Name the exact workspace file(s) and expected state".to_string(),
        ],
        cost_estimate: "one clarification round; no tool execution has occurred".to_string(),
    })?;
    Ok(contract)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_uncheckable_or_vague_contracts() {
        let empty = TaskContract::new("  ", vec![]);
        assert_eq!(empty.validate(), Err(ContractError::EmptyGoal));
        let no_criteria = TaskContract {
            id: "t1".into(),
            goal: "ship it".into(),
            criteria: vec![],
            constraints: ContractConstraints::default(),
            evidence_required: vec!["critic_pass".into()],
            created_ms: 1,
        };
        assert_eq!(no_criteria.validate(), Err(ContractError::MissingCriteria));
        let bad_path = TaskContract {
            id: "t2".into(),
            goal: "ship it".into(),
            criteria: vec![AcceptanceCriterion::new(
                "c1",
                "outside",
                CriterionCheck::FileExists { path: "../outside".into() },
            )],
            constraints: ContractConstraints::default(),
            evidence_required: vec!["critic_pass".into()],
            created_ms: 1,
        };
        assert!(matches!(bad_path.validate(), Err(ContractError::NonCheckable(_))));
        let no_evidence = TaskContract {
            id: "t3".into(),
            goal: "ship it".into(),
            criteria: vec![AcceptanceCriterion::new(
                "c1",
                "file exists",
                CriterionCheck::FileExists { path: "a.txt".into() },
            )],
            constraints: ContractConstraints::default(),
            evidence_required: vec![],
            created_ms: 1,
        };
        assert!(matches!(no_evidence.validate(), Err(ContractError::VagueCriteria(_))));
        let mut bad_constraint = ContractConstraints::default();
        bad_constraint.sandbox_tier = 0;
        assert!(matches!(bad_constraint.validate(), Err(ContractError::InvalidConstraint(_))));
        let mut escape = ContractConstraints::default();
        escape.paths.push("../x".into());
        assert!(escape.validate().is_err());
        let mut zero_budget = ContractConstraints::default();
        zero_budget.wall_clock_ms = Some(0);
        assert!(zero_budget.validate().is_err());
    }

    #[test]
    fn ambiguous_goals_escalate_with_decision_packet() {
        let ctx = DraftContext::default();
        for ambiguous in ["", "fix it", "make it better", "do something", "continue", "improve this"] {
            let err = draft_contract(ambiguous, &ctx).expect_err("ambiguous goal accepted");
            assert!(err.packet().contains("ESCALATION REQUIRED"), "{}", err.packet());
            assert!(err.options.len() >= 2);
            assert!(err.cost_estimate.contains("no tool execution"));
        }
    }

    #[test]
    fn drafts_checkable_contracts_from_concrete_requests() {
        let ctx = DraftContext::default();
        let c = draft_contract("write notes.txt: hello world", &ctx).expect("draft");
        c.validate().unwrap();
        assert_eq!(c.criteria.len(), 1);
        assert_eq!(
            c.criteria[0].check,
            CriterionCheck::FileContains {
                path: "notes.txt".into(),
                needle: "hello world".into()
            }
        );
        assert!(c.evidence_required.contains(&"verification_green".to_string()));
        assert!(c.evidence_required.contains(&"critic_pass".to_string()));

        let c2 = draft_contract("edit a.txt: old => new", &ctx).expect("draft");
        assert_eq!(
            c2.criteria[0].check,
            CriterionCheck::FileContains {
                path: "a.txt".into(),
                needle: "new".into()
            }
        );

        let ctx2 = DraftContext {
            verify_command: Some("cargo test".into()),
            constraints: ContractConstraints::default(),
        };
        let c3 = draft_contract("fix the parser bug in src/parser.rs", &ctx2).expect("draft");
        assert!(c3.criteria.iter().any(|c| matches!(c.check, CriterionCheck::VerifyCommand { .. })));
        assert!(c3.criteria.iter().any(|c| matches!(c.check, CriterionCheck::FileExists { .. })));
        // No verify and no concrete path -> escalate instead of guessing.
        assert!(draft_contract("make the code nicer", &ctx).is_err());
    }

    #[test]
    fn round_trips_contract_json_durably() {
        let ctx = DraftContext {
            verify_command: Some("cargo test --quiet".into()),
            constraints: ContractConstraints {
                paths: vec!["src".into()],
                languages: vec!["rust".into()],
                sandbox_tier: 1,
                network_allowlist: vec!["api.example.test".into()],
                wall_clock_ms: Some(120_000),
                max_tokens: Some(50_000),
                max_cost_usd: Some(1.5),
            },
        };
        let c = draft_contract("write a.txt: hi", &ctx).unwrap();
        let s = c.to_json_string();
        let back = TaskContract::from_json_str(&s).expect("parse");
        assert_eq!(back, c);
        back.validate().unwrap();
    }
}
