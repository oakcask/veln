---
role: specification
authority: normative
update-when: The veln test command selection, parallel execution, static-analysis gate, runtime failure, or output behavior changes.
specification-coverage: usage=#test-command; behavior=#selection-and-jobs; limits=#limits
---

# Test Command

Use `veln test [TARGET ...]` to execute selected top-level `test`
declarations and executable doctests. It shares parsing, semantic analysis,
checked-core lowering, typed IR, JVM execution, and cache behavior with
`run`, including the [cache and launcher ordering](command-run.md#jvm-cache).
Ordinary functions are not selected merely because they have no
parameters.

## Selection and jobs

Without targets, `test` selects top-level tests in discovered `.test.veln`
companion files, `*_test.veln` integration files, and any other discovered
source containing a top-level test. Explicit files and recursive directories
select tests from those files, including non-test source files.

An explicit non-test source adds existing same-directory `.test.veln` and
`*_test.veln` peers when the base names match. An explicit test companion or
integration-test file is already a test target and does not seed source
dependency expansion. For explicit non-test source targets, `use` declarations
form a dependency graph: tests that transitively import a selected source are
added. If graph evidence is incomplete, the command widens to all discovered
tests and reports unknown selection confidence in JSON rather than
under-selecting.

`-j JOBS` and `--jobs JOBS` set the maximum concurrent runnable cases.
`JOBS` is a positive decimal integer. Without it, the command uses available
process parallelism and falls back to one job when unavailable. The active
worker count is clamped to runnable cases; an empty runnable set starts no
workers. The option is parsed before `--`, including after a target; after
`--`, the token is a test target. Zero, missing, malformed, repeated,
mixed-spelling, and overflowing values fail before discovery.

## Executable doctests

A doc-comment fence with info string `veln` becomes a generated private test.
The default wrapper returns `()` and declares `effects [stdio]`. The
`error=TYPE` attribute changes the wrapper to `Result<(), TYPE>` and adds
implicit `Ok(())`, allowing `?` in the visible body. Without `error`,
`?` can infer the error type from the immediately documented public
`Result<_, E>` function or consistently propagated calls.

The metadata surface is:

| Metadata | Behavior |
| --- | --- |
| `veln ignore` | Documentation-only; no generated source, diagnostics, case, or output expectation. |
| `veln fail` | Negative static example; requires at least one error diagnostic. Hint-only diagnostics do not satisfy it, and it creates no runtime case. |
| `runtime=contract clause=C predicate=P` | Expects a runtime `require`, `ensure`, or `invariant` failure matching kind, phase, clause, and predicate. |
| `runtime=ensure predicate=P` | Expects an `ensure` failure; optional function and blame constraints may be supplied. |
| `runtime=result value=V` | Expects the wrapper to return `Err(V)`. |
| `error=TYPE` | Declares the generated wrapper error type. |
| `veln-output stream=stdout` | Attaches expected stdout to the immediately preceding executable doctest. |
| `veln-output stream=stderr` | Attaches expected stderr to the immediately preceding executable doctest. |

Contract expectations accept optional `function=NAME` and `blame=SIDE`
constraints. Unknown attributes, empty values, missing required metadata,
duplicate output stream attributes, unsupported runtime kinds, missing output
streams, and unsupported stream names are static documentation diagnostics.

Lines beginning exactly with `> ` are hidden setup: the marker is removed in
generated source. `#` lines remain visible comments. A leading extra space
can make a literal source line beginning with `>` visible. Hidden setup is
included in static analysis but omitted from rendered documentation examples.

The generated source maps each doctest body line back to its documentation
comment coordinates. When a call expression has mapped start and end
boundaries, a call-site-aware function observes the original source path and
the original line, column, and byte-offset coordinates. The complete generated
span is used when either boundary is unavailable; a `SourceLocation` does not
mix the original path with generated coordinates. The focused mapping and
fallback contract is specified by
[Call-site Declarations](call-site-declarations.md#declaration-behavior).

## Expected output

An adjacent `veln-output` fence applies to the immediately preceding
executable doctest. When any output fence exists, an unfenced stream is expected
to be empty. Comparison reconstructs logical stdout and stderr from captured
stdio events and ignores the Markdown closing-fence newline as a raw-byte
assertion. Runtime expectation matching and output comparison are independent.

## Gates and failures

Static error diagnostics block the suite before Java execution. Selected cases
become blocked with reason `static_gate` in JSON. Hints alone do not block the
suite. The
[runnable-entry effect gate](effects.md#effect-labels) checks each selected
test's own retained effects. A retained user-defined effect blocks that case
before JVM execution; effects on another imported declaration cannot replace
those of the test. Reachable `begin` and `defer` forms
produce typed IR and execute; their cleanup behavior is specified by the
[execution boundary](execution.md#runtime-readiness-and-host-boundaries).
A module immutable value declaration in the selected analysis first reports
any finite-data initializer, annotation, public visibility, imported lookup,
or package-wide dependency diagnostic. Imported lookup retains package-aware
declaration identity. Valid declarations can execute in test workers; an actual
semantic error blocks the suite before any worker starts. The checked
[`module-value-runtime-execution`](../../examples/specification/test/module-value-runtime-execution/)
case exercises a successful worker read through the public test command.
Variant-refinement errors in the selected analysis are static diagnostics,
including errors for which recovery retains a type or constructor identity.
They start no test worker. Human and JSON output derive the diagnostic code,
details, primary span, and related notes from the same diagnostic.
A documentation source that cannot form a canonical virtual doctest path
reports `module.invalid_source_path` and exposes no doctest case or output
expectation for that source. Discovery and analysis continue for other selected
sources before the static gate blocks their cases. The virtual-source boundary
is specified by
[Call-site Declarations](call-site-declarations.md#declaration-behavior).

An ordinary `Int` division or remainder with a
[constant-zero divisor](types.md#constant-integer-divisors) in the selected
analysis fails the static gate before any test worker starts, unless it
satisfies an expected failure in a `veln fail` doctest.

A violated contract uses contract failure details; a returned `Err(value)`
uses result failure details. An `Int` division or remainder by zero in a
runtime contract predicate aborts predicate evaluation. If that failure reaches
the test runner, it observes a general runtime failure, not a violated
contract. The runner observes the same kind of failure when ordinary `Int`
division or remainder receives zero at runtime, or when a shift receives a
count outside `0..63`.
A worker's division by zero can instead be observed as an `Err(JoinError)` by
[`task::join`](effects.md#concurrency-calls). Closed scalar expressions use the
shared [typed-IR folding boundary](types.md#closed-scalar-expression-folding).

For a general runtime failure without a runtime expectation, human `test`
prints `not ok NAME` to stdout and reports the process exit status on stderr.
It does not replay the JVM's captured stderr. For example, it does not show
the located division diagnostic or the close notes from a
[propagated HTTP/2 worker failure](http2.md#propagated-worker-failures).
See the [test JSON failure record](test-json.md#cases) and
[stdio events](test-json.md#stdio-events) for how `test --json` reports the same
failure.
When a doctest expects a runtime failure, the verdict depends on whether the
observed failure matches. A general runtime failure cannot satisfy a runtime
expectation. Human `test` then prints `not ok NAME` and reports the expectation
mismatch instead of the process exit status. A matching failure still requires
any expected output to match. See [test case verdicts](test-json.md#cases) for
the JSON failure records and expectation rules.

Missing Java is a case error with `reason: "runner_error"`. Before any
selected case launches, `test` invokes
the selected `java -version` and requires major version 25 or newer. An older
runtime produces an owned runner error naming required major 25 and the
detected major; no `VelnEntry` process starts. There is no older-runtime
fallback. An unsuccessful probe or malformed or conflicting recognized version
banner is also a runner error. The probe ignores unrelated wrapper output when
determining the selected Java major.

JVM classfile generation can reject a suite program or an independently
lowered test that exceeds a classfile representation limit. Before it starts
workers, publishes cache state, or launches Java, the command attempts
generation for the reusable suite program or for every independently lowered
runnable test. If any generation attempt returns an error, the command stops
before an earlier runnable test can execute. It writes a
`veln: JVM backend could not generate ...` message to standard error and exits
with status 2. It does not produce case records; `--json` does not emit a test
JSON envelope for this command error.
An accepted module immutable string or finite initializer is not rejected only
because its complete representation exceeds one constant-pool string or one
method, or because its construction constants exceed one generated class
constant pool. The backend emits bounded pieces before workers start and
preserves the complete value even when several initializers share declaration
storage. The
[JVM classfile limits](execution.md#jvm-classfile-limits)
section defines the supported values and remaining classfile limits.

Workers capture output per case. The coordinator waits for all workers and
renders human status, JSON cases, diagnostics, events, summaries, failures, and
exit status in discovered-case order regardless of completion order.

When `VELN_TEST_TIMINGS` is present, the command emits diagnostic timing lines
to standard error after the report. Each line starts with
`veln: test timing:` and identifies a stage plus `duration_seconds` with nine
fractional digits. Selection-analysis stages use a `selection_` prefix, and
suite-analysis stages use a `suite_` prefix, so the two analysis passes remain
distinguishable. Timing diagnostics do not enter captured case events. With
`--json`, standard output remains the single test JSON envelope.

## Limits

Runtime expectations cover only contract, ensure, and result failures. They do
not match arbitrary panics, raw stderr, or process exit status. Output matching
does not satisfy a runtime expectation, and satisfying an expectation does not
satisfy an output fence.

Errors returned by classfile generation are command errors rather than case
failures. They do not start workers and cannot be matched by runtime
expectations. This gate does not cover JVM verification after launch.
Java versions older than 25 are runner errors and do not start a case JVM.

Timing stage durations are diagnostic measurements rather than stable
performance thresholds. Their values depend on the host and selected workload.

## References

Implementation: `crates/veln-cli/src/commands/test.rs` and its scheduler.
The machine-facing case fields are specified in [test-json.md](test-json.md).
The
[`callsite-generated-origin-runtime`](../../examples/specification/test/callsite-generated-origin-runtime/)
case checks the doctest coordinate mapping through `veln test --json` and the
JVM backend. The
[`module-value-imported-static-gate-json`](../../examples/specification/test/module-value-imported-static-gate-json/)
case checks package-distinct imported module-value diagnostics and confirms
that the static gate starts neither a worker nor the JVM backend.
Variant-refinement selection and recovery are checked by the
`examples/specification/test/adt-variant-refinement-command-selection/`,
`adt-variant-refinement-command-recovery-human/`, and
`adt-variant-refinement-command-recovery/` cases.
