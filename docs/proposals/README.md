---
role: routing
update-when: A proposal is added, split, reclassified, completed, removed, its scope, implementation dependencies, or readiness changes, or proposal authoring-policy routes change.
---

# Proposals

The catalog in this directory contains only planned or incomplete work. Every
proposal page in this directory declares `role: proposal`. Proposal text is not
current language behavior unless the matching page under `../specification/`
also states it.

## Read First

- Current behavior: [Language Specification](../specification/README.md).

## Ready

- [Propagate Task Failures Through Join](integer-zero-divisors.md):
  apply the proposed worker-failure classification at both public `task::join`
  and the private HTTP/2 join adapter so the remaining non-cancellation
  failures propagate. The
  [HTTP/2 services](../specification/http2.md#propagated-worker-failures)
  already attempt to close owned resources for failures that propagate today,
  even when a cancellation request aborts successive close waits.
  Verify that newly propagated failures use that cleanup path without changing
  the primary failure or related-note order. Audit other resource-owning join
  callers.
- [Never Results and Process Termination](process-exit-divergence.md): add the
  `Never` bottom type and retain non-returning results through process exits,
  wrappers, function values, inference, and published interfaces, without
  termination analysis or result-polymorphic exit calls.

- [Executable typing specification](typing-executable-specification.md): extend expression and private evidence comparisons.

- [Named ADT Variant Fields](named-variant-fields.md): distinguish named and
  positional variants, add named construction and patterns, preserve evaluation
  order through formatting and tooling, and complete stdlib adoption plus its
  API design-guideline update before closing the proposal.
- [Preserve Callback Results Through Tracing](tracing-result-polymorphism.md):
  generalize tracing wrappers after the remaining generic-function dependencies;
  preserve callback values, typed errors, effects, and cleanup behavior.
- [Generic Functions](generic-functions.md): complete omitted-argument joint
  type/effect inference and joint monotype selection,
  artifact-only cross-package consumption, artifacts, and remaining
  tooling/backend acceptance.
  Source-loaded explicit direct calls across modules and dependency packages,
  including joint declarations with fixed ordinary arguments and an inferred row,
  expression-local ordinary-only omitted-argument inference, and ordinary-type
  pending-local completion, and transparent local and public schemes, including
  re-exports, are current behavior in the type and execution specifications.
  Joint schemes support complete explicit ordinary calls; ordinary-only schemes
  also support inferred calls and complete monotype function-value selection.
  Rigid definition checking and execution with shared JVM bodies also belong to
  that current boundary.
  Qualified spellings with the same declaration owner, concrete private
  inference, and private-wrapper effect retention belong to that current boundary.
  Binder provenance for rejected body results, concrete-only body and contract
  operands, and rigid call-argument mismatches belongs to the current
  [diagnostic contract](../specification/diagnostics-json.md#diagnostic-families).
- [Filesystem IO Feasibility](filesystem-io-feasibility.md): complete the
  remaining F4 provider positional conformance and host positional IO outside
  the bounded rooted-host `ReadFile` read and `WriteFile` write slices,
  uncertain host-seek cursor outcomes, broader host translation, open-mode,
  metadata,
  namespace-mutation, remaining truncate adapters, append, and sync. F5 covers
  cleanup.
  Direct-facade
  outcomes and provider-count validation, empty-request bypass, `read_exact`,
  `write_all`, bounded `io::copy`, scoped-fake open-resource seek,
  provider-side seek-beyond-end sequential writes and zero-gap policy,
  positional-cursor behavior, the bounded JVM rooted-host seek-beyond-end
  sequential extension and prevalidated invalid-seek preservation, bounded
  rooted-host `WriteFile` positional-write observations and limits, bounded
  `ReadFile` open/read and normal-release observations, rejected host
  read/write-publication release, bounded scoped-fake and rooted-host `WriteFile`
  truncation with per-open cursor and failure/recovery limits, F2, and F3 are
  implemented and belong to the current [filesystem and byte IO specification](../specification/standard-library-filesystem-io.md).
  The target does not require the production filesystem API to be implemented
  first.
- [Filesystem And Shared Byte IO](filesystem-io.md): implement the remaining
  production filesystem, shared IO, and adapter rollout under the fixed
  capability, outcome, and ownership contract. Complete and reuse F4–F5
  conformance before production delivery; it is not a Ready-promotion gate.

## Design In Progress

- [Prelude Callback Effect Rows](prelude-callback-effect-rows.md): choose how
  `vec_map` forwards callback effects while preserving existing call forms.

- [Typed HTTP/2 Decision Projections](http2-typed-decisions.md): complete the
  per-family public view, payload, signature, and status/getter retirement map.
  No prototype or generic-function implementation is required for Ready.
- [Single-receiver and Receiver-list Channel Waits](channel-wait-api.md):
  resolve owning declarations, type/constructor paths, imports, and tooling
  publication of channel error and policy types alongside compiler-known calls.
  Deterministic waits, rendezvous preservation, and migration audits are
  implementation acceptance.
- [Typed Predicate Logic and Flow Facts](typed-predicate-facts.md): review the
  implementation-first hybrid proof policy against transfer and consumer
  contracts before promotion; full sema/consumer acceptance is delivery work.
- [Contract-bearing Callable Types](contract-bearing-callable-types.md):
  settle clause ordering, nesting, effect-row placement, canonical source,
  and compatibility with the predicate prerequisite's hybrid policy.
  Grammar prototypes and passing type/consumer tests are not Ready prerequisites.
- [Static Contracts for Composable Calls](static-contracts.md): resolve the
  predicate and callable contracts, source-dependency/recursive-summary
  invalidation transitions, and concrete diagnostic/documentation schemas.
  Full body, lowering, and publication verification is implementation acceptance.

## Planning Inventory

- The [agent-language-services umbrella](agent-language-services.md) remains a
  planning inventory only for the unimplemented transitive-dependency,
  remaining symbol, conformance-gate, and plugin work. Do not select the
  umbrella directly.

## Scope Decisions

- The one-virtual-thread-per-task JVM candidate did not satisfy its fixed
  controlled adoption gates with the retained wait algorithms. It is no longer
  active proposal work; see
  [JVM Lightweight Task Worker Selection](../reference/source-decisions/records/result-jvm-lightweight-task-worker-selection.md).
- The hypothetical missing-provider descriptor diagnostic has no independently
  justified production provider feature. It is no longer active proposal work;
  see [Variant Descriptor Provider Boundary](../reference/source-decisions/variant-descriptor-provider.md).

## Selection Rule

Before implementing a proposal, compare it with the matching specification
page and executable cases. Select only a complete proposal page listed under
Ready. If Ready contains no suitable implementation target, report that there
is no target instead of selecting work from another section.

Do not select work that is already covered by the current specification or
only extends a numbered, width-based, arity-based, route-count, or diagnostic-id
sequence. Such work needs a concrete new capability.

## Proposal Shape

For acceptance models, Ready promotion, bounded feasibility work, canonical
source, and related work, follow
[Proposal Authoring Policy](../reference/proposal-authoring.md).

## Update When

Promote observable behavior to executable evidence under
`../../examples/specification/` first when practical, then update the smallest
matching specification page. Delete completed, rejected, superseded, and
otherwise closed proposals and remove them from this catalog. Preserve only
durable rationale that remains useful independently of proposal completion
under `../reference/source-decisions/`.
