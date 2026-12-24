---
role: specification
authority: normative
update-when: The `veln test --json` output schema, selection behavior, static gate behavior, case records, runtime failure details, expected-output details, stdio trace selection or event fields, or executable test JSON evidence changes.
specification-coverage: usage=#test-json; behavior=#selection; limits=#usage-and-limits
---

# Test JSON

This file specifies the implemented JSON output for `veln test --json` when
the invocation reaches test-report construction.

## Envelope

`veln test --json` emits schema version `veln-test-json/v0` with:

- `schema_version`: always `"veln-test-json/v0"`
- `command`
- `status`: `passed`, `failed`, `blocked`, or `error`
- `selection`
- `summary`
- `diagnostics`
- `suite_errors`
- `cases`

The `cases` array is ordered by discovered-case order for serial `--jobs 1`,
explicit bounded `--jobs <JOBS>`, and automatic job modes, regardless of worker
completion order. Summary counts and top-level status are computed from the
finished case and suite records.

## Selection

Selection fields are:

- `mode`: `discovered` or `explicit`
- `targets`
- `confidence`: `complete`, `partial`, or `unknown`
- `reason`: `pattern_discovery`, `user_selected`, or
  `source_to_test_convention`, `dependency_graph`, or
  `widened_dependency_graph`
- `notes`: optional human-readable selection notes

With no explicit targets, `veln test --json` discovers selected `.test.veln`
companion files, `*_test.veln` integration files, and any other discovered
source file that contains a top-level `test` declaration, including multiple
test-bearing files in one run. It reports `confidence: "complete"`. The
selected target list is sorted and includes each selected test-bearing file
path once.

With explicit targets, the command treats the caller's direct file or recursive
directory list as intentional selection and reports `reason: "user_selected"`
unless it adds tests by convention or dependency graph. If an explicit non-test
`.veln` file has a same-directory `.test.veln` or `*_test.veln` peer with the
same base name, each existing peer is added to the selected targets and the run
records a selection note. An explicitly selected companion or integration-test
file does not seed dependency-graph expansion as a production source.

For explicit non-test source targets with path-derived module identities,
`test` also uses source-level `use` declarations as a dependency graph. A
discovered test source whose transitive imports include the selected source is
included in the final selection. When the graph selects or confirms a test
source and all needed graph evidence is present, the run reports
`reason: "dependency_graph"` and `confidence: "complete"`. If graph evidence
is missing, such as an import with no discovered source module, the command
widens to all discovered tests, reports `reason: "widened_dependency_graph"`,
and reports `confidence: "unknown"`. The reported `targets` array is the final
selected test roots and is sorted after duplicate removal.

## Summary

Summary fields are:

- `total`
- `passed`
- `failed`
- `skipped`
- `todo`
- `blocked`
- `errors`

## Cases

Each case has:

- `id`, `name`, and `kind`: non-null strings identifying the generated case.
- `status`: `passed`, `failed`, `blocked`, or `error`.
- `source`: object with non-null `file`, `node_id`, and `span`; `span` has
  `start` and `end`, each containing `line`, `column`, and `offset`.
- `reason`: nullable string.
- `failure`: nullable failure object with `kind`, `message`, and `details`.
- `events`: an array of serialized stdio events, empty when none were captured.
- `diagnostics`: an array of diagnostic objects for the case.

Source `test` declarations use `case.kind: "test"` and a `source.node_id`
prefix of `test`. Ordinary functions use the `fn` prefix in other diagnostic
contexts but are not selected as test cases.

Executable doctests extracted from documentation comments use
`case.kind: "doctest"`. Their generated test names are `doctest_N` within one
command result. Their source file in diagnostics is a generated
`#doctest-N_test.veln` path derived from the documented source path.
The generated wrapper preserves origin mappings for doctest body boundaries
used by call-site-aware execution. The resulting `SourceLocation` mapping and
all-or-nothing fallback are specified by
[Call-site Declarations](call-site-declarations.md#declaration-behavior); the
generated diagnostic source path described here is unchanged.
If the documented source path cannot form a canonical virtual doctest path,
the run-level `diagnostics` array reports `module.invalid_source_path` against
that original source, and no doctest case for it appears in `cases`. Cases from
other selected sources are still discovered. The error then blocks every
discovered case with `reason: "static_gate"`.

JDK setup failures are reported on the affected case with
`status: "error"`, `reason: "runner_error"`, and
`failure.kind: "runtime"`. This includes a missing `java` before class loading
or case launch. When the selected `java` reports a major version below 25,
every runnable case that reaches runner preparation has this error shape. The
failure message names the required and detected major versions, and no case JVM
starts. A version probe that fails or has no single recognized Java major uses
the same error shape and also suppresses the case JVM.

Before report construction or Java launch, the command attempts JVM classfile
generation for the reusable suite program or for every independently lowered
runnable test. If generation returns an error, the command stops before any
runnable test executes or publishes cache state. It writes a
`veln: JVM backend could not generate ...` command error to standard error and
exits with status 2. The command emits no test JSON envelope or case record for
this failure.
An accepted module immutable string that needs more than 65,535 bytes in JVM
modified UTF-8 is not a generation failure for that reason alone. A selected
test that reads the complete value produces the normal passed case, summary,
and output events. The
[JVM classfile limits](execution.md#jvm-classfile-limits)
section defines the materialization and classfile-limit boundary.

An observed runtime failure record has `kind`, `message`, and `details`.
The case outcome depends on the expectations described below. For a violated
runtime contract, the record has `kind: "contract"`. Its `details` use
`kind: "contract"` and `phase: "runtime"` and include:

- `clause`: `require`, `ensure`, or `invariant`
- `predicate`: the failed clause text
- `function`: the checked function or test boundary
- `blame`: `caller` for `require`, `implementation` for `ensure`, and either
  value for `invariant` depending on entry or return failure
- `node_id`: the contract node identifier
- `span`: the source span for the failed clause

An `Int` division or remainder by zero in a runtime contract predicate
aborts predicate evaluation without a Boolean result. If that failure reaches
the test runner, the observed record describes a general runtime failure, not
a violated contract. The same record kind applies when ordinary `Int`
division or remainder receives zero at runtime, or when a shift receives a
count outside `0..63`, and that failure reaches the runner. If
[`task::join`](effects.md#concurrency-calls) returns
`Err(JoinError)` for a worker's division by zero, that failure does not by
itself fail the case.

For a general runtime failure, the runner records `kind: "runtime"`,
`details: {}`, and a message reporting the process exit status.
Unlike [`veln run --json`](run-json.md#runtime-failures), the test JSON boundary
does not project `runtime.division_by_zero`, `runtime.remainder_by_zero`, or
`runtime.invalid_shift_count` detail records. For an uncaught ordinary `Int`
division by zero, the JVM writes the human-readable located failure to stderr.
That diagnostic is included in the aggregate stderr event only if the stdio
trace is absent or empty. The example at
`examples/specification/test/integer-division-zero-json/case.toml` checks the
failure details and aggregate stderr without a stdio trace.

A [propagated HTTP/2 worker failure](http2.md#propagated-worker-failures)
that reaches the test runner as the primary failure is a general runtime
failure. The worker diagnostic and its cleanup notes are not separate fields
in the failure record. If the JVM prints them, they are part of the aggregate
stderr event when the stdio trace is absent or empty.

When a test or doctest returns `Err(value)`, the record has `kind: "result"`.
Its `details` use `kind: "result"` and `phase: "runtime"` and include `value`,
the formatted returned error value.
When the returned value is a source-visible `RuntimeDiagnostic(...)` payload,
the details keep that rendered value and project contained byte, value, and
protocol payload fields into the same structured diagnostic details used by
`run --json`. For an explicit schema validation error, the record's
`details.byte_diagnostic` uses the same
[byte diagnostic projection](run-json.md#byte-diagnostic-projection).

Without a runtime expectation, an observed runtime failure produces
`status: "failed"` and the observed record is the case's `failure`.
With a runtime expectation, successful execution or a different failure
produces `status: "failed"`, `reason: "expected_runtime_failure"`, and
`failure.kind: "runtime_expectation"`. The failure details use
`kind: "runtime_expectation"` and include:

- `expected`: the expected runtime failure metadata. Contract expectations
  include `kind`, `clause`, `predicate`, the metadata fence `span`, and any
  supplied `function` or `blame`. Ensure expectations include `kind`,
  `predicate`, the metadata fence `span`, and any supplied `function` or
  `blame`. Result expectations include `kind`, `value`, and the metadata fence
  `span`.
- `actual`: the observed runtime failure record, or `null` when execution
  succeeded

The runner checks expected output only after a runtime expectation matches,
or after successful execution when there is no runtime expectation. If the
output does not match, the case has `status: "failed"` and
`failure.kind: "output"`. If the output matches or there is no output
expectation, the case has `status: "passed"` and `failure: null`.

Static gates still block execution before runtime expectation matching. This
includes diagnostics and a checked-core readiness blocker that prevents typed
IR. The doctest case is then reported with `status: "blocked"` and
`reason: "static_gate"`. The implemented runtime expectation kinds are limited
to contract, ensure, and result failures. There is no test JSON expectation
record for arbitrary panics, raw stderr matching, or process exit status.

When selected analysis contains a module immutable value, the run-level
`diagnostics` array includes its initializer, annotation-visibility, imported
lookup, and package-wide dependency diagnostics. Imported lookup retains
package-aware declaration identity. A valid module-value declaration adds no
diagnostic and can execute in a selected test. The checked
[`module-value-runtime-execution`](../../examples/specification/test/module-value-runtime-execution/)
case records the successful worker and its output event. An actual semantic
error reports each selected case with `status: "blocked"` and
`reason: "static_gate"`; no worker starts and no case records a runtime event.

Doctest expected-output mismatches are reported as failed cases with
`reason: "expected_output"` and `failure.kind: "output"`. The failure details
use `kind: "output"` and include:

- `stream`: `stdout` or `stderr`
- `expected`: reconstructed expected stream text from the adjacent
  `veln-output` fence
- `actual`: reconstructed actual stream text from captured stdio events
- `first_difference`: the first mismatching logical line, with one-based
  `line`, `expected`, and `actual` fields
- `actual_events`: up to four captured stdio events for the mismatched stream
- `expected_span`: the expected-output fence span when available

Duplicate `veln-output` fences for the same doctest stream are reported as
static doc diagnostics before execution. The diagnostic id is
`doctest.duplicate_output`; its details include `kind: "doctest_metadata"` and
the duplicate `stream`.

Executable doctests that contain `?` may omit `error=<TypePath>` when the
doctest immediately documents a public function whose declared return type is
`Result<_, E>`. The generated doctest wrapper returns `Result<(), E>` and
appends the implicit success value before static gates run.

Doctest fences marked `veln ignore` are documentation-only examples. They do
not produce generated test sources, case records, expected-output attachments,
or static diagnostics from their body.

Doctest fences marked `veln fail` are negative static examples. Diagnostics
from the generated negative source satisfy the expectation and are removed from
the top-level diagnostics only when at least one matching diagnostic has
severity `error`. Hint-only diagnostics remain in the top-level diagnostics and
do not satisfy the expectation. If the generated source produces no error
diagnostic, the run reports `doctest.expected_failure_missing` as a static doc
diagnostic. Negative doctests do not produce case records or expected-output
attachments.

Executable doctest lines that start with `> ` are hidden setup lines. The
generated doctest includes each hidden setup line after removing the marker,
and diagnostics for that generated source use the normal doctest source path.
Lines that start with `#` remain visible source comments inside the generated
doctest source.

Unknown doctest metadata and invalid doctest metadata are also reported as
static doc diagnostics before execution. Unknown `veln` and `veln-output`
attributes use `doctest.unknown_metadata`; empty `error=`, empty or unsupported
runtime expectation metadata, missing runtime expectation details, missing
`stream`, duplicate `stream` attributes on one output fence, and unsupported
output streams use `doctest.invalid_metadata`.

### Stdio events

Each event has `kind: "stdio"`, a `stream` of `stdout` or `stderr`, and an
integer `sequence` within the case. The other fields depend on whether a
nonempty stdio trace is available:

| Field | Traced operation | Aggregate process stream |
| --- | --- | --- |
| `operation` | `print`, `println`, `eprint`, or `eprintln` | `print` for either stream |
| `text` | String passed to the stdio operation, without its logical terminator | Complete stream decoded as UTF-8, with invalid sequences replaced and line endings retained |
| `terminator` | `none` for `print` and `eprint`, or `newline` for `println` and `eprintln` | `none` |
| `node_id` | Source call identity, or case source identity if the trace omits it | Case source identity |
| `span` | Source call span, or case source span if the call span cannot be resolved | Case source span |

A nonempty stdio trace supplies the events. Process stdout and stderr are not
added to it. The `sequence` field records the observed operation order across
streams, including output produced by spawned tasks. If the trace is absent
or empty, each nonempty stream supplies one aggregate event. The stdout event
precedes the stderr event when both are present; this order does not describe
when the program wrote to the streams.

Output emitted while an ordered handler list unwinds remains in the case event
list in observed operation order. If cleanup fails after a successful body,
the observed failure record has `kind: "runtime"`. If a contract failure is
already primary, the observed record keeps `kind: "contract"` while the case
retains the cleanup events. The
[execution boundary](execution.md#runtime-readiness-and-host-boundaries)
defines cleanup ordering and failure precedence. The checked
[`multiple-handler-cleanup-failure-precedence`](../../examples/specification/test/multiple-handler-cleanup-failure-precedence/)
case exercises both outcomes through serial `veln test --json` execution.
When a spawned task is cancelled, output from its cleanup remains in the
spawning test's event list before output emitted after the parent joins that
task. The checked
[`multiple-handler-child-cancellation-restoration`](../../examples/specification/test/multiple-handler-child-cancellation-restoration/)
case checks that serial `veln test --json` preserves the event projection of
the same child-cancellation trace. The independent flat-list versus nested
handler equivalence check remains at the JVM execution boundary. The
[execution boundary](execution.md#runtime-readiness-and-host-boundaries)
defines the child-handler restoration and cancellation behavior.

## Static Gate

Parse and semantic error diagnostics in the selected test analysis set block
the suite before JVM classfile generation or Java launch. The top-level
status is `blocked`, and the run-level `diagnostics` array contains the
diagnostics. This includes errors for ordinary
[constant-zero `Int` divisors](types.md#constant-integer-divisors), which
produce no runtime case failure record. A diagnostic that satisfies a
[negative doctest](command-test.md#executable-doctests) does not block the
suite. Hints alone do not block the suite.
Source identifier casing diagnostics outside the selected test analysis set
are not reported by that invocation and do not block the selected suite.
Source-path-derived module identity casing follows the same gate; a blocking
gate does not launch Java.

Each discovered selected case has `status: "blocked"`,
`reason: "static_gate"`, and no events when the static diagnostic gate fails.
The diagnostic object preserves the id, details, primary span, and related
notes rendered by human output. A variant-refinement error still blocks the
suite when recovery retains the referenced type or constructor identity.
The case in `examples/specification/test/static-gate-blocked-json/` checks the
blocked-case envelope. The
[check diagnostic contract](diagnostics-json.md#diagnostic-families) defines
the zero-divisor diagnostic objects used by this gate.

A parse- and semantic-clean selected case is also blocked before Java execution
when checked-core lowering cannot produce typed IR. Reachable `begin` and
`defer` forms produce typed IR and execute; their cleanup behavior is specified
by the [execution boundary](execution.md#runtime-readiness-and-host-boundaries).

An invalid source identifier casing recovery record in an exact `.test.veln`
companion or its target does not resolve a cross-boundary use. The selected
invalid declaration still reports `name.invalid_case`, and the cross-boundary
use reports the ordinary unresolved-name diagnostic.

If a parse error prevents a test declaration from being parsed, no case is
invented for that broken declaration. Parse-clean selected cases from other
files may still be discovered before the static gate blocks execution.

When other semantic errors block execution, every discovered selected
case is also reported with `status: "blocked"` and `reason: "static_gate"`,
including cases from other selected test files.

## References

The command implementation and scheduler are in
`crates/veln-cli/src/commands/test.rs` and
`crates/veln-cli/src/commands/test_scheduler.rs`. CLI assertions under
`crates/veln-cli/tests/check_json/test_command.rs` verify the serialized
contract. The
[`callsite-generated-origin-runtime`](../../examples/specification/test/callsite-generated-origin-runtime/)
executable specification case verifies doctest origin mapping through this JSON
command boundary. The
[`module-value-imported-static-gate-json`](../../examples/specification/test/module-value-imported-static-gate-json/)
case verifies package-aware imported value typing, annotation-visibility
failures, blocked case records, empty event lists, and the absence of Java
startup. The
[`java-modern-underscore-rejected-json`](../../examples/specification/test/java-modern-underscore-rejected-json/)
case checks the runner-error case record and absence of entry launch when the
selected runtime reports `25_0`.
The
[`multiple-handler-context-failure-restoration`](../../examples/specification/test/multiple-handler-context-failure-restoration/)
case checks failed contract case records and captured event order while flat
and nested handler contexts unwind.

## Usage and limits

Read `selection` before `cases`: explicit targets may add companions or
dependency-selected tests. Incomplete graph evidence widens selection with
`confidence: "unknown"`. Static failures block execution. Runtime expectations
apply only to doctests. Matching a runtime expectation does not satisfy an
output expectation. An error returned by classfile generation is outside this
envelope because report construction has not completed.

When `VELN_TEST_TIMINGS` is present, timing diagnostics are written to standard
error after the report. They are not fields in the JSON envelope or case event
records, and standard output remains one JSON envelope.
