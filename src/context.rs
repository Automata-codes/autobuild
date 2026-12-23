//! Token-aware context ledger and compaction events.
//!
//! The old loop compacted by character count with no idea what the
//! provider actually billed. This ledger keeps every context entry's
//! provenance and token estimate, treats provider-reported prompt
//! usage as ground truth, calibrates the local estimator from it, and
//! records explicit compaction events (what was evicted/summarized and
//! when) so the UI can show exactly what the agent forgot.

use crate::events::{now_unix_ms, EventKind};

/// Deterministic dependency-free token estimate. This is deliberately
/// a lower-bound-ish heuristic: split on whitespace with a small
/// per-punctuation penalty (roughly one token per 4 chars for prose),
/// then calibrate against provider `prompt_tokens` once available.
pub fn estimate_tokens(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    let bytes = text.len();
    let mut words = 0usize;
    let mut in_word = false;
    let mut punct = 0usize;
    for c in text.chars() {
        if c.is_whitespace() {
            in_word = false;
        } else if c.is_alphanumeric() || c == '_' {
            if !in_word {
                words += 1;
                in_word = true;
            }
        } else {
            in_word = false;
            punct += 1;
        }
    }
    // Subword heuristic for long words/code identifiers plus
    // punctuation runs; clamp between char/6 and char/2 + markers.
    let subword = bytes / 5;
    let w = words + punct.min(64) / 2 + subword / 2;
    let floor = (bytes + 5) / 6;
    let ceil = (bytes + 1) / 2 + 1;
    w.max(floor).min(ceil).max(1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextKind {
    System,
    Contract,
    Plan,
    User,
    Assistant,
    ToolResult,
    RetrievedFile,
    Summary,
    Memory,
}

impl ContextKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ContextKind::System => "system",
            ContextKind::Contract => "contract",
            ContextKind::Plan => "plan",
            ContextKind::User => "user",
            ContextKind::Assistant => "assistant",
            ContextKind::ToolResult => "tool_result",
            ContextKind::RetrievedFile => "retrieved_file",
            ContextKind::Summary => "summary",
            ContextKind::Memory => "memory",
        }
    }

    pub fn pinned_by_default(&self) -> bool {
        matches!(
            self,
            ContextKind::System
                | ContextKind::Contract
                | ContextKind::Plan
                | ContextKind::Summary
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextEntry {
    pub id: u64,
    pub kind: ContextKind,
    pub role: String,
    pub content: String,
    pub provenance: String,
    pub tokens_est: usize,
    /// Pinned entries survive compaction (system prompt, contract,
    /// rendered todo ledger, prior summary).
    pub pinned: bool,
    pub turn: usize,
}

impl ContextEntry {
    pub fn new(
        id: u64,
        kind: ContextKind,
        role: impl Into<String>,
        content: impl Into<String>,
        provenance: impl Into<String>,
        turn: usize,
    ) -> Self {
        let content = content.into();
        let tokens_est = estimate_tokens(&content);
        Self {
            id,
            kind,
            role: role.into(),
            content,
            provenance: provenance.into(),
            tokens_est,
            pinned: kind.pinned_by_default(),
            turn,
        }
    }

    pub fn preview(&self, max_chars: usize) -> String {
        let one_line = self.content.replace('\n', " ");
        if one_line.chars().count() <= max_chars {
            one_line
        } else {
            format!("{}…", one_line.chars().take(max_chars).collect::<String>())
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderUsageReport {
    pub provider: String,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cached_tokens: u64,
    pub turn: usize,
    pub timestamp_ms: u128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactionEvent {
    pub turn: usize,
    pub timestamp_ms: u128,
    pub before_tokens: usize,
    pub after_tokens: usize,
    pub limit_tokens: usize,
    pub evicted_ids: Vec<u64>,
    pub kept_ids: Vec<u64>,
    pub summary_id: Option<u64>,
    pub summary_chars: usize,
    pub reason: String,
}

impl CompactionEvent {
    pub fn ui_line(&self) -> String {
        format!(
            "[context] compacted {} -> {} tokens (limit {}) at turn {}: evicted {} entrie(s), summary {} chars ({})",
            self.before_tokens,
            self.after_tokens,
            self.limit_tokens,
            self.turn,
            self.evicted_ids.len(),
            self.summary_chars,
            self.reason
        )
    }

    pub fn to_event_data(&self) -> std::collections::BTreeMap<String, String> {
        let mut data = std::collections::BTreeMap::new();
        data.insert("before_tokens".into(), self.before_tokens.to_string());
        data.insert("after_tokens".into(), self.after_tokens.to_string());
        data.insert("limit_tokens".into(), self.limit_tokens.to_string());
        data.insert("evicted".into(), self.evicted_ids.len().to_string());
        data.insert("summary_chars".into(), self.summary_chars.to_string());
        data.insert("reason".into(), self.reason.clone());
        data
    }
}

/// The event kind emitted by the runtime for a compaction. Constant
/// helper keeps context free of coupling to a live bus while letting
/// callers cross-check the shared enum.
pub const COMPACTION_EVENT_KIND: EventKind = EventKind::ContextCompacted;

#[derive(Debug, Clone)]
pub struct ContextLedger {
    entries: Vec<ContextEntry>,
    next_id: u64,
    model_limit_tokens: usize,
    compact_threshold: f64,
    /// Latest provider-reported prompt token count (ground truth).
    provider_prompt_tokens: Option<u64>,
    /// Local estimate at the moment the provider report arrived.
    baseline_estimate: usize,
    /// Calibration ratio = provider_tokens / local_estimate.
    calibration: f64,
    provider_reports: Vec<ProviderUsageReport>,
    compactions: Vec<CompactionEvent>,
}

impl ContextLedger {
    pub fn new(model_limit_tokens: usize) -> Self {
        Self {
            entries: Vec::new(),
            next_id: 1,
            model_limit_tokens: model_limit_tokens.max(1),
            compact_threshold: 0.85,
            provider_prompt_tokens: None,
            baseline_estimate: 0,
            calibration: 1.0,
            provider_reports: Vec::new(),
            compactions: Vec::new(),
        }
    }

    pub fn entries(&self) -> &[ContextEntry] {
        &self.entries
    }

    pub fn compactions(&self) -> &[CompactionEvent] {
        &self.compactions
    }

    pub fn provider_reports(&self) -> &[ProviderUsageReport] {
        &self.provider_reports
    }

    pub fn model_limit_tokens(&self) -> usize {
        self.model_limit_tokens
    }

    pub fn set_model_limit_tokens(&mut self, limit: usize) {
        self.model_limit_tokens = limit.max(1);
    }

    pub fn add(
        &mut self,
        kind: ContextKind,
        role: impl Into<String>,
        content: impl Into<String>,
        provenance: impl Into<String>,
        turn: usize,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.entries
            .push(ContextEntry::new(id, kind, role, content, provenance, turn));
        id
    }

    pub fn add_pinned(
        &mut self,
        kind: ContextKind,
        role: impl Into<String>,
        content: impl Into<String>,
        provenance: impl Into<String>,
        turn: usize,
    ) -> u64 {
        let id = self.add(kind, role, content, provenance, turn);
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.pinned = true;
        }
        id
    }

    pub fn remove(&mut self, id: u64) -> Option<ContextEntry> {
        let pos = self.entries.iter().position(|e| e.id == id)?;
        Some(self.entries.remove(pos))
    }

    pub fn local_estimate_tokens(&self) -> usize {
        self.entries.iter().map(|e| e.tokens_est).sum()
    }

    /// Effective context size: provider ground truth for the baseline
    /// slice plus the calibrated delta for entries added/removed since
    /// the last provider report. Before any provider report this is
    /// purely the local estimate.
    pub fn accounted_tokens(&self) -> usize {
        let local = self.local_estimate_tokens() as f64;
        match self.provider_prompt_tokens {
            Some(truth) => {
                let baseline = self.baseline_estimate as f64;
                let delta = local - baseline;
                let scaled = truth as f64 + delta * self.calibration;
                scaled.max(truth as f64 * 0.5).round().max(0.0) as usize
            }
            None => local.round() as usize,
        }
    }

    /// Record provider-reported usage. Prompt tokens are ground truth
    /// for the context that was sent; the estimator calibration is
    /// updated for subsequent deltas.
    pub fn record_provider_usage(
        &mut self,
        provider: impl Into<String>,
        prompt_tokens: u64,
        completion_tokens: u64,
        cached_tokens: u64,
        turn: usize,
    ) {
        let estimate = self.local_estimate_tokens();
        let report = ProviderUsageReport {
            provider: provider.into(),
            prompt_tokens,
            completion_tokens,
            cached_tokens,
            turn,
            timestamp_ms: now_unix_ms(),
        };
        if estimate > 0 && prompt_tokens > 0 {
            let raw = prompt_tokens as f64 / estimate as f64;
            // Clamp pathological reports while still honoring measured
            // provider usage as truth for the baseline.
            self.calibration = raw.clamp(0.25, 4.0);
        }
        self.provider_prompt_tokens = Some(prompt_tokens);
        self.baseline_estimate = estimate;
        self.provider_reports.push(report);
    }

    pub fn calibration(&self) -> f64 {
        self.calibration
    }

    pub fn last_provider_prompt_tokens(&self) -> Option<u64> {
        self.provider_prompt_tokens
    }

    pub fn needs_compaction(&self) -> bool {
        let accounted = self.accounted_tokens();
        accounted as f64 >= self.model_limit_tokens as f64 * self.compact_threshold
            || accounted > self.model_limit_tokens
    }

    pub fn context_usage_percent(&self) -> f64 {
        (self.accounted_tokens() as f64 / self.model_limit_tokens as f64 * 100.0).min(999.0)
    }

    pub fn context_meter_line(&self) -> String {
        format!(
            "context: {}/{} tokens ({:.1}%)",
            self.accounted_tokens(),
            self.model_limit_tokens,
            self.context_usage_percent()
        )
    }

    /// Compact to fit within `limit_tokens` (defaults to the model
    /// limit): keep pinned entries (system/contract/plan/prior summary)
    /// and the most recent `keep_recent` non-pinned entries; replace
    /// older entries with a deterministic summary entry, and record a
    /// visible `CompactionEvent`.
    pub fn compact(
        &mut self,
        limit_tokens: usize,
        keep_recent: usize,
        turn: usize,
    ) -> Option<CompactionEvent> {
        let limit = limit_tokens.max(1);
        let before = self.accounted_tokens();
        if before <= limit && !self.needs_compaction() {
            return None;
        }
        // Drop any previous summary when re-summarizing to avoid
        // unbounded summary accumulation; keep other pinned entries.
        let old_summaries: Vec<u64> = self
            .entries
            .iter()
            .filter(|e| e.kind == ContextKind::Summary)
            .map(|e| e.id)
            .collect();
        let candidates: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| !e.pinned && !old_summaries.contains(&e.id))
            .map(|(i, _)| i)
            .collect();
        let keep_n = keep_recent.min(candidates.len());
        let cut = candidates.len() - keep_n;
        let evict_indices: Vec<usize> = candidates[..cut].to_vec();
        let mut evicted_ids: Vec<u64> = old_summaries.clone();
        let mut summary_parts: Vec<String> = Vec::new();
        for &i in &evict_indices {
            // Safe: evict_indices indices were just collected from the
            // same entries vector and no mutation occurred yet.
            if let Some(e) = self.entries.get(i) {
                evicted_ids.push(e.id);
                summary_parts.push(format!(
                    "{}[{}] ({}): {}",
                    e.kind.as_str(),
                    e.role,
                    e.provenance,
                    e.preview(96)
                ));
            }
        }
        // Include old summary text in the merged summary.
        let old_summary_text: Vec<String> = self
            .entries
            .iter()
            .filter(|e| old_summaries.contains(&e.id))
            .map(|e| e.content.clone())
            .collect();
        evicted_ids.sort_unstable();
        let mut summary = String::new();
        if old_summaries.is_empty() && evict_indices.is_empty() {
            // Nothing evictable: can't shrink further.
            return None;
        }
        summary.push_str("[compacted context summary]\n");
        if !old_summary_text.is_empty() {
            summary.push_str(&old_summary_text.join("\n"));
            summary.push('\n');
        }
        if !summary_parts.is_empty() {
            summary.push_str(&summary_parts.join("\n"));
        }
        let mut removed_all: Vec<u64> = old_summaries.clone();
        for &i in &evict_indices {
            if let Some(e) = self.entries.get(i) {
                removed_all.push(e.id);
            }
        }
        let removed_set: std::collections::BTreeSet<u64> = removed_all.iter().copied().collect();
        self.entries.retain(|e| !removed_set.contains(&e.id));
        let summary_chars = summary.chars().count();
        let summary_id = if summary_chars > 0 {
            let id = self.next_id;
            self.next_id += 1;
            self.entries.push(ContextEntry::new(
                id,
                ContextKind::Summary,
                "system",
                summary,
                "compaction:summary",
                turn,
            ));
            Some(id)
        } else {
            None
        };
        let after = self.accounted_tokens();
        let kept_ids: Vec<u64> = self.entries.iter().map(|e| e.id).collect();
        let event = CompactionEvent {
            turn,
            timestamp_ms: now_unix_ms(),
            before_tokens: before,
            after_tokens: after,
            limit_tokens: limit,
            evicted_ids,
            kept_ids,
            summary_id,
            summary_chars,
            reason: if after > limit {
                "still over limit: pinned entries exceed budget".to_string()
            } else {
                "token budget reached".to_string()
            },
        };
        self.compactions.push(event.clone());
        Some(event)
    }

    /// Evict specific low-value entries (e.g. stale retrieved files)
    /// without replacing them with a summary. Used by working-set
    /// management.
    pub fn evict(&mut self, ids: &[u64]) -> usize {
        let set: std::collections::BTreeSet<u64> = ids.iter().copied().collect();
        let before = self.entries.len();
        self.entries.retain(|e| !set.contains(&e.id) || e.pinned);
        before - self.entries.len()
    }

    pub fn ui_lines(&self) -> Vec<String> {
        self.compactions.iter().map(|c| c.ui_line()).collect()
    }
}


/// Bounded project map for `.autobuild/repo-map.md` (P4 environment):
/// top-level layout (depth 2, build/VCS dirs pruned), language mix by
/// extension, and manifest/entry files an agent should read first.
/// Pure read-only walk with hard caps; never follows symlinked dirs.
pub fn repo_map(workspace: &std::path::Path) -> String {
    use std::collections::BTreeMap;
    const SKIP: [&str; 8] = ["target", ".git", "__pycache__", ".autobuild", "node_modules", ".venv", "venv", "dist"];
    let mut dirs: Vec<String> = Vec::new();
    let mut exts: BTreeMap<String, usize> = BTreeMap::new();
    let mut key_files: Vec<String> = Vec::new();
    let mut file_count = 0usize;
    fn walk(root: &std::path::Path, dir: &std::path::Path, depth: usize, dirs: &mut Vec<String>, exts: &mut std::collections::BTreeMap<String, usize>, key_files: &mut Vec<String>, count: &mut usize) {
        if depth > 2 || *count > 4000 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            if *count > 4000 {
                return;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if SKIP.contains(&name.as_str()) {
                continue;
            }
            let ft = match e.file_type() {
                Ok(f) => f,
                Err(_) => continue,
            };
            let rel = e.path().strip_prefix(root).unwrap_or(&e.path()).display().to_string();
            if ft.is_dir() {
                if depth < 2 {
                    dirs.push(format!("{rel}/"));
                    walk(root, &e.path(), depth + 1, dirs, exts, key_files, count);
                }
            } else if ft.is_file() {
                *count += 1;
                if let Some(ext) = e.path().extension() {
                    *exts.entry(ext.to_string_lossy().into_owned()).or_default() += 1;
                }
                if matches!(name.as_str(), "Cargo.toml" | "package.json" | "pyproject.toml" | "go.mod" | "pom.xml" | "build.gradle" | "README.md" | "Makefile" | "Dockerfile") && depth <= 1 {
                    key_files.push(rel);
                }
            }
        }
    }
    walk(workspace, workspace, 0, &mut dirs, &mut exts, &mut key_files, &mut file_count);
    let mut top: Vec<(&String, &usize)> = exts.iter().collect();
    top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let mut out = String::from("# Autobuild repo map\n\n");
    out.push_str(&format!("files_scanned={file_count} (depth<=2, capped 4000)\n\n## Read first\n"));
    if key_files.is_empty() {
        out.push_str("(no manifest/README at depth<=1)\n");
    } else {
        for f in &key_files {
            out.push_str(&format!("- {f}\n"));
        }
    }
    out.push_str("\n## Languages (top extensions)\n");
    for (ext, n) in top.iter().take(12) {
        out.push_str(&format!("- .{ext}: {n}\n"));
    }
    out.push_str("\n## Top-level dirs\n");
    if dirs.is_empty() {
        out.push_str("(none)\n");
    } else {
        for d in dirs.iter().take(60) {
            out.push_str(&format!("- {d}\n"));
        }
        if dirs.len() > 60 {
            out.push_str(&format!("- … (+{} more)\n", dirs.len() - 60));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_estimator_is_monotonic_and_bounded() {
        assert_eq!(estimate_tokens(""), 0);
        let short = estimate_tokens("hello");
        let long = estimate_tokens(&"hello world ".repeat(100));
        assert!(short >= 1);
        assert!(long > short * 10);
        let floor = (1000 + 5) / 6;
        let ceil = (1000 + 1) / 2 + 1;
        let est = estimate_tokens(&"a".repeat(1000));
        assert!(est >= floor && est <= ceil, "est={est} bounds={floor}..{ceil}");
        // Unicode doesn't panic or return zero.
        assert!(estimate_tokens("héllo 世界 🚀") >= 1);
    }

    #[test]
    fn ledger_accounts_against_provider_usage() {
        let mut ledger = ContextLedger::new(1_000);
        ledger.add(ContextKind::System, "system", "You are Autobuild.", "system", 0);
        ledger.add(ContextKind::User, "user", "fix the bug in stats.py", "user", 1);
        let local = ledger.local_estimate_tokens();
        assert_eq!(ledger.accounted_tokens(), local);
        // Provider reports 150 prompt tokens for the same context:
        // that truth replaces the estimate.
        ledger.record_provider_usage("test-provider", 150, 20, 0, 1);
        assert_eq!(ledger.accounted_tokens(), 150);
        assert_eq!(ledger.last_provider_prompt_tokens(), Some(150));
        let ratio = 150.0 / local as f64;
        assert!((ledger.calibration() - ratio.clamp(0.25, 4.0)).abs() < 1e-9);
        // New entry after report: delta is calibrated.
        let extra = "\nnew tool result with some payload";
        let id = ledger.add(ContextKind::ToolResult, "tool", extra, "tool:read", 2);
        let delta = ledger
            .entries()
            .iter()
            .find(|e| e.id == id)
            .unwrap()
            .tokens_est;
        let expected = (150.0 + delta as f64 * ledger.calibration()).round() as usize;
        assert_eq!(ledger.accounted_tokens(), expected);
        assert_eq!(ledger.provider_reports().len(), 1);
        assert_eq!(ledger.provider_reports()[0].completion_tokens, 20);
        assert!(ledger.context_meter_line().contains("context:"));
    }

    #[test]
    fn compaction_preserves_pinned_state_and_records_visible_event() {
        let mut ledger = ContextLedger::new(200);
        payload_entries(&mut ledger);
        assert!(ledger.needs_compaction());
        let before = ledger.accounted_tokens();
        let event = ledger.compact(200, 2, 9).expect("compaction event");
        assert_eq!(event.before_tokens, before);
        assert!(event.after_tokens < event.before_tokens, "{event:?}");
        assert!(!event.evicted_ids.is_empty());
        assert!(event.summary_chars > 0);
        assert!(event.ui_line().contains("[context] compacted"));
        assert!(event.ui_line().contains("evicted"));
        assert_eq!(ledger.compactions().len(), 1);
        // Pinned system/contract/plan survive; summary exists.
        let kinds: Vec<_> = ledger.entries().iter().map(|e| e.kind).collect();
        assert!(kinds.contains(&ContextKind::System));
        assert!(kinds.contains(&ContextKind::Contract));
        assert!(kinds.contains(&ContextKind::Plan));
        assert!(kinds.contains(&ContextKind::Summary));
        assert!(ledger.ui_lines()[0].contains("limit 200"));
        // No redundant compaction when already within budget.
        if !ledger.needs_compaction() {
            assert!(ledger.compact(10_000, 0, 10).is_none());
        }
        // Compaction event maps cleanly to bus data.
        let data = event.to_event_data();
        assert!(
            data.get("reason").unwrap().contains("limit") || data.get("reason").unwrap().contains("budget"),
            "{data:?}"
        );
        assert_eq!(COMPACTION_EVENT_KIND, EventKind::ContextCompacted);
    }

    fn payload_entries(ledger: &mut ContextLedger) {
        ledger.add_pinned(ContextKind::System, "system", "System rules stay pinned forever.", "system", 0);
        ledger.add_pinned(ContextKind::Contract, "system", "Contract: goal and criteria", "contract", 0);
        ledger.add_pinned(ContextKind::Plan, "system", "[ ] t1\n[>] t2", "planner", 0);
        for i in 0..8 {
            ledger.add(
                ContextKind::RetrievedFile,
                "tool",
                format!("file content chunk {i} {}", "lorem ipsum dolor sit amet ".repeat(8)),
                format!("read:file{i}.rs"),
                i + 1,
            );
        }
        ledger.add(
            ContextKind::ToolResult,
            "tool",
            "test failure details ".repeat(20),
            "run_shell:test",
            8,
        );
    }

    #[test]
    fn compaction_after_provider_report_uses_calibrated_accounting() {
        let mut ledger = ContextLedger::new(300);
        payload_entries(&mut ledger);
        let local = ledger.accounted_tokens();
        ledger.record_provider_usage("p", (local as u64) * 2, 10, 0, 1);
        assert_eq!(ledger.accounted_tokens(), local * 2);
        let event = ledger.compact(300, 1, 2).expect("compact");
        assert!(event.after_tokens < event.before_tokens);
        assert_eq!(ledger.compactions().len(), 1);
        // Summary is pinned and survives another compaction cycle.
        let first_summary_id = event.summary_id;
        assert!(first_summary_id.is_some());
        ledger.add(ContextKind::ToolResult, "tool", "x".repeat(5000), "tool", 3);
        assert!(ledger.needs_compaction());
        let ev2 = ledger.compact(300, 1, 3).expect("second compact");
        let summary_kinds = ledger
            .entries()
            .iter()
            .filter(|e| e.kind == ContextKind::Summary)
            .count();
        assert_eq!(summary_kinds, 1, "summaries accumulated: {ev2:?}");
        assert!(ev2.evicted_ids.contains(&first_summary_id.unwrap()));
    }

    #[test]
    fn eviction_skips_pinned_entries() {
        let mut ledger = ContextLedger::new(1000);
        let sys = ledger.add_pinned(ContextKind::System, "system", "sys", "system", 0);
        let user = ledger.add(ContextKind::User, "user", "u", "user", 1);
        assert_eq!(ledger.evict(&[sys, user]), 1);
        assert!(ledger.entries().iter().any(|e| e.id == sys));
        assert!(!ledger.entries().iter().any(|e| e.id == user));
    }
}
