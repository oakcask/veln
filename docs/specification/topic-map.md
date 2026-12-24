---
role: routing
update-when: A specification topic route is added, moved, renamed, or its scope summary no longer points to the smallest current behavior page.
---

# Language Topic Map

Use this page when you know the kind of behavior being changed but not the
smallest specification page to read. Choose the narrowest subject route and
stop when its authoritative page answers the task. The routes below are
discovery guidance; the linked subject pages own behavior and evidence.

## Source Surface

- Modules, items, expressions, literals, comments, tests, doctests, grammar,
  schema declarations, and schema field eligibility:
  [source-surface.md](source-surface.md).
- Call-site-aware declarations, direct and indirect propagation, runtime
  callbacks, source-location values, editor presentation, and related
  diagnostics:
  [call-site-declarations.md](call-site-declarations.md).
- Type annotations, inference, assignment compatibility, and operators:
  [types.md](types.md).
- Executable typing rules, expression admission certificates, and checked fixtures:
  [typing/README.md](typing/README.md).
- Source name resolution and source identifier casing:
  [name-resolution.md](name-resolution.md).
- Compiler-provided source-less lookup registry validation:
  [source-less-lookup.md](source-less-lookup.md).
- Effect labels, stdio, file-system, network, time, process, and concurrency
  calls: [effects.md](effects.md).
- Compiler-known descriptor metadata and prelude helpers:
  [prelude-helpers.md](prelude-helpers.md).
- Editor lexical fallback, semantic token classes, LSP diagnostic projection,
  completion, signature help, definition, references, rename, and full-token
  encoding:
  [editor-support.md](editor-support.md).

## Contracts And Holes

- Start at [contracts-holes.md](contracts-holes.md) when a task touches both
  contracts and holes.
- Contract clauses, predicate validation, runtime obligations, blame, and
  result bindings: [contracts.md](contracts.md).
- Hole diagnostics and satisfy constraints: [holes.md](holes.md).
- Advisory repair candidate records, concrete edits, application policy, the
  `repair` command gate, and future-work boundary:
  [repair-candidates.md](repair-candidates.md).
- Applying repair candidates, confirmation, override, verification, and
  rollback: [repair-application.md](repair-application.md).

## Commands And Output

- MCP stdio lifecycle, workspace project selection, resources, saved
  diagnostics, saved navigation and source presentation, tool declarations,
  and atomic refresh:
  [mcp.md](mcp.md).
- Command routes: [commands.md](commands.md).
- Shared analysis gates and source discovery:
  [command-analysis.md](command-analysis.md).
- Checking, formatting, documentation, running, and testing:
  [command-check.md](command-check.md), [command-fmt.md](command-fmt.md),
  [command-doc.md](command-doc.md), [command-run.md](command-run.md), and
  [command-test.md](command-test.md).
- Choosing the command-specific machine-readable output page:
  [json-output.md](json-output.md).
- Advisory source dependency metrics, dependency-cycle policy checks,
  experimental exact whole-body similarity, and metrics JSON:
  [command-metrics.md](command-metrics.md), then [metrics-json.md](metrics-json.md).
- Analysis diagnostics: human related notes and the shared JSON envelope,
  spans, and stable details: [diagnostics-json.md](diagnostics-json.md).
- Human output and runtime errors from `veln run`:
  [command-run.md](command-run.md#human-output-and-errors).
- Human test output for runtime failures:
  [command-test.md](command-test.md#gates-and-failures).
- Hole candidate JSON fields and application policy:
  [repair-candidates.md](repair-candidates.md), then
  [diagnostics-json.md](diagnostics-json.md).
- Run JSON envelope, captured streams, and runtime failures:
  [run-json.md](run-json.md).
- Test JSON selection, case records, failures, errors, and summaries:
  [test-json.md](test-json.md).
- Repair JSON preview, apply, refusal, edit, verification, and summary records:
  [repair-json.md](repair-json.md), after
  [repair-application.md](repair-application.md) for write gates.

## Runtime, Examples, And Rationale

- Transport-independent package snapshot digest inputs, transcript, spelling,
  and fixed vectors: [package-snapshots.md](package-snapshots.md).
- Transport-independent package documentation catalogs, canonical result
  bytes, documentation digest, resource URI identity, gates, and disclosure
  boundaries: [package-documentation.md](package-documentation.md).
- Transport-independent language-reference catalog artifact, digest, Markdown
  renderer, MCP publication, source authorities, build generation, and
  verification:
  [language-reference-catalog.md](language-reference-catalog.md).
- Agent routing between published language topics and repository documentation:
  [agent-language-routing.md](agent-language-routing.md).
- Canonical package virtual-source URIs, listing, and exact resolution:
  [package-virtual-sources.md](package-virtual-sources.md).
- HTTP/2 frame, diagnostic, HPACK, and core modules, connection drivers, and
  service ownership and join cleanup: [http2.md](http2.md).
- Exported integer and binary64 boundary constants, non-finite values, and
  explicit rounding and checked truncation between `Int` and `Float`:
  [standard-library-numeric-constants.md](standard-library-numeric-constants.md).
- Exported standard-library network values, pure host-port helpers, the nominal
  network-operation boundary and direct facade, the host system handler and
  its resource lifecycle, the complete-write helper, and the typed duplex
  stream adapter:
  [standard-library-networking.md](standard-library-networking.md).
- Exported filesystem and shared byte IO declarations, opaque capability
  boundaries, file-view families, provider-bound namespace-token factories,
  the bounded five-family registration and projection prototypes,
  provider-bound facade dispatch, bounded complete-read, complete-write, and
  cross-provider copy outcomes and progress, atomic provider state, concurrent
  provider transitions, the bounded provider-owner release lifecycle, rooted-host
  read-only and writable opens with sequential and positional IO, bounded
  scoped-fake and rooted-host truncation, and the remaining runtime limits:
  [standard-library-filesystem-io.md](standard-library-filesystem-io.md).
- Exported pure portable path values, ordered lexical validation, exact
  spelling identity, composition, and host-path separation:
  [standard-library-paths.md](standard-library-paths.md).
- Standard-library observation effect, public no-op and recording handlers,
  typed attributes, trace context, scoped span lifecycle, explicit child-task
  context propagation, explicit channel-value context attachment, explicit
  fan-in parent and link selection, carrier context injection and extraction,
  and call-site-aware structured logs, named domain events, counter increments,
  histogram samples, production metric-cardinality admission, synchronous JSON
  Lines export, and bounded buffered handler and direct observation and span
  export with explicit shutdown and bounded health reporting:
  [standard-library-observability.md](standard-library-observability.md).
- JVM execution behavior, values, calls, control flow, schema execution and
  codecs, and host boundaries:
  [execution.md](execution.md).
- JVM classfile limits and generated artifact deployment:
  [execution.md#jvm-classfile-limits](execution.md#jvm-classfile-limits).
- User-facing source examples: [examples.md](examples.md).
- Stability boundary and explicit non-goals: [overview.md](overview.md).
- Decision rationale after the behavior page is not enough:
  [source-decisions.md](source-decisions.md).
