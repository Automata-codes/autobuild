# RFC 0001 — Task Contract

Status: accepted (P0, Workstream B §6.2) · Owner: cognition · Supersedes: nudge heuristics

## Summary

Every task executes against a durable `TaskContract`: goal, checkable acceptance
criteria, constraints (paths, languages, sandbox tier, budgets), and the evidence
the definition of done requires. The model drafts it from the user request; the
operator confirms or amends; it survives compaction by construction. The finish
check evaluates against the contract instead of vibes.

## Motivation

Today "done" is a model claim plus an optional operator-supplied verify command.
Goal understanding has no artifact: ambiguity is guessed instead of escalated, and
nothing survives compaction except chat prose. Every later system (critic,
evidence gate, eval harness, escalation) needs one durable object to read.

## Contract

- `TaskContract { subject, criteria, constraints, evidence_required }` persisted
  with the session and checkpointed after every turn (see RFC 0002).
- Drafting (`contract::draft_contract`) returns `Result<TaskContract, Escalation>`:
  when criteria are not checkable, or the request is ambiguous under the drafting
  rules, the contract is not ready and the agent escalates instead of proceeding.
- `CriterionCheck` models each criterion's check state; finish evaluation
  (`check_finish`) requires every criterion satisfied **and** recorded evidence
  (verification green, critic pass) **and** a green workspace fingerprint at the
  current fingerprint — stale evidence invalidated by any workspace mutation.
- Constraints carry sandbox tier, network allowlist, budgets; the policy engine
  consumes them per task.

## Checkability rule

A criterion is checkable iff a mechanical oracle can decide it (test green,
file matches pattern, command exits 0). Uncheckable criteria block drafting and
escalate; the operator amends or the task stops. No guessing.

## Rollout

Behind the existing session loop as an additive module; existing pins untouched.
Acceptance: B1 (no task executes without a checkable contract; ambiguous goals
escalate) pinned by `contract::tests`.
