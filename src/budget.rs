//! Task and turn budgets: wall-clock, token, and cost limits with
//! warning thresholds and a graceful stop summary. Budget exhaustion
//! never panics or aborts mid-sentence; callers receive a structured
//! `BudgetExhaustion` and render `graceful_summary()` with notes.

use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BudgetLimits {
    pub wall_clock_ms: Option<u64>,
    pub max_tokens: Option<u64>,
    pub max_cost_usd: Option<f64>,
    pub max_turns: Option<usize>,
}

impl BudgetLimits {
    pub fn unlimited() -> Self {
        Self::default()
    }

    pub fn validate(&self) -> Result<(), String> {
        if let Some(ms) = self.wall_clock_ms {
            if ms == 0 {
                return Err("wall_clock_ms must be > 0".into());
            }
        }
        if let Some(t) = self.max_tokens {
            if t == 0 {
                return Err("max_tokens must be > 0".into());
            }
        }
        if let Some(c) = self.max_cost_usd {
            if !c.is_finite() || c <= 0.0 {
                return Err("max_cost_usd must be finite and > 0".into());
            }
        }
        if let Some(t) = self.max_turns {
            if t == 0 {
                return Err("max_turns must be > 0".into());
            }
        }
        Ok(())
    }

    pub fn is_unlimited(&self) -> bool {
        self.wall_clock_ms.is_none()
            && self.max_tokens.is_none()
            && self.max_cost_usd.is_none()
            && self.max_turns.is_none()
    }

    pub fn to_json(&self) -> crate::json::Json {
        let mut obj = crate::json::Json::object();
        if let Some(ms) = self.wall_clock_ms {
            obj.insert("wall_clock_ms", crate::json::Json::num(ms));
        }
        if let Some(t) = self.max_tokens {
            obj.insert("max_tokens", crate::json::Json::num(t));
        }
        if let Some(c) = self.max_cost_usd {
            obj.insert("max_cost_usd", crate::json::Json::num(c));
        }
        if let Some(t) = self.max_turns {
            obj.insert("max_turns", crate::json::Json::num(t));
        }
        obj
    }

    pub fn from_json(v: &crate::json::Json) -> Self {
        Self {
            wall_clock_ms: v.get("wall_clock_ms").and_then(|x| x.as_u64()),
            max_tokens: v.get("max_tokens").and_then(|x| x.as_u64()),
            max_cost_usd: v.get("max_cost_usd").and_then(|x| x.as_f64()),
            max_turns: v.get("max_turns").and_then(|x| x.as_u64()).map(|n| n as usize),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetKind {
    WallClock,
    Tokens,
    Cost,
    Turns,
}

impl BudgetKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            BudgetKind::WallClock => "wall_clock",
            BudgetKind::Tokens => "tokens",
            BudgetKind::Cost => "cost",
            BudgetKind::Turns => "turns",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BudgetExhaustion {
    pub kind: BudgetKind,
    pub used: f64,
    pub limit: f64,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BudgetWarning {
    pub kind: BudgetKind,
    pub used: f64,
    pub limit: f64,
    pub percent: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BudgetStatus {
    Ok,
    Warning(Vec<BudgetWarning>),
    Exhausted(BudgetExhaustion),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BudgetUsage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    pub cost_usd: f64,
    pub elapsed_ms: u64,
    pub turns: usize,
}

pub struct BudgetManager {
    limits: BudgetLimits,
    usage: BudgetUsage,
    start: Instant,
    /// Test hook: externally accounted elapsed time added to the wall
    /// clock. Real elapsed time still counts; this lets tests trigger
    /// wall-clock exhaustion deterministically.
    synthetic_elapsed_ms: u64,
    warned: bool,
}

impl BudgetManager {
    pub fn new(limits: BudgetLimits) -> Self {
        Self {
            limits,
            usage: BudgetUsage::default(),
            start: Instant::now(),
            synthetic_elapsed_ms: 0,
            warned: false,
        }
    }

    pub fn limits(&self) -> &BudgetLimits {
        &self.limits
    }

    pub fn usage(&self) -> &BudgetUsage {
        &self.usage
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.usage
            .elapsed_ms
            .saturating_add(self.start.elapsed().as_millis() as u64)
    }

    fn wall_now(&mut self) -> u64 {
        let real = self.start.elapsed().as_millis() as u64;
        self.usage.elapsed_ms = real.saturating_add(self.synthetic_elapsed_ms);
        self.usage.elapsed_ms
    }

    pub fn current_elapsed_ms(&mut self) -> u64 {
        self.wall_now()
    }

    pub fn advance_clock_for_test(&mut self, ms: u64) {
        self.synthetic_elapsed_ms = self.synthetic_elapsed_ms.saturating_add(ms);
        let _ = self.wall_now();
    }

    pub fn record_usage(
        &mut self,
        prompt_tokens: u64,
        completion_tokens: u64,
        cached_tokens: u64,
        cost_usd: f64,
    ) {
        self.usage.prompt_tokens = self.usage.prompt_tokens.saturating_add(prompt_tokens);
        self.usage.completion_tokens = self.usage.completion_tokens.saturating_add(completion_tokens);
        // Cached prompt tokens are reported inside prompt_tokens by the
        // provider; they still count against billing usage visibility
        // but not as fresh completion. Keep total consistent with the
        // provider accounting contract: total = prompt + completion.
        let _ = cached_tokens;
        self.usage.total_tokens = self
            .usage
            .total_tokens
            .saturating_add(prompt_tokens)
            .saturating_add(completion_tokens);
        if cost_usd.is_finite() && cost_usd > 0.0 {
            self.usage.cost_usd += cost_usd;
        }
        let _ = self.wall_now();
    }

    pub fn record_turn(&mut self) {
        self.usage.turns = self.usage.turns.saturating_add(1);
        let _ = self.wall_now();
    }

    pub fn status(&mut self) -> BudgetStatus {
        let elapsed = self.wall_now();
        let mut warnings = Vec::new();
        let mut check = |kind: BudgetKind, used: f64, limit: f64, unit: &str| -> Option<BudgetExhaustion> {
            if limit <= 0.0 {
                return None;
            }
            let pct = used / limit * 100.0;
            if used >= limit {
                return Some(BudgetExhaustion {
                    kind,
                    used,
                    limit,
                    message: format!(
                        "{} budget exhausted: {:.2} / {:.2} {unit}",
                        kind.as_str(),
                        used,
                        limit
                    ),
                });
            }
            if pct >= 80.0 {
                warnings.push(BudgetWarning {
                    kind,
                    used,
                    limit,
                    percent: pct,
                });
            }
            None
        };
        if let Some(ms) = self.limits.wall_clock_ms {
            if let Some(e) = check(BudgetKind::WallClock, elapsed as f64, ms as f64, "ms") {
                return BudgetStatus::Exhausted(e);
            }
        }
        if let Some(t) = self.limits.max_tokens {
            if let Some(e) = check(BudgetKind::Tokens, self.usage.total_tokens as f64, t as f64, "tokens") {
                return BudgetStatus::Exhausted(e);
            }
        }
        if let Some(c) = self.limits.max_cost_usd {
            if let Some(e) = check(BudgetKind::Cost, self.usage.cost_usd, c, "usd") {
                return BudgetStatus::Exhausted(e);
            }
        }
        if let Some(t) = self.limits.max_turns {
            if self.usage.turns >= t {
                return BudgetStatus::Exhausted(BudgetExhaustion {
                    kind: BudgetKind::Turns,
                    used: self.usage.turns as f64,
                    limit: t as f64,
                    message: format!("turns budget exhausted: {} / {}", self.usage.turns, t),
                });
            }
            if self.usage.turns as f64 / t as f64 >= 0.8 {
                warnings.push(BudgetWarning {
                    kind: BudgetKind::Turns,
                    used: self.usage.turns as f64,
                    limit: t as f64,
                    percent: self.usage.turns as f64 / t as f64 * 100.0,
                });
            }
        }
        if warnings.is_empty() {
            BudgetStatus::Ok
        } else {
            self.warned = true;
            BudgetStatus::Warning(warnings)
        }
    }

    pub fn exhausted(&mut self) -> Option<BudgetExhaustion> {
        match self.status() {
            BudgetStatus::Exhausted(e) => Some(e),
            _ => None,
        }
    }

    pub fn warning(&mut self) -> Option<Vec<BudgetWarning>> {
        match self.status() {
            BudgetStatus::Warning(w) => Some(w),
            _ => None,
        }
    }

    /// Structured, non-panicking stop summary for budget exhaustion.
    pub fn graceful_summary(&mut self, notes: &[String]) -> Option<String> {
        let exhaustion = self.exhausted()?;
        let mut out = String::new();
        out.push_str("Stopped gracefully: budget exhausted.\n");
        out.push_str(&format!("- reason: {}\n", exhaustion.message));
        out.push_str(&format!(
            "- usage: {} turns, {} tokens ({} prompt + {} completion), ${:.4}, {} ms\n",
            self.usage.turns,
            self.usage.total_tokens,
            self.usage.prompt_tokens,
            self.usage.completion_tokens,
            self.usage.cost_usd,
            self.usage.elapsed_ms
        ));
        out.push_str("- partial work is preserved in the checkpoint; rerun with a larger budget or `continue` to resume.\n");
        if notes.is_empty() {
            out.push_str("- notes: (none)\n");
        } else {
            out.push_str("- notes:\n");
            for n in notes {
                out.push_str(&format!("  - {n}\n"));
            }
        }
        Some(out)
    }

    pub fn meters_json(&mut self) -> crate::json::Json {
        let elapsed = self.wall_now();
        let mut obj = crate::json::Json::object();
        obj.insert("elapsed_ms", crate::json::Json::num(elapsed));
        obj.insert("total_tokens", crate::json::Json::num(self.usage.total_tokens));
        obj.insert("cost_usd", crate::json::Json::num(self.usage.cost_usd));
        obj.insert("turns", crate::json::Json::num(self.usage.turns));
        let status = match self.status() {
            BudgetStatus::Ok => "ok",
            BudgetStatus::Warning(_) => "warning",
            BudgetStatus::Exhausted(_) => "exhausted",
        };
        obj.insert("status", crate::json::Json::str(status));
        obj
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_validate_and_report_unlimited() {
        assert!(BudgetLimits::unlimited().is_unlimited());
        assert!(BudgetLimits::unlimited().validate().is_ok());
        let bad = BudgetLimits {
            wall_clock_ms: Some(0),
            ..Default::default()
        };
        assert!(bad.validate().is_err());
        let bad_cost = BudgetLimits {
            max_cost_usd: Some(f64::NAN),
            ..Default::default()
        };
        assert!(bad_cost.validate().is_err());
        let bad_turns = BudgetLimits {
            max_turns: Some(0),
            ..Default::default()
        };
        assert!(bad_turns.validate().is_err());
    }

    #[test]
    fn warnings_then_exhaustion_for_each_budget_kind() {
        let mut b = BudgetManager::new(BudgetLimits {
            wall_clock_ms: None,
            max_tokens: Some(100),
            max_cost_usd: Some(2.0),
            max_turns: Some(10),
        });
        assert_eq!(b.status(), BudgetStatus::Ok);
        b.record_usage(50, 30, 0, 1.6);
        match b.status() {
            BudgetStatus::Warning(w) => {
                assert!(w.iter().any(|x| x.kind == BudgetKind::Tokens));
                assert!(w.iter().any(|x| x.kind == BudgetKind::Cost));
            }
            other => panic!("expected warning, got {other:?}"),
        }
        b.record_usage(20, 10, 0, 0.6);
        let ex = b.exhausted().expect("tokens exhausted");
        assert_eq!(ex.kind, BudgetKind::Tokens);
        let summary = b.graceful_summary(&["tests not yet run".into()]).unwrap();
        assert!(summary.contains("Stopped gracefully"));
        assert!(summary.contains("tokens budget exhausted"));
        assert!(summary.contains("tests not yet run"));
        assert!(summary.contains("checkpoint"));
        assert_eq!(b.meters_json().get("status").unwrap().as_str(), Some("exhausted"));
    }

    #[test]
    fn wall_clock_and_turn_budgets_exhaust_gracefully() {
        let mut b = BudgetManager::new(BudgetLimits {
            wall_clock_ms: Some(1_000),
            max_tokens: None,
            max_cost_usd: None,
            max_turns: None,
        });
        b.advance_clock_for_test(850);
        assert!(matches!(b.status(), BudgetStatus::Warning(_)));
        b.advance_clock_for_test(200);
        let ex = b.exhausted().unwrap();
        assert_eq!(ex.kind, BudgetKind::WallClock);
        assert!(b.graceful_summary(&[]).unwrap().contains("notes: (none)"));

        let mut turns = BudgetManager::new(BudgetLimits {
            wall_clock_ms: None,
            max_tokens: None,
            max_cost_usd: None,
            max_turns: Some(3),
        });
        for _ in 0..3 {
            turns.record_turn();
            let _ = turns.status();
        }
        assert_eq!(turns.exhausted().unwrap().kind, BudgetKind::Turns);
    }

    #[test]
    fn cost_limit_exhaustion_and_no_panic_on_weird_values() {
        let mut b = BudgetManager::new(BudgetLimits {
            wall_clock_ms: None,
            max_tokens: None,
            max_cost_usd: Some(0.01),
            max_turns: None,
        });
        b.record_usage(1, 1, 0, f64::NAN);
        b.record_usage(1, 1, 0, -5.0);
        assert_eq!(b.usage().cost_usd, 0.0);
        b.record_usage(10, 10, 0, 0.01);
        assert_eq!(b.exhausted().unwrap().kind, BudgetKind::Cost);
        // Saturating accumulation never panics.
        let mut huge = BudgetManager::new(BudgetLimits::default());
        huge.record_usage(u64::MAX, u64::MAX, 0, f64::MAX);
        let _ = huge.status();
    }
}
