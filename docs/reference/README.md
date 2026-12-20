---
role: routing
update-when: A reference document is added, moved, reclassified, or removed, or a reference index route changes scope.
---

# Reference

Stable policy, rationale, and source-support material lives here. Use
`../specification/` for current language behavior, then return here when work
needs repository policy, rationale, source support, or toolchain reference
material.

## Read First

- Current language behavior: [specification/README.md](../specification/README.md).
- Task-specific behavior route: [specification/topic-map.md](../specification/topic-map.md).
- Rationale route: [specification/source-decisions.md](../specification/source-decisions.md).

## Fast Routes

- Documentation structure, metadata, presentation, and specification writing:
  [documentation-authoring.md](documentation-authoring.md).
- Proposal acceptance, readiness and completion, canonical source, and related
  work: [proposal-authoring.md](proposal-authoring.md).
- Source-syntax expression and block forms, token boundaries, scopes, and
  design-review evidence: [source-syntax-design.md](source-syntax-design.md).
- Standard-library public API scope, cardinality, generic dependencies, outcomes,
  capabilities, progress, and canonical ownership:
  [standard-library-api-design.md](standard-library-api-design.md).
- Standard-library ADT type names, variant names, and constructor qualification:
  [standard-library-adt-naming.md](standard-library-adt-naming.md).
- Implemented behavior: [specification/topic-map.md](../specification/topic-map.md).
- Legacy grammar route: [grammar.md](grammar.md).
- Human rendering of analysis diagnostics:
  [specification/diagnostics-json.md](../specification/diagnostics-json.md).
- Machine-readable command output:
  [specification/json-output.md](../specification/json-output.md).
- Unit test design, case replacement evidence, and timing budgets:
  [unit-test-design.md](unit-test-design.md).
- CLI integration test harness:
  [toolchain-test-harness.md](toolchain-test-harness.md).
- HTTP/2 public symbol migration and residual-name classification:
  [http2-standard-module-migration.md](http2-standard-module-migration.md).
- Implemented rationale: [source-decisions/README.md](source-decisions/README.md),
  then [source-decisions/topic-map.md](source-decisions/topic-map.md) when the
  category is unclear.
- Isolated predicate-model work accounting, mandatory-domain limits, and oracle
  basis: [Predicate Work Policy Rationale](source-decisions/predicate-work-policy.md).
  This supports a planned policy, not current compiler verification.
- Source support behind rationale: [bibliography/README.md](bibliography/README.md).

## Read When

- Use `../specification/` before changing implemented behavior, tests,
  diagnostics, commands, JSON output, runtime behavior, or examples.
- Use [toolchain-test-harness.md](toolchain-test-harness.md) before changing
  CLI integration case layout or assertion policy.
- Use `source-decisions/` after a language page needs rationale; start with
  its README before opening category pages or records.
- Use `bibliography/` after a rationale or claim needs source support.

## Route Boundaries

- Planned behavior belongs in `../proposals/`.
- Historical gap evidence belongs in the matching proposal or reference page.
- Implemented language behavior belongs in
  [specification/README.md](../specification/README.md).
- Check the source and destination README files before moving text between
  route areas.

## Skip Unless Needed

- Do not open broad detail records before a route page names the needed
  subject.
- Do not scan individual source-decision records before a topic route points to
  one.
- Do not use proposal text as current behavior when `../specification/` has a
  matching page.
