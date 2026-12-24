---
role: reference
authority: normative
update-when: Rust unit or integration test design, standard-library companion tables, case replacement evidence, test source accounting, test build or nextest timing budgets, or CI test-build parallelism or coverage collection changes.
---

# Unit Test Design

Reduce repeated test code without losing a detectable failure, making it
harder to diagnose, or increasing CI time. A speedup is a secondary benefit,
not a substitute for source savings. Count **inputs exercised**, not just test
functions. A loop can save process launches while still running every input.

Use the [test placement policy](toolchain-test-harness.md#test-placement-policy)
first. This policy covers Rust tests in `crates/` and `tools/`, including
integration tests and tests of the harness implementation. It also covers
standard-library companion tables. It does not consolidate harness cases,
generated or saved-navigation conformance tests, doctests, or fuzz smoke runs.
Record uncertain scope as excluded with a reason.

## Map the invariant before editing

1. State what must be observable for a given input. Include failure behavior
   and any state that must survive. Split unrelated invariants even if setup
   is identical.
2. Partition inputs by **both** the rules in the
   [current specification](../specification/README.md) or other contract and
   the implementation decisions exercised. Check branches with per-test
   coverage. If unavailable, record unverified distinctions and keep the
   cases. Split uncertain classes. Distinct rules stay separate even if they
   share code.
3. List each boundary separately from the interior of its class. For each
   limit identify the value **on** the boundary and the first value **off** it
   on the other side. Check both ends of a bounded interval. Inspect comparisons,
   constants, length and emptiness checks, and checked or saturating arithmetic.
   Consider empty, singleton, first and last elements, nesting limits, overflow,
   special floats, UTF-8 byte cuts, span endpoints and an unterminated last line.
4. Assign each existing or proposed case to its class and any boundary points.
   Map a multi-purpose case to every invariant it checks. Keep unclassified
   cases and refine the map. A repeated interior is a **candidate**, not proof
   that a case can go. A boundary can only be redundant at the identical point
   with the same value and assertions.

For example, given `require max >= 10`, the
[integer repair rule](../specification/holes.md#requirement-matching-limits)
can prove `max > t` for integer literals up to `9`. The interior example
`t = 5` cannot replace the last provable threshold or the first unproved one.

| Row | Threshold | Role | Expected evidence for `max` |
| --- | ---: | --- | --- |
| weaker | 5 | Provable interior | Statically satisfied |
| adjacent | 9 | On the upper limit | Statically satisfied |
| equal | 10 | Off by one | Manual review |

## Choose the smallest useful test

Extend the existing check of the invariant. Strengthen an input or expectation
instead of adding another representative of a covered interior. Add a missing
boundary even if its class is covered. For a regression, keep the exact trigger;
add both sides of a newly discovered boundary or document the new class.
Use a table when three or more classes are foreseeable. Keep a focused
single example when there is no useful family.

### Keep isolation

Do not combine tests that depend on process isolation, global hooks or locks,
initialization itself, child processes, JVMs, networking or a nextest
`threads-required` override. Keep timeout, concurrency, work-count and scaling
checks separate. Preserve compile-time visibility checks. Keep human rendering
tests separate unless only the inputs differ for the same rendering contract,
including related notes. Keep a regression standalone if a row cannot retain
its reproduction conditions. Leave uncertain cases alone.

### Named tables

- Loop in one test, not a macro that generates one nextest test per row.
  Use macros only for row notation, not to hide the checks.
  Use one invariant and one procedure. If the procedure depends on the row
  kind, split the table. Vary only inputs and literal expectations; never
  compute expectations with the code under test.
- Name rows stably. Retain the original test name and any regression identifier
  on migration. Record the class or named on/off point in the row or a comment.
  Use one representative per interior unless retaining additional evidence.
- Build expensive immutable fixtures once per table. Do not share mutable
  state between rows. Keep Rust helpers in the crate's test support. Test a
  reusable runner with multiple failures, including a panic, to verify that
  it identifies the rows and reports the other failures too.
- Run all rows and collect mismatches. Report each failing name, input,
  expected and actual result together in one panic. Identify the row even if
  the subject panics, for example by printing the row name before invocation.
- In Veln companions use a local case ADT, as in
  `CardinalityCase` in `crates/veln-stdlib/veln/metric.test.veln`. Return
  `Err` with row names, inputs, expectations and actual results. Keep scoped
  fake handlers in separate Veln test support. Use tables, not generators.

### Deterministic Rust properties

Use a property for a diverse interior only with an independent oracle: a
round trip, idempotence, a metamorphic relation, a simple reference model or an
invariant checker. For examples of metamorphic relations, see
`crates/veln-sema/src/tests/verification_metamorphic.rs`. Do not duplicate
the implementation. Fix seed and case count in code, not through the
environment. Keep longer searches in separate `#[ignore]` tests or use
`tools/veln-repo-fuzz`. Before proposing a generator dependency, compare it
with a small local generator on build time, peak memory, reproducibility,
shrinking and maintenance cost.

Count generated inputs by class and outcome under the actual CI budget.
Include valid and invalid inputs and the stage reached: parser rejection is
not evidence of semantic coverage. Do not replace examples in unreached
classes. Keep boundaries, past regressions and newly found counterexamples
as fixed rows even if the generator sometimes hits them.

## Evidence required to remove or replace a case

First move cases one for one, retaining inputs and assertions. Review that
change separately from any reduction. Before dropping a row, deleting a test
or substituting generated inputs, require **all** of the following:

1. Map the old case to retained evidence for the same invariant and class.
   Transfer every unique assertion, including counts, diagnostic IDs, messages,
   spans, related notes and preserved state. Verify the mapping against the
   contract, not just similar code paths.
2. Confirm that no distinct rule or boundary disappears. For a repeated
   boundary show the identical value and checks in a retained fixed row.
3. Compare covered lines **and branches** in the affected implementation
   modules under the same workload before and after. Use `cargo llvm-cov`
   or comparable CI reports. Check the actual counters: missing branch data
   is not evidence of unchanged branches. Do not lose covered lines or edges.
4. Temporarily mutate a deciding condition, branch or diagnostic in every
   affected class. Also change each adjacent boundary comparison by one
   (`<` versus `<=`, or shift a constant by one). For companions mutate the
   Veln implementation. Run the original and reduced groups against each
   identical mutation. Require the reduced group to detect every mutation
   the original group detected. Verify the intended assertion failed, not
   just the build or setup. Do not commit mutations. If using a mutation
   tool, also compare survivor sets.

Coverage alone cannot distinguish `<` from `<=`. If evidence is missing,
coverage falls, or a previously detected mutation survives, **keep the case**.
Revisit the partition before trying again. If a merged reduction later loses
an observed failure, pause further reductions and investigate the evidence
rule before resuming. Do not change production behavior or expected results
as part of consolidation.

## Measure test source

Measure both the affected family and the package before and after the change.
Count physical lines after `rustfmt`, excluding blank and comment-only
lines. Include inline test modules, integration tests and all test support.
Count a shared helper once in the total, including one introduced outside the
original file. Apply the same exclusions to `.test.veln` and `_test.veln` files.

Report two subtotals that add up to the total:

- **Procedure:** setup, execution, assertions and reporting. Count a line that
  mixes executable code and a literal here, not in both subtotals.
- **Fixture data:** literal inputs and expectations, including lines of embedded
  Veln source. Count standalone row labels with the data.

Report lines saved and the percentage of the original total. For example,
replacing 60 lines of setup with 20 lines of calls and a new 25-line helper
saves 15 lines, not 40. Share immutable fixtures and consolidate repeated
procedures. Do not pack lines, bypass formatting, obscure checks behind macros,
shorten meaningful names or discard failure context to improve the count.

## Timing budget and review

### Measure the cost of consolidation

Before migrating a family, record a baseline and try the new shape locally.
Keep the same inputs, assertions and failure context. Measure source and time
independently. Fewer lines do not establish a faster build.

- **Rust build:** Warm the dependencies. Rebuild the affected test targets
  without incremental compilation under the test profile. Compare the same
  test targets before and after the prototype, including linking and peak
  memory. Keep instrumentation, toolchain and parallelism fixed. Run builds
  serially.
- **Execution:** Sum nextest JUnit testcase durations by binary across shards.
  Estimate saved work from removable inputs separately from avoided process
  launches and fixture initializations. Do not count startup twice when using
  whole-test timings. For companions compare the same batches and stages from
  `bash scripts/agent-stdlib-test`. Do not credit a process saving for an
  unchanged batch count.

### Decide per family

Start with the largest groups with repeated setup and assertions. Similar
code suggests where to look, not which cases to drop. Review one invariant
or closely related family per PR. Commit the one-for-one move separately
from any evidenced removal.

Keep a migration only if **all** of these hold:

- The invariant map is complete. The family permits shared execution, and
  the new shape preserves isolation, assertions and failure reports.
- The formatted family, including new support, saves **at least
  30 lines and at least 20%** of its original total. Charge a new helper in
  full on introduction. Do not count its cost or its savings twice.
- Both build and execution fit the review budgets below.

Discard a trial that misses a condition and record why. An estimate of
repository-wide savings is for reporting only. A small forecast or an
unmeasurable speedup does not disqualify a family.

During a consolidation series, carry the cumulative record in each migration
PR. Include migrated families and PRs, net and cumulative savings, exclusions
and failed trials with reasons, and consecutive misses. Compare repeated CI
build and execution measurements with the baseline as changes land. End the
rollout when candidates run out or ten consecutive mapped families miss the
criteria. Before stopping, revisit misses that a new helper could change.

### CI nextest limits

With or without coverage, a CI nextest suite that explicitly selects
`veln-sema`, including a package group, uses one build job to stay within the
memory limit. The build job limit does not reduce test execution parallelism.

| Suite | Guard for build and tests combined | GitHub Actions job limit |
| --- | --- | --- |
| Selects `veln-sema` | 11 minutes | 13 minutes |
| Other nextest suites | 9 minutes | 10 minutes |

Both use the same 4 GiB memory guard. The job limit leaves time outside the
command guard for setup and artifact handling. These are CI limits, not the
manual review budgets below.

### Review budgets

- Aim for **at most one second** per new table or property under covered CI.
  This leaves room below the three-second slow threshold in
  `.config/nextest.toml` and helps balance shards. Split longer tables by
  class. Do not truncate boundary coverage or treat runner timing as a
  functional assertion.
- Budget for **no growth beyond measured variation** in both the affected
  test-target build and the binary's summed test time. For each metric compare
  the new median with the base median plus the base range (maximum minus
  minimum). Use repeated runs under the same conditions. Report medians and
  ranges. Do not compare uninstrumented PR runs with covered main runs.
- Explain any overrun and identify offsetting savings or the remaining cost.
  An over-budget migration does not qualify. These are manual review budgets,
  not CI gates. Runner variation and instrumentation changes can hide or
  mimic savings. Reconsider monitoring if comparable runs show sustained
  growth that review misses.
