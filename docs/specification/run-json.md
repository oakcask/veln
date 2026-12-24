---
role: specification
authority: normative
update-when: The `veln run --json` envelope, runtime failure projection, output capture, or checked run JSON contract changes.
specification-coverage: usage=#usage; behavior=#returned-result-values; limits=#output-and-limits
---

# Run JSON

`veln run --json` selects and executes one entry. When the invocation reaches
run-report construction, it emits one run JSON document. An analysis failure
instead emits the shared diagnostic envelope. A command error reported before
either envelope emits no JSON. This includes errors returned by JVM classfile
generation.

## Usage

Run a project entry with `veln run --json ENTRY [PATH ...] [-- ARG ...]` (or the
command's normal entry-selection options). Parse the single JSON document from
stdout after a run report or shared diagnostic envelope is produced. For a
command error reported before envelope construction, the CLI writes the
diagnostic to standard error and leaves standard output empty. `ENTRY` is
required; `PATH` supplies optional source inputs and arguments after `--` are
passed to the entry.
For example, a successful result begins:

```json
{"schema_version":"veln-run-json/v0","command":"run","status":"passed","exit_code":0,"stdout":"","stderr":"","error":null}
```

The example shows the required envelope fields; output strings and error
details depend on the selected entry.

## Envelope

A completed run uses schema version `veln-run-json/v0` and these fields:

| Field | Values and meaning |
| --- | --- |
| `command` | Always `"run"`. |
| `status` | `"passed"`, `"failed"`, or `"error"`. |
| `exit_code` | Numeric Java process exit status, or `1` if the process has no numeric exit status or the report represents a tool error. |
| `stdout` | Captured program standard output. |
| `stderr` | Captured program standard error. |
| `error` | `null` for a passed run; a structured error otherwise. |

When the CLI emits a run envelope, it exits with status 0 for a passed run
and status 1 otherwise, independent of the numeric status in the envelope.
A normal runtime failure preserves the program output captured
before and during the failure. When a structured runtime failure record exists,
its message is primary instead of application text written to stderr. When no
structured failure record is selected, the fallback uses a runtime message from
the execution trace if available. Otherwise, it uses the first nonempty captured
stderr line, or the process exit status if no such line exists. A transport
failure replaces the captured stderr with its stable transport message followed
by a newline; raw Java stderr is discarded.

A tool failure represented after run-report preparation has
`error.kind: "runner"`, `details.phase: "tool"`, empty `stdout` and `stderr`,
and does not claim that the program reached the backend. A selected Java with
a major version below 25 uses this tool-failure shape. Its message names the
required and detected major versions, and the command does not launch
`VelnEntry`. A version probe that fails or has no single recognized Java major
uses the same shape and also suppresses launch. If JVM classfile generation
returns an error, the command stops before report preparation. Even with
`--json`, it writes `veln: JVM backend could not generate the program: REASON`
to standard error, exits with status 2, and emits no run JSON envelope.
An accepted module immutable string that needs more than 65,535 bytes in JVM
modified UTF-8 is not a generation failure for that reason alone. A successful
entry that reads the complete value produces the normal passed envelope and
captured output. The
[JVM classfile limits](execution.md#jvm-classfile-limits)
section defines the materialization and classfile-limit boundary.
A nonzero Java exit without a more specific failure record has
`error.kind: "runtime"` and `details.phase: "runtime"`. The runtime
fallback can add `runtime.invalid_shift_count` details when the primary
message matches the invalid-shift message format.

Every structured `error` includes a `related` array. A zero-divisor remainder
failure and a located division or shift failure include an `operation` note
with the complete operator-expression span.
Each recorded cleanup failure contributes one object with
`kind: "cleanup_failure"` and its runtime `message`. The array uses the
[cleanup diagnostic order](execution.md#runtime-readiness-and-host-boundaries):
entries for nested failures follow their parent failure in a flat sequence.
If a failure has already appeared, its message is not repeated, but any new
nested failures still appear at that point in the sequence. If the entry
returns an `Err(JoinError)` that carries cleanup failures, the report keeps
`error.kind: "result"` and lists those failures in `related`. Suppressed
cleanup failures printed only by the JVM
stay in captured `stderr`; they do not add objects to `related`. The array is
empty when the failure contributes no related note.

## Static diagnostic gate

An error diagnostic that fails one of the
[analysis and execution gates](command-run.md#analysis-and-execution-gates)
stops the run before artifact
generation or Java launch. The command emits the
[shared diagnostic envelope](diagnostics-json.md#envelope-and-common-fields)
on stdout with `schema_version: 1` and `status: "error"`. This envelope has
no captured program `stdout` or `stderr` fields. Any CLI diagnostic rendering
on stderr is separate from the JSON contract.

Variant-refinement diagnostics use this gate even when recovery retains the
referenced type or constructor identity. The shared envelope preserves the
same diagnostic id, details, primary span, and related notes as human output,
and the rejected run creates no backend artifact or Java process.

An ordinary [constant-zero `Int` divisor](types.md#constant-integer-divisors)
in a reachable declaration also uses the static diagnostic envelope, not a
runtime failure record. The
[run reachability rule](command-run.md#analysis-and-execution-gates) excludes
this error when it is confined to an unreachable function. The checked examples
in `examples/specification/run/integer-division-static-zero-json/` and
`examples/specification/run/integer-remainder-static-zero-json/` verify static
rejection when the divisor is in the selected entry, with no Java launcher
available.

A named-generic argument or function input, variadic-element, result, or
effect-set mismatch also uses the shared diagnostic envelope. The command
retains every applicable mismatch from the whole-project
analysis and does not add run-report `stdout` or `stderr` fields. This gate
applies before entry selection, including when the declaration that contains
the mismatch is unreachable from the selected entry.

The same envelope reports the remaining call-site execution gates. A
call-site-aware entry and a runtime contract on an ordinary function that calls
a call-site-aware function fail before backend launch. Direct and indirect
calls, including runtime-backed callback consumers, are executable. Direct
built-in references and call-site-aware direct calls in runtime contracts on
call-site-aware functions are also executable. An ordinary function's runtime
contract deliberately does not construct hidden call-site context. The gate
diagnostic identifiers and stable details are specified by
[Check JSON And Diagnostics](diagnostics-json.md#diagnostic-families).

Checked-core readiness can stop a run without an error diagnostic if typed
IR is unavailable. Stdout still contains the shared diagnostic envelope, with
`status: "partial"` if there is a hole diagnostic and `status: "ok"` otherwise.
This status describes the diagnostics, not execution readiness. The command
reports on stderr that the checked program is not executable, exits with
status 1, and emits no run envelope. Reachable `begin` and `defer` forms are
executable and do not create such a blocker. Their runtime behavior is
specified by the [execution boundary](execution.md#runtime-readiness-and-host-boundaries).

After the [whole-project source and variance gates](command-run.md#analysis-and-execution-gates),
the remaining semantic and lowering gates examine the selected entry closure.
It includes reachable declarations, aliases, type and constructor paths,
handler bindings and clauses, written imports, source-path-derived module
identities, and loaded direct dependencies. An invalid path or declaration outside that closure, an
unused import path, an unselected source path, or an unloaded manifest
dependency does not block an otherwise valid selected entry. Recovery
ambiguity remains a diagnostic error and is not converted into a recovered
name.

## Runtime failures

A `net::system()` scope that cannot confirm closure of all retained resources
produces a generic runtime failure when the body otherwise completes or returns
an `Err` for propagation. Its `error.kind` is `"runtime"`, its only
cleanup-specific detail is `phase: "runtime"`, and its message is
`network system cleanup could not confirm closure of N resource(s) with M producer(s) still active`,
where `N` and `M` are the retained-resource and active-producer counts after
the bounded cleanup attempts. It does not project the operation, resource id,
lifecycle phase, or commit facts from an individual close attempt. If another
failure is already primary, it remains primary. The cleanup failure appears
in `related` when the JVM renders a Veln diagnostic. If the JVM instead prints
a host stack trace, the suppressed failure stays in captured `stderr`.

When a worker failure propagates through an [HTTP/2 service join](http2.md#connection-drivers-and-services)
and reaches the entry boundary, it remains the primary runtime failure, with
its available locations. `error.related` preserves the worker's existing
cleanup failures before the service's `cleanup_failure` entries, in
close-attempt order. A join of the same worker outside that service does
not report that service's close failures. If an enclosing `defer` rejoins the
worker during the service's unwind, `error.related` does not repeat the worker's
message or its existing notes. The same rule applies to a rejoin during a
close's nested unwind, including a rethrow of a failure the worker already
reported as a related note. A subsequent owner-scope cleanup
failure is reported separately under the rule above.

A contract failure has `error.kind: "contract"` and details:

| Field | Values |
| --- | --- |
| `kind` | `"contract"`. |
| `phase` | `"runtime"`. |
| `clause` | `"require"`, `"ensure"`, or `"invariant"`. |
| `predicate` | Text of the failed clause. |
| `function` | Checked function boundary. |
| `blame` | `"caller"` for `require`, `"implementation"` for `ensure`; entry or return ownership for `invariant`. |
| `node_id` | Contract node identifier. |
| `span` | Source span of the failed clause. |

A host transport failure has `error.kind: "runtime"`,
`details.id: "runtime.transport_failure"`, and these observed facts:

- `operation`, `category`, and `lifecycle_phase`;
- optional `local_endpoint`, `peer_endpoint`, `listener_id`, and
  `stream_id`;
- optional `input_committed`, `output_committed`, and
  `ownership_committed`;
- optional `platform_cause`.

Unknown facts are omitted. The primary error message contains the failed
operation and category. The direct JVM transport boundary produces these
categories:

| Condition | `category` |
| --- | --- |
| Host name lookup fails | `name_not_found` |
| A host-local address cannot be bound because it is in use | `address_in_use` |
| A connection attempt is refused | `connection_refused` |
| A connected socket is reset | `connection_reset` |
| A socket operation times out | `timed_out` |
| A channel is closed or a socket reports closure or shutdown | `closed` |
| Host access is denied | `permission_denied` |
| Endpoint text is invalid | `invalid_endpoint` |
| A bind address is not assigned to the host | `io_failure` |
| Injected transport input is malformed | `invalid_input` |
| Recording an injected network event fails | `event_record_failed` |
| A transport reports clean end where the operation requires data | `end_of_stream` |
| A host operation is interrupted | `interrupted` |
| Another I/O failure has no more specific classification | `io_failure` |

An injected host handler can supply another category, and the runtime preserves
that value rather than remapping it. The category is stable as part of the
individual failure record; the category set is therefore not closed. The
[`net::system()` translation table](standard-library-networking.md#host-failure-translation)
defines how its typed handler converts host categories to `NetErrorKind`.

A failed external `listen` or `connect` converted by `net::system()` retains
this transport record with its typed `NetError`. If `?` propagates that error
to the selected entry result, the report still uses `error.kind: "runtime"`
and `details.id: "runtime.transport_failure"`; it does not replace the record
with an `error.kind: "result"` projection. The record reports false input,
output, and ownership commit facts and includes the platform cause when the
host supplies one. Other raw host failures converted to `NetError` do not
acquire those `listen` or `connect` commit facts.

An invalid dynamic shift count uses
`details.id: "runtime.invalid_shift_count"` with `operator`,
`actual_count`, `minimum_count`, and `maximum_count` but no operand or
operation spans. This also applies when a schema field or schema-level
predicate evaluates an invalid dynamic shift. If constant folding reduces a
closed count expression in an ordinary body to an out-of-range value but
leaves the failing shift executable, the report also includes `count_span`
for the original count expression and `operation_span` for the complete
shift. The first related object has `kind: "operation"` and the same
operation span. Captured output includes output from registered cleanup. The
checked [`schema-runtime-refinement-predicate-invalid-shift-json`](../../examples/specification/run/schema-runtime-refinement-predicate-invalid-shift-json/)
case covers that boundary. The checked
[`literal-constant-folding-shift-failure-json`](../../examples/specification/run/literal-constant-folding-shift-failure-json/)
case covers the located folded-count projection.

If ordinary `Int` division by zero is the uncaught primary failure, the run
report has `status: "failed"` and `exit_code: 1`. `error.kind` is `"runtime"`
and the details use
`phase: "runtime"`, `id: "runtime.division_by_zero"`, `operator: "/"`,
and numeric `divisor: 0`. A binding read or call can supply zero at runtime;
[constant-zero divisors](types.md#constant-integer-divisors) fail source
checking. `divisor_span` identifies the divisor expression, and
`operation_span` identifies the complete division. The primary message is `division divisor is zero`.
The first related object has `kind: "operation"` and the same span as
`operation_span`. Captured output retains output from before the failure,
followed by output from registered cleanup. Statements after the failed division
on that path do not run. The envelope's `stderr` string also contains the
human-readable located diagnostic and operation note. The command does not
forward those lines to its own stderr in JSON mode. The checked
[`binding-sourced case`](../../examples/specification/run/integer-division-zero-json/)
passes zero as the second of two divisor arguments. The reported ranges
identify the second division on the line, after the first succeeds. The
JVM regression in `crates/veln-backend-jvm/src/tests/residual_division.rs`
checks the same trace fields for an immediate zero in residual typed IR.
The CLI regression in
`crates/veln-cli/src/commands/run_report/tests/operator_divisors.rs` checks
the corresponding report.

A zero divisor in an `Int` division written directly in a
[runtime-required contract predicate](contracts.md#runtime-obligations) causes
an arithmetic failure, not a failed contract check. The division itself emits
neither a structured division diagnostic nor a contract failure record. If it
is the uncaught primary failure and no structured failure record is selected,
`error.kind` is `"runtime"` and `error.details` follows the [runtime
fallback](#envelope). Division in an ordinary function body still uses the
located rule when the predicate calls that function. If
[`task::join`](effects.md#concurrency-calls) returns `Err(JoinError)` for the
arithmetic failure and the caller completes normally, the report has no
arithmetic error.

If integer remainder by zero is the uncaught primary failure, the run report
has `status: "failed"`, `exit_code: 1`, and `error.kind: "runtime"`. Its details
use `phase: "runtime"`, `id: "runtime.remainder_by_zero"`, `operator: "%"`, and
numeric `divisor: 0`. `divisor_span` identifies the divisor expression and
`operation_span` identifies the complete remainder. The primary message is
`remainder divisor is zero`. The first related object has `kind: "operation"`
and the same span as `operation_span`. Earlier output and output from
registered cleanup remain in `stdout`. The envelope's `stderr` string contains
the located diagnostic and operation note; the command does not forward those
lines to its own stderr in JSON mode. A zero divisor of `%` inside a runtime
contract predicate uses the same runtime failure record instead of a contract
failure record. The checked
[`binding-sourced remainder case`](../../examples/specification/run/integer-remainder-zero-json/)
checks the exact spans, prior output, and cleanup.

## Returned result values

An entry returning `Err(value)` has `error.kind: "result"` and details
`kind: "result"`, `phase: "runtime"`, and the rendered returned value in
`value`. The rendered value is retained even when typed details are projected
from it. A carried failed external `listen` or `connect` record instead uses
the runtime transport projection described above. A plain value without a
recognized diagnostic form does not acquire typed fields.

A generated binary-schema decoder that encounters integer division by zero in
a predicate returns a plain `Err`. If the entry returns that error, the run
report uses `error.kind: "result"` and renders `schema predicate division by
zero` in `details.value`. It does not project a generic runtime failure or a
host arithmetic exception. The checked
[`binary-schema-predicate-division-by-zero-json`](../../examples/specification/run/binary-schema-predicate-division-by-zero-json/)
case fixes this boundary.

### Compact hexadecimal details

A compact hexadecimal input failure may add `fixture_hex`:

| Field | Meaning |
| --- | --- |
| `kind` | `"fixture_hex"`. |
| `id` | `"fixture.hex.invalid_character"` or `"fixture.hex.odd_length"`. |
| `fixture_text_span` | Start and end offsets in the input text. |
| `byte_offset` | Decoded `ByteOffset` kind and value. |
| `nibble_position` | `"high"` or `"low"`. |
| `nearby_context` | Bounded text surrounding the failure. |

Valid bytes that are too short for a closed-input read remain ordinary
truncation and do not receive `fixture_hex`.

### Byte diagnostic projection

A source-visible `RuntimeDiagnostic(..., ByteDiagnostic(...))`
projects `details.byte_diagnostic` while preserving `details.value`. Its
common fields are:

- `kind: "byte_diagnostic"`, `id`, and `message`;
- `byte_offset`, `field_path`, and optional `field_path_display`; field-path
  segments carry `kind` and `name`, with `index` segments for repeated binary
  fields;
- one typed fact: count/readiness, range, fixed value, or `reason`;
- optional bounded `byte_preview`.

Count facts use `expected_count`, `available_count`, and `readiness`.
Range facts use `requested_count` and `available_count`. Fixed-value facts
use `expected_value` and `actual_value`. Helper context may add
`local_byte_offset`, `expected_count`, `available_count`, and
`byte_preview`. The preview has `encoding: "hex"`, lowercase `data`,
`preview_byte_count`, `total_byte_count`, and `truncated`.

A closed binary dispatch failure uses `id: "schema.dispatch_unknown_tag"`,
the dispatch `tag_field`, `decoded_tag_value`, `expected_tags`, the
decoded byte offset and field path, and the same preview object.

Generated binary schema byte diagnostics use these additional ids:

| ID | Additional fields |
| --- | --- |
| `schema.fixed_field_mismatch` | `expected_value`, `actual_value`. |
| `schema.truncated_field` | `expected_count`, `available_count`, `readiness: "need_bytes"`; repeated fields add an index segment to `field_path`. |
| `schema.length_out_of_bounds` | `expected_count`, `available_count`, `readiness: "need_bytes"`. |
| `schema.length_multiple_mismatch` | `observed_count`, `required_multiple`, `multiple_operand`. |
| `schema.length_division_by_zero` | `length_expression`, `operator`, `divisor_operand`. |
| `schema.integer_out_of_range` | `byte_width`, `min_value`, `max_value`, and `actual_value` or `actual_value_text`. |
| `schema.reserved_bits_mismatch` | `bit_width`, `expected_value`, `actual_value`. |
| `schema.validation_failed` | Predicate owner offset, `predicate`, `decoded_values`; length diagnostics may also expose `length`, `padding_length`. |

These ids use schema-local field-path segments and the common bounded preview
where bytes were inspected. A field-local validation offset identifies the
owning field; a schema-level validation offset follows the decoded body.

Format-neutral runtime refinement validation reports these result failures in
`details.byte_diagnostic`, although validation performs no byte input:

| ID | Additional fields |
| --- | --- |
| `schema.variant_refinement_mismatch` | The exact supplied `byte_offset`, a `field_path` starting at the terminal schema declaration, passing through containing composed-schema or anonymous-record fields, source-ADT constructor and named or positional payload segments, decimal list or vector indices, and dictionary keys before the rejected field, plus `reason` naming the actual and admitted variants. |
| `schema.validation_offset_invalid` | The exact negative supplied `byte_offset`, the terminal schema declaration root in `field_path`, and `reason` naming the rejected offset. |

Explicit validation retains the supplied offset. Its `field_path` starts with
a segment of `kind: "schema"` whose `name` is the terminal schema declaration,
not the public alias used to reach it. All subsequent segments have
`kind: "field"`, including source-ADT constructors and payloads. Positional
payload names are zero-based decimal indices. Direct and mutual recursion
appends path segments for every visited value occurrence, including repeated
uses of the same validation shape. The checked
[`schema-runtime-recursive-source-adt-validation`](../../examples/specification/run/schema-runtime-recursive-source-adt-validation/)
case fixes the resulting deep recursive path.
Container indices and dictionary keys also use `field` segments whose `name`
is the decimal index or decoded key. The
optional `field_path_display` retains the JSON Pointer spelling, where `~` is
escaped as `~0` and `/` as `~1`.

If an entry returns a predicate failure from explicit `validate`, its
`WithReason` result projects `schema.validation_failed` with the supplied
`byte_offset`, the path to the predicate's owning field or schema occurrence
in `field_path`, and a `reason` that distinguishes a false predicate from an
evaluation failure such as integer division by zero. This projection has no
`decoded_values` or `byte_preview`: explicit validation inspects a value, not
input bytes. See [Schema execution](execution.md#schema-execution) for path
construction, predicate ordering, and which failures return a validation result.

### Value diagnostic projection

A source-visible `ValueDiagnostic` projects `details.value_diagnostic`.
Generated encode failures retain the rendered value and expose schema-local
`field_path`, `field_path_display`, and `reason`. Schema validation and
checked `byte_write_*` conversion failures use the same value projection.
Generated value diagnostics use `schema.encode_value_unrepresentable`,
`schema.dispatch_unknown_tag`, `schema.dispatch_length_mismatch`,
`schema.dispatch_mismatch`, or `schema.validation_failed`. Length mismatches
may add `expected_count`, `actual_count`, `length_expression`, `byte_offset`,
and `byte_preview`; validation failures may add `predicate`, `field_value`,
and `supplied_values`. Hand-written codec values may use the corresponding
`codec.encode_value_unrepresentable`, `codec.dispatch_unknown_tag`,
`codec.dispatch_length_mismatch`, and `codec.dispatch_mismatch`. A byte
write value diagnostic uses `helper_name`, `supplied_value`, `min_value`,
`max_value`, `width`, and `byte_order` (`"big_endian"` or `"little_endian"`).
Encode step values that represent successful or partial encoding do not produce
an error projection.

## Codec diagnostics

Codec diagnostics use `details.byte_diagnostic` and preserve the common byte
fields above. The reason parser adds fields only when the source-visible reason
has the matching valid form; plain or malformed reason text remains only in
`reason`.

The supported reason forms are exact key/value text with semicolon separators:

| ID | Parsed reason keys |
| --- | --- |
| `codec.checksum_mismatch` | `expected_checksum=<value>; actual_checksum=<value>; reason=<text>` |
| `codec.length_mismatch` | `expected_length=<n>; actual_length=<n>; reason=<text>` |
| `codec.payload_length_mismatch` | `expected_payload_length=<n>; actual_payload_length=<n>; reason=<text>` |
| `codec.padding_mismatch` | `expected_padding_length=<n>; actual_padding_length=<n>; reason=<text>` |
| `codec.integer_out_of_range` | `byte_width=<n>; min_value=<n>; max_value=<n>; actual_value=<n>; reason=<text>` |
| `codec.sequence_mismatch` | `expected_sequence=<value>; actual_sequence=<value>; reason=<text>` |
| `codec.version_mismatch` | `expected_version=<value>; actual_version=<value>; reason=<text>` |
| `codec.tag_mismatch` | `expected_tag=<value>; actual_tag=<value>; reason=<text>` |
| `codec.magic_mismatch` | `expected_magic=<value>; actual_magic=<value>; reason=<text>` |
| `codec.unsupported_feature` | `feature=<value>; reason=<text>` |
| `codec.trailing_input` | `consumed_count=<n>; available_count=<n>; remaining_count=<n>; reason=<text>` |
| `codec.consumed_count_invalid` | `available_count=<n>; actual_consumed_count=<n>; reason=<text>` |

Numeric forms are projected only when their values are valid and consistent;
otherwise the original `reason` is retained without inferred fields.

| ID | Conditional fields |
| --- | --- |
| `codec.packet_kind_invalid` | Registered helper context only. |
| `codec.checksum_mismatch` | `expected_checksum`, `actual_checksum`. |
| `codec.length_mismatch` | `expected_length`, `actual_length`. |
| `codec.payload_length_mismatch` | `expected_payload_length`, `actual_payload_length`. |
| `codec.padding_mismatch` | `expected_padding_length`, `actual_padding_length`. |
| `codec.integer_out_of_range` | `byte_width`, `min_value`, `max_value`, `actual_value`. |
| `codec.sequence_mismatch` | `expected_sequence`, `actual_sequence`. |
| `codec.version_mismatch` | `expected_version`, `actual_version`. |
| `codec.tag_mismatch` | `expected_tag`, `actual_tag`. |
| `codec.magic_mismatch` | `expected_magic`, `actual_magic`. |
| `codec.unsupported_feature` | `unsupported_feature`. |
| `codec.trailing_input` | `consumed_count`, `available_count`, `remaining_count` only when nonnegative and consistent. |
| `codec.consumed_count_invalid` | `available_count`, `actual_consumed_count`. |
| `codec.incomplete_input` | `readiness: "need_bytes"`; `needed_count` for `NeedBytes`, omitted for `NeedEnd`. |
| `codec.byte_range_out_of_bounds` | Source range and availability facts. |
| `codec.invalid_input` | Source reason and registered helper context. |

The same projection applies to direct result values and invalid decode-step
values. A decoded value with no error does not populate `error`.

## HTTP/2 and HPACK diagnostics

HTTP/2 protocol errors are ordinary source-level values until an explicit
projection reports them. A projected value retains the rendered
`RuntimeDiagnostic(...)` in `details.value` and exposes the same inner
fields in `details.protocol_diagnostic`. The common fields are wire
`byte_offset.value` when available, frame and stream identity when known,
including `frame_kind`, `stream_id`, and `stream_ref` when supplied,
`active_state`, `rule_provenance`, and a bounded `byte_preview` when bytes
were inspected.

| ID | Variant fields |
| --- | --- |
| `http2.protocol.partial_preface` | `pending_count`, `expected_count`. |
| `http2.protocol.invalid_preface` | `expected_byte`, `actual_byte`, `matched_prefix_count`, `expected_count`. |
| `http2.protocol.closed_with_pending` | `pending_count`, `input_event`, `active_continuation`, `expected_stream_id`, `started_frame_kind`, `started_byte_offset`, `accumulated_header_block_bytes`. |
| `http2.protocol.continuation_expected` | `actual_frame_kind`, `actual_stream_id`, `expected_stream_id`, `started_frame_kind`, `started_byte_offset`, `active_continuation`, `accumulated_header_block_bytes`. |
| `http2.peer_limit.frame_size_exceeded` | `observed_payload_length`, `allowed_max_frame_size`, `receive_limit_provenance`. |
| `http2.peer_limit.settings_value_out_of_range` | `setting_identifier`, `setting_name`, `observed_value`, `accepted_min_value`, `accepted_max_value`, `peer_limit_provenance`. |
| `http2.peer_limit.flow_control_window_exceeded` | `observed_payload_length`, `allowed_window_credit`. |
| `http2.protocol.invalid_window_update_increment` | `observed_window_increment`, `accepted_min_window_increment`, `accepted_max_window_increment`. |
| `http2.protocol.invalid_data_padding` | `pad_length`, `remaining_payload_length`. |
| `http2.protocol.content_length_mismatch` | `expected_content_length`, `observed_body_length`. |
| `http2.peer_limit.concurrent_streams_exceeded` | `current_open_peer_created_stream_count`, `attempted_concurrent_stream_count`, `allowed_concurrent_stream_count`, `endpoint_role`, `receive_limit_provenance`. |
| `http2.peer_limit.header_list_size_exceeded` | `observed_header_list_size`, `allowed_header_list_size`, `receive_limit_provenance`. |
| `http2.peer_limit.header_table_size_exceeded` | `observed_header_table_size`, `allowed_header_table_size`, `receive_limit_provenance`. |
| `http2.protocol.invalid_request_header_list` | `failed_header_fact`, `header_name`, `decoded_header_names`. |
| `http2.protocol.invalid_response_header_list` | `failed_header_fact`, `header_name`, `decoded_header_names`. |
| `http2.protocol.invalid_frame_kind` | `actual_frame_kind`, `expected_frame_kind`. |
| `http2.protocol.invalid_stream_id` | `frame_kind`, `required_stream_id_domain`, `endpoint_role`. |
| `http2.protocol.peer_stream_id_not_increasing` | `previous_peer_stream_id`, `endpoint_role`. |
| `http2.protocol.initial_peer_settings_required` | `actual_frame_kind`, `actual_flags`, `endpoint_role`. |
| `http2.protocol.unexpected_settings_ack` | Settings acknowledgement state. |
| `http2.protocol.invalid_payload_length` | `frame_kind`, `observed_payload_length`, `expected_payload_length`. |
| `http2.protocol.invalid_priority_dependency` | `frame_kind`, `dependency_stream_id`. |
| `http2.protocol.stream_after_goaway` | `last_stream_id`, `shutdown_state`, `endpoint_role`. |
| `http2.protocol.settings_not_allowed_for_endpoint` | `setting_identifier`, `setting_name`, `endpoint_role`, `frame_kind`. |

HPACK diagnostics use these ids and fields in addition to the common protocol
projection. The shared HPACK fields are `byte_offset`,
`observed_header_block_size`, `observed_first_byte`, `expected_fixture`,
`codec_module`, and the bounded `byte_preview`.

| HPACK id | Additional fields |
| --- | --- |
| `hpack.fixture.unsupported_header_block` | Shared HPACK fields. |
| `hpack.fixture.unsupported_static_index` | Shared HPACK fields. |
| `hpack.static.unsupported_index` | Shared HPACK fields. |
| `hpack.fixture.malformed_string_length` | Shared HPACK fields. |
| `hpack.fixture.malformed_raw_string_value` | Shared HPACK fields. |
| `hpack.fixture.malformed_huffman_padding` | Shared HPACK fields. |
| `hpack.fixture.huffman_eos_symbol` | Shared HPACK fields. |
| `hpack.fixture.huffman_non_visible_value` | Shared HPACK fields. |
| `hpack.fixture.table_size_update_malformed` | Shared HPACK fields. |
| `hpack.fixture.dynamic_index_out_of_range` | `requested_dynamic_index`, `dynamic_table_entry_count`, plus shared fields. |
| `hpack.fixture.dynamic_name_continuation_missing` | `requested_dynamic_index`, `dynamic_table_entry_count`, plus shared fields. |
| `hpack.fixture.dynamic_name_continuation_malformed` | `requested_dynamic_index`, `dynamic_table_entry_count`, plus shared fields. |
| `hpack.fixture.dynamic_name_continuation_out_of_range` | `requested_dynamic_index`, `dynamic_table_entry_count`, plus shared fields. |
| `hpack.fixture.table_size_update_not_at_start` | `observed_header_table_size`, `frame_kind`, `stream_id`, `stream_ref`, `active_state`, plus shared fields. |
| `hpack.fixture.table_size_update_trailing_bytes` | `observed_header_table_size`, `frame_kind`, `stream_id`, `stream_ref`, `active_state`, plus shared fields. |

For header-list diagnostics, `decoded_header_names` is the decoded-name list
and `byte_preview` covers the inspected header block. Receive-limit
provenance refers to the active local receive policy. Peer-advertised SETTINGS
values remain outbound state and are not substituted for local receive limits.
Unknown SETTINGS identifiers do not update peer state. Known duplicate
SETTINGS values are processed in wire order; invalid later updates leave the
previous peer state unchanged.

Accepted outbound send intents and adapter summaries remain ordinary program
output. They do not populate `error` or `details.protocol_diagnostic`.
A protocol value returned without an explicit projection remains an ordinary
result failure.

## Output and limits

The report captures user-program output as strings available at the time of
failure. Transport failures use the replacement stderr rule above. It does not
retry failed host operations, infer unknown ownership or commit facts, or add
typed fields to unrecognized returned values.

## References

The report implementation is `crates/veln-cli/src/commands/run_report.rs`;
entry selection and execution are implemented in
`crates/veln-cli/src/commands/run.rs`. The CLI JSON assertions under
`crates/veln-cli/tests/check_json/run.rs` are the executable verification
route for the envelope and projections. The
[`java-25-execution-baseline`](../../examples/specification/run/java-25-execution-baseline/)
case checks the passed envelope when a real Java 25-or-newer runtime loads and
executes a generated classfile. The
[`java-modern-underscore-rejected-json`](../../examples/specification/run/java-modern-underscore-rejected-json/)
case checks the runner-error envelope and absence of entry launch when the
selected runtime reports `25_0`. Backend tests check the generated classfile's
Java 25 major version separately.

The HTTP/2 server unwind fixture in
`examples/specification/run/http2-service-abrupt-join-cleanup-json/case.toml`
logs both service close attempts in captured `stdout`. It checks the primary
remainder failure and its human-readable location in captured `stderr`, and
that only the abrupt listener-close failure adds a related cleanup entry. The
[`same-failure`](../../examples/specification/run/http2-service-abrupt-close-same-json/)
and [`ordered-failures`](../../examples/specification/run/http2-service-abrupt-close-ordered-json/)
cases distinguish rethrowing the primary failure from attaching two other
close failures in attempt order. The ordered case also checks the structured
operator location and span. The case at
`examples/specification/run/http2-service-abrupt-close-child-defer-json/`
checks that `error.related` includes a close child task's new defer failure
without repeating the worker's primary failure or its existing note. The
[`nested close unwind`](../../examples/specification/run/http2-service-abrupt-close-rethrow-nested-defer-json/)
checks that a close failure's nested unwind repeats neither the primary nor
an existing related note. It still reports the new note before the
listener-close failure.
`examples/specification/run/http2-service-abrupt-outer-defer-rejoin-json/`
checks that an enclosing defer does not add a duplicate worker diagnostic but
still adds a distinct failure with identical text.
