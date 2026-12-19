# RFC 0002 — Event Schema

Status: accepted (P0, roadmap item 0) · Owner: runtime spine · Supersedes: ad-hoc progress strings

## Summary

All cross-layer traffic is typed events on a bus: one `Event` record with a kind,
timestamp, turn, provenance, and redacted payload. Every layer logs into it; UI,
traces, eval harness, and the improvement engine render the same stream.

## Motivation

Streaming UI, diff approval, audit log, and failure mining all need one spine.
Progress lines and tool events today are ad-hoc strings pinned by tests; the bus
makes them data. Every layer observable (plan §4) and every boundary permissioned
(policy decisions ride the same events).

## Schema

`events.rs` defines `EventKind` covering the turn lifecycle
(`turn_started`, `provider_started/delta/completed`, `tool_started/completed`,
`tool_requested`), cognition (`contract_drafted`, `plan_updated`,
`stuck_detected`, `recovery_planned`, `critic_completed`), safety
(`policy_decision`, `approval_requested/resolved`), memory (`context_compacted`),
budgets (`budget_warning`, `budget_exhausted`), durability
(`checkpoint_saved`, `evidence_recorded`, `verification_started`), and outcomes
(`task_completed`, `cancelled`).

Each event carries: `kind`, `ts` (epoch ms), `turn`, optional `session`/`task`
ids, provenance (layer + untrusted flag), and a redacted payload. Terminal turn
states (`Completed | Escalated | Failed | Cancelled`) transition only to
`Idle | Contracting | Planning`; `Interrupted` does not exist — an interrupted
in-flight turn is cancelled before the new one.

## Persistence and redaction

Events persist append-only JSONL through `events::append_jsonl_safe`, which
redacts every line at the persistence boundary (`vault::redact` before bounded
truncation), so traces never carry secrets. Session store appends redact the
same way. The audit log is never rewritten.

## Rollout

Additive module behind the current loop; existing byte-stable piped output pins
stay sacred (D6). Acceptance: B2 ledger rendered from events; C1 policy decision
in every tool-call trace; red-team A7 corpus green.
