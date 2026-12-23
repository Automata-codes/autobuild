//! Frontier progress panel (pure rendering, no TTY, no clock).
//!
//! The judged UI gap (docs/FRONTIER_PLAN.md): the agent already produces
//! a plan log, tool calls, token/cost usage and a verification outcome,
//! but the surfaces flattened them into a 72-column ASCII box plus
//! `  · tool: ...` fragments. This module is the single structured
//! renderer every surface (terminal frame, web TUI, traces) should
//! consume: goal + criteria, plan checklist with live state, worker
//! (swarm) rows, diff stat, budget bar, and evidence — or an honest
//! "not recorded" line where the loop did not record one. Nothing here
//! invents state: absent data renders as absent.
//!
//! Display safety mirrors the house rules in `tui`: control characters
//! are stripped (file/model/shell text must never execute as terminal
//! commands, CWE-150) and clipping is quantified (`…(+N)`), never silent.

/// Lifecycle glyph state for a plan step or swarm worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Done,
    Running,
    Pending,
    Failed,
    Blocked,
}

pub fn step_glyph(state: StepState) -> &'static str {
    match state {
        StepState::Done => "✓",
        StepState::Running => "▶",
        StepState::Pending => "○",
        StepState::Failed => "✗",
        StepState::Blocked => "⊘",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStep {
    pub label: String,
    pub state: StepState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerRow {
    pub id: String,
    pub role: String,
    pub state: StepState,
    pub detail: String,
}

/// Everything the panel may show. `None`/empty means "not recorded by
/// the loop this turn" and renders honestly as such.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProgressState {
    pub goal: String,
    pub provider: String,
    pub model: String,
    pub steps: Vec<PlanStep>,
    pub live_tool: Option<String>,
    pub workers: Vec<WorkerRow>,
    pub files_changed: Option<usize>,
    pub adds: Option<u64>,
    pub dels: Option<u64>,
    pub turn: usize,
    pub max_turns: usize,
    pub tool_calls: usize,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cost_usd: f64,
    pub elapsed_ms: u64,
    /// (command/label, passed) — only present when the loop recorded it.
    pub verify: Option<(String, bool)>,
}

/// Strip terminal controls and clip to `budget` chars with a quantified
/// `…(+N)` suffix when anything was dropped (house cap-marker policy).
pub fn clip_panel_line(s: &str, budget: usize) -> String {
    let clean: String = s
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if c == '\t' { ' ' } else { c })
        .collect();
    let total = clean.chars().count();
    if total <= budget || budget == 0 {
        return clean;
    }
    let mut kept = String::new();
    let mut dropped = total;
    for c in clean.chars() {
        let suffix = format!("…(+{dropped})");
        if kept.chars().count() + suffix.chars().count() + 1 > budget {
            break;
        }
        kept.push(c);
        dropped -= 1;
    }
    format!("{kept}…(+{dropped})")
}

/// Proportional budget bar: `█` filled, `░` empty. Zero total is empty.
pub fn budget_bar(used: u64, total: u64, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if total == 0 {
        return "░".repeat(width);
    }
    let filled = ((used.saturating_mul(width as u64)) / total).min(width as u64) as usize;
    let mut bar = "█".repeat(filled);
    bar.push_str(&"░".repeat(width - filled));
    bar
}

pub fn fmt_elapsed(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms}ms")
    } else if ms < 60_000 {
        format!("{:.1}s", ms as f64 / 1000.0)
    } else {
        format!("{}m{:02}s", ms / 60_000, (ms % 60_000) / 1000)
    }
}

fn step_line(step: &PlanStep, budget: usize) -> String {
    clip_panel_line(&format!("{} {}", step_glyph(step.state), step.label), budget)
}

/// One-line live status for mid-turn progress observers:
/// `◆ edit_file src/main.rs · turn 3/50 · 12 tools · 0.4s`.
pub fn compact_line(state: &ProgressState) -> String {
    let live = state.live_tool.as_deref().unwrap_or("thinking");
    let mut parts = vec![format!("◆ {live}")];
    if state.max_turns > 0 {
        parts.push(format!("turn {}/{}", state.turn, state.max_turns));
    }
    if state.tool_calls > 0 {
        parts.push(format!(
            "{} tool{}",
            state.tool_calls,
            if state.tool_calls == 1 { "" } else { "s" }
        ));
    }
    if state.elapsed_ms > 0 {
        parts.push(fmt_elapsed(state.elapsed_ms));
    }
    if state.cost_usd > 0.0 {
        parts.push(format!("${:.4}", state.cost_usd));
    }
    clip_panel_line(&parts.join(" · "), 160)
}

/// Render the panel body (no outer box; `tui::frame` supplies it).
/// Line budget respects `width` so the frame never re-clips silently
/// beyond its own quantified elision.
pub fn render_panel(state: &ProgressState, width: usize) -> String {
    let budget = width.saturating_sub(4).max(8);
    let mut lines: Vec<String> = Vec::new();
    let head = format!("{} · {} · {}", state.provider, state.model, fmt_elapsed(state.elapsed_ms));
    lines.push(clip_panel_line(&head.trim_start_matches(" · "), budget));
    if !state.goal.trim().is_empty() {
        lines.push(clip_panel_line(&format!("goal: {}", state.goal.trim()), budget));
    }
    if state.steps.is_empty() {
        lines.push("plan: no steps recorded this turn".to_string());
    } else {
        let shown = state.steps.len().min(10);
        for step in &state.steps[..shown] {
            lines.push(step_line(step, budget));
        }
        if state.steps.len() > shown {
            lines.push(format!("… (+{} more steps)", state.steps.len() - shown));
        }
    }
    if let Some(live) = &state.live_tool {
        lines.push(clip_panel_line(&format!("live: {live}"), budget));
    }
    if !state.workers.is_empty() {
        for w in &state.workers {
            lines.push(clip_panel_line(
                &format!("worker {} {} {} {}", w.id, w.role, step_glyph(w.state), w.detail),
                budget,
            ));
        }
    }
    if let (Some(files), Some(adds), Some(dels)) = (state.files_changed, state.adds, state.dels) {
        lines.push(format!("diff: {files} file(s) +{adds}/-{dels}"));
    }
    let bar_w = budget.min(16);
    lines.push(clip_panel_line(
        &format!(
            "budget {} turn {}/{} · {} tool{} · tok {}+{} ${:.4}",
            budget_bar(state.turn as u64, state.max_turns as u64, bar_w),
            state.turn,
            state.max_turns,
            state.tool_calls,
            if state.tool_calls == 1 { "" } else { "s" },
            state.prompt_tokens,
            state.completion_tokens,
            state.cost_usd
        ),
        budget,
    ));
    match &state.verify {
        Some((label, passed)) => lines.push(clip_panel_line(
            &format!("verify {} {}", if *passed { "✓" } else { "✗" }, label),
            budget,
        )),
        None => lines.push("verify: not run (no verify command recorded)".to_string()),
    }
    lines.join("\n")
}

/// Build panel state from a finished turn's recorded log. Steps are the
/// turn's plan lines (last 10 kept, all marked Done except a trailing
/// `Plan:` line when present, which the loop emits as its synthesis).
/// Verify is surfaced only when the summary itself records it.
pub fn state_from_turn(
    goal: &str,
    plan: &[String],
    summary: &str,
    elapsed_ms: u64,
    tool_calls: usize,
    prompt_tokens: u64,
    completion_tokens: u64,
    cost_usd: f64,
    provider: &str,
    model: &str,
    turn: usize,
    max_turns: usize,
) -> ProgressState {
    let start = plan.len().saturating_sub(10);
    let steps: Vec<PlanStep> = plan[start..]
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let is_last = start + i + 1 == plan.len();
            let state = if is_last && label.starts_with("Plan:") {
                StepState::Done
            } else {
                StepState::Done
            };
            PlanStep { label: clip_panel_line(label, 120), state }
        })
        .collect();
    let verify = summary.lines().find_map(|l| {
        let t = l.trim();
        t.strip_prefix("Verified:")
            .map(|rest| (format!("Verified:{}", rest.trim_end_matches('.')), t.to_ascii_lowercase().contains("pass")))
    });
    ProgressState {
        goal: goal.to_string(),
        provider: provider.to_string(),
        model: model.to_string(),
        steps,
        live_tool: None,
        workers: Vec::new(),
        files_changed: None,
        adds: None,
        dels: None,
        turn,
        max_turns,
        tool_calls,
        prompt_tokens,
        completion_tokens,
        cost_usd,
        elapsed_ms,
        verify,
    }
}

/// Enrich a turn-derived state from the typed event stream (P1 spine):
/// completed tools become checklist steps (Failed on error outcome),
/// a dangling ToolRequested becomes the live tool, and recorded
/// verification evidence replaces summary-parsing. Events absent →
/// state unchanged (honest fallback to the plan-log derivation).
pub fn enrich_from_events(
    state: &mut ProgressState,
    events: &[crate::events::Event],
) {
    use crate::events::EventKind;
    let mut completed_ids = std::collections::BTreeSet::new();
    let mut steps: Vec<PlanStep> = Vec::new();
    for e in events {
        match e.kind {
            EventKind::ToolCompleted => {
                let tool = e.data.get("tool").cloned().unwrap_or_else(|| "tool".into());
                if let Some(id) = e.data.get("call_id") {
                    completed_ids.insert(id.clone());
                }
                let failed = e.data.get("outcome").map(|o| o == "error").unwrap_or(false);
                let brief = e.data.get("brief").map(String::as_str).unwrap_or("");
                let edits = e
                    .data
                    .get("edits_json")
                    .map(|s| crate::timeline::edits_from_json(s))
                    .unwrap_or_default();
                let label = if !edits.is_empty() {
                    crate::timeline::tool_edit_title(&tool, &edits)
                } else if !brief.trim().is_empty() {
                    crate::timeline::tool_action_label(&tool, brief)
                } else {
                    format!("{tool}: {}", e.message)
                };
                steps.push(PlanStep {
                    label,
                    state: if failed { StepState::Failed } else { StepState::Done },
                });
            }
            EventKind::EvidenceRecorded => {
                state.verify = Some((format!("{} passed", e.message), true));
            }
            _ => {}
        }
    }
    if !steps.is_empty() {
        state.tool_calls = steps.len();
        // Keep the plan-log steps only when events recorded no tools;
        // structured tool outcomes are the ground truth when present.
        state.steps = steps;
    }
    for e in events.iter().rev() {
        if e.kind == EventKind::ToolRequested {
            let id = e.data.get("call_id").cloned().unwrap_or_default();
            if !completed_ids.contains(&id) {
                let tool = e.data.get("tool").cloned().unwrap_or_else(|| "tool".into());
                state.live_tool = Some(format!("{tool} {}", e.message).trim().to_string());
            }
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rich_state() -> ProgressState {
        ProgressState {
            goal: "fix login bug".into(),
            provider: "http".into(),
            model: "zenkry/default".into(),
            steps: vec![
                PlanStep { label: "read src/auth.rs".into(), state: StepState::Done },
                PlanStep { label: "edit token check".into(), state: StepState::Running },
                PlanStep { label: "run cargo test".into(), state: StepState::Pending },
            ],
            live_tool: Some("edit_file src/auth.rs".into()),
            workers: vec![WorkerRow {
                id: "w1".into(),
                role: "explore".into(),
                state: StepState::Done,
                detail: "2 refs".into(),
            }],
            files_changed: Some(2),
            adds: Some(14),
            dels: Some(3),
            turn: 3,
            max_turns: 50,
            tool_calls: 12,
            prompt_tokens: 504300,
            completion_tokens: 3600,
            cost_usd: 0.0,
            elapsed_ms: 185_046,
            verify: Some(("cargo test".into(), true)),
        }
    }

    #[test]
    fn panel_shows_goal_steps_workers_diff_budget_verify() {
        let panel = render_panel(&rich_state(), 72);
        for needle in [
            "fix login bug", "✓ read src/auth.rs", "▶ edit token check", "○ run cargo test",
            "worker w1 explore ✓", "diff: 2 file(s) +14/-3", "turn 3/50", "12 tools",
            "verify ✓ cargo test", "3m05s",
        ] {
            assert!(panel.contains(needle), "missing {needle:?} in:\n{panel}");
        }
    }

    #[test]
    fn absent_state_is_honest_not_invented() {
        let panel = render_panel(&ProgressState::default(), 72);
        assert!(panel.contains("plan: no steps recorded"), "{panel}");
        assert!(panel.contains("verify: not run"), "{panel}");
        assert!(!panel.contains("diff:"), "diff invented from nothing:\n{panel}");
    }

    #[test]
    fn control_chars_never_reach_panel() {
        let mut s = rich_state();
        s.goal = "evil\u{1b}[2Jtitle\u{7}".into();
        let panel = render_panel(&s, 72);
        assert!(!panel.contains('\u{1b}') && !panel.contains('\u{7}'), "{panel}");
        // Printable residue of the escape sequence is inert text once
        // ESC is stripped (same contract as tui::fit).
        assert!(panel.contains("evil[2Jtitle"), "{panel}");
    }

    #[test]
    fn long_lines_clipped_with_quantified_marker() {
        let mut s = rich_state();
        s.goal = "x".repeat(500);
        let panel = render_panel(&s, 72);
        assert!(panel.contains("…(+"), "elision unquantified:\n{panel}");
        for line in panel.lines() {
            assert!(line.chars().count() <= 68, "line over budget: {line:?}");
        }
    }

    #[test]
    fn budget_bar_proportions_and_zero_total() {
        assert_eq!(budget_bar(0, 0, 4), "░░░░");
        assert_eq!(budget_bar(0, 10, 4), "░░░░");
        assert_eq!(budget_bar(10, 10, 4), "████");
        assert_eq!(budget_bar(5, 10, 4), "██░░");
        assert_eq!(budget_bar(u64::MAX, 10, 4), "████", "overflow must saturate");
        assert_eq!(budget_bar(5, 10, 0), "");
    }

    #[test]
    fn compact_line_carries_live_tool_turn_and_tools() {
        let line = compact_line(&rich_state());
        assert!(line.starts_with("◆ edit_file"), "{line}");
        assert!(line.contains("turn 3/50") && line.contains("12 tools"), "{line}");
        let idle = compact_line(&ProgressState::default());
        assert!(idle.contains("thinking"), "{idle}");
    }

    #[test]
    fn fmt_elapsed_scales() {
        assert_eq!(fmt_elapsed(0), "0ms");
        assert_eq!(fmt_elapsed(999), "999ms");
        assert_eq!(fmt_elapsed(1500), "1.5s");
        assert_eq!(fmt_elapsed(65_000), "1m05s");
    }

    #[test]
    fn state_from_turn_surfaces_only_recorded_verify() {
        let plan = vec!["Understand: x".to_string(), "Tool: read_file a.txt".to_string()];
        let st = state_from_turn("x", &plan, "Done.\nVerified: cargo test passed.", 42, 1, 10, 5, 0.0, "mock", "m", 1, 50);
        assert_eq!(st.verify, Some(("Verified: cargo test passed".to_string(), true)));
        assert_eq!(st.steps.len(), 2);
        let st2 = state_from_turn("x", &plan, "Done, no verification.", 42, 1, 0, 0, 0.0, "mock", "m", 1, 50);
        assert_eq!(st2.verify, None);
    }

    #[test]
    fn enrich_from_events_uses_structured_outcomes() {
        use crate::events::{Event, EventKind};
        let mut ev = |seq: u64, kind: EventKind, msg: &str, tool: &str, outcome: &str, id: &str| {
            let mut e = Event::new(seq, 1, kind, "test", msg);
            e.data.insert("tool".into(), tool.into());
            e.data.insert("call_id".into(), id.into());
            if !outcome.is_empty() {
                e.data.insert("outcome".into(), outcome.into());
            }
            e
        };
        // Requested/completed share one call_id (as the loop emits).
        let events = vec![
            ev(1, EventKind::ToolRequested, "a.txt", "read_file", "", "c1"),
            ev(2, EventKind::ToolCompleted, "ok read", "read_file", "ok", "c1"),
            ev(3, EventKind::ToolCompleted, "ERROR boom", "edit_file", "error", "c2"),
            ev(4, EventKind::EvidenceRecorded, "cargo test", "", "", "c3"),
        ];
        let mut st = state_from_turn("g", &["Understand: g".into()], "done", 1, 0, 0, 0, 0.0, "mock", "m", 1, 50);
        enrich_from_events(&mut st, &events);
        assert_eq!(st.steps.len(), 2);
        assert_eq!(st.steps[0].state, StepState::Done);
        assert_eq!(st.steps[1].state, StepState::Failed);
        assert!(st.steps[1].label.starts_with("edit_file:"), "{:?}", st.steps);
        assert_eq!(st.verify, Some(("cargo test passed".to_string(), true)));
        assert_eq!(st.tool_calls, 2);
        assert_eq!(st.live_tool, None, "all requests completed");
    }

    #[test]
    fn step_glyphs_are_distinct() {
        let glyphs = [
            step_glyph(StepState::Done),
            step_glyph(StepState::Running),
            step_glyph(StepState::Pending),
            step_glyph(StepState::Failed),
            step_glyph(StepState::Blocked),
        ];
        let mut sorted: Vec<&str> = glyphs.to_vec();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 5);
    }
}
