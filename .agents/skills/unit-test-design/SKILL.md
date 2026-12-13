---
name: unit-test-design
description: Add, consolidate, replace, or review Rust tests and Veln standard-library companions, including harness implementation tests but not harness cases.
---

# Unit Test Design

Follow the [design policy](../../../docs/reference/unit-test-design.md).

## Decide what to add

1. Apply [test placement](../../../docs/reference/toolchain-test-harness.md#test-placement-policy).
   Route standard-library API behavior to companions and public CLI
   integration to harness cases. Stop here for harness cases. Otherwise test
   the owning boundary.
2. State the invariant. Find existing tests and map specification rules,
   implementation branches, interior classes and on/off points.
3. Strengthen a covered row rather than duplicating it. Add a missing class
   or boundary to the existing table. For a regression preserve the trigger;
   check both sides of a boundary bug and update the map.
4. Keep isolation-sensitive cases standalone. Otherwise use a named loop
   for three or more classes. Consider a deterministic Rust property only
   with an independent oracle. Keep fixed boundaries and regressions.
5. Measure changed tests with nextest or `bash scripts/agent-stdlib-test`.
   Use `$agent-safe-local-runs` for broad or generated workloads. Check the
   [timing budget](../../../docs/reference/unit-test-design.md#timing-budget-and-review).

## Review

- Does every row identify its class or point, with one procedure, independent
  expectations and isolated state? Can one run identify every mismatch by
  row name, input, expected and actual values, and locate a panic?
- Does a property reach the claimed classes and stages at its fixed seed and
  count? Use `$dependency-review` before proposing a test dependency.
- For consolidation, apply the [per-family criteria](../../../docs/reference/unit-test-design.md#decide-per-family)
  to the formatted trial. Check both source thresholds and both time budgets.
  Review one invariant family per PR. Commit the one-for-one move separately
  from any reduction.
  Apply the [removal checks](../../../docs/reference/unit-test-design.md#evidence-required-to-remove-or-replace-a-case)
  to every omitted case. Keep cases with incomplete evidence.

## PR record

Identify the invariant, class or boundary and timing impact. For migrations
also record:

- Rule and branch distinctions, both sides of limits and their row names.
- Old test → row or property, retained witness and transferred assertions.
  For properties include oracle and distribution by class, outcome and stage.
- Before/after function and input counts. Report [source lines](../../../docs/reference/unit-test-design.md#measure-test-source)
  by procedure and fixture, including helpers, with net savings and percentage.
- Record medians and ranges for comparable test-target builds and nextest runs
  or companion stages. Include peak build memory, budget comparisons and any
  secondary time savings.
- Module line and branch deltas, mutation outcomes before/after (including
  off-by-one changes), survivor sets if available and a sample row failure.
- Retained candidates, protected points and isolation exclusions with reasons.
- Reproduction commands for local evidence and decisions (situation, default,
  consequence). Follow the [PR template](../../../.github/pull_request_template.md).
- Carry forward the cumulative record from the last migration PR: families,
  PRs, individual and total savings, skipped trials and exclusions with reasons,
  consecutive misses and the comparison with baseline CI times.
