---
role: specification
authority: normative
update-when: The `veln run --json` envelope, runtime failure projection, output capture, or checked run JSON contract changes.
specification-coverage: usage=#usage; behavior=#returned-result-values; limits=#output-and-limits
---

# Run JSON

`veln run --json` selects and executes one entry. When the invocation reaches
run-report construction, it emits one run JSON document. An analysis failure
instead emits the [shared diagnostic envelope](#static-diagnostic-gate).
A command failure before either envelope, including a JVM classfile
generation failure, emits no JSON.

## Usage

Run a project entry with `veln run --json ENTRY [PATH ...] [-- ARG ...]`. Parse
one JSON document from stdout after a run report or shared diagnostic envelope
is produced. A command failure before envelope construction writes its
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
| `exit_code` | The Java process exit code, or `1` if the process has no numeric exit code or a tool error prevented launch. |
| `stdout` | Captured program standard output. |
| `stderr` | Captured program standard error. |
| `error` | `null` for a passed run; a structured error otherwise. |

When the CLI emits a run report, it exits with status `0` for `"passed"` and
`1` otherwise. That CLI status is separate from the report's `exit_code`.
A runtime failure preserves the program output captured before and during the
failure. The report decodes both streams as UTF-8, replacing invalid bytes.
For an unsuccessful Java process, a valid contract, returned-result, transport,
or located-operator record supplies the error projection, in that order.
If none matches, `error.kind` and `details.phase` are both `"runtime"`. The fallback chooses the first available
message in this order:

1. The recorded runtime message.
2. The first nonblank line of captured stderr.
3. `run process exited with status` followed by the process status.

A JVM terminated by a signal has no numeric exit code, but it was launched.
Without a structured failure record, the report uses `status: "failed"`,
`exit_code: 1`, and `error.kind: "runtime"`, not a runner error.
A transport failure replaces the captured stderr with its stable transport
message followed by a newline; raw Java stderr is discarded.

A runner report uses `status: "error"`, `exit_code: 1`,
`error.kind: "runner"`, `details.phase: "tool"`, and empty `stdout` and
`stderr`. The command emits this report without launching `VelnEntry` if it
cannot find a Java launcher or the version probe fails, cannot establish a
single Java major version, or finds a major version below 25. For an older
Java, the message names the required and detected major versions. A missing
entry class after preparing the cached classfiles also produces a runner
report. Failure to resolve or create the [cache root](command-run.md#jvm-cache)
instead produces a command error on stderr without JSON.

A JVM classfile generation failure occurs before report preparation. Even
with `--json`, it writes a
`veln: JVM backend could not generate the program: REASON` command error to
standard error, exits with status 2, and emits no run JSON envelope.
An accepted module immutable string that needs more than 65,535 bytes in JVM
modified UTF-8 is not a generation failure for that reason alone. A successful
entry that reads the complete value produces the normal passed envelope and
captured output. The
[execution boundary](execution.md#runtime-readiness-and-host-boundaries)
defines the materialization and classfile-limit boundary.

Every structured `error` includes a `related` array. A located division,
remainder, or shift failure includes an `operation` note with the complete
operator-expression span.
Each structured cleanup failure record contributes one object with
`kind: "cleanup_failure"` and its runtime `message`. These objects retain
cleanup execution order. A primary failure reported only as a JVM stack trace
leaves attached cleanup failures as `Suppressed:` entries in the captured
`stderr` string. The CLI does not parse those entries into `error.related`.
The array is empty when the failure contributes no related note.

## Static diagnostic gate

A blocking source, lowering, or run-entry effect diagnostic stops the run
before artifact generation or Java launch. It uses the
[shared diagnostic envelope](diagnostics-json.md#envelope-and-common-fields),
with `schema_version: 1` and no captured program `stdout` or `stderr` fields.
The [run analysis gates](command-run.md#analysis-and-execution-gates) define
which source diagnostics block entry lookup, including an invalid module
identity derived from a selected source path.
The envelope's `status` describes the diagnostics, not the process exit code.
A blocking error diagnostic gives `status: "error"`. If typed IR is
unavailable without an error diagnostic, the command still exits with status 1
and emits this envelope. For example, a reachable hole gives `status: "partial"`;
if there is no hole diagnostic either, the envelope has `status: "ok"`.
In either case, stderr separately reports
`veln: run blocked: checked program is not executable`.

A [constant zero `Int` divisor](types.md#constant-integer-divisor-admission)
that fails the [entry's analysis gate](command-run.md#analysis-and-execution-gates)
uses this envelope, not a runtime failure record. The example in
`examples/specification/run/integer-division-constant-zero-json/`
checks the diagnostic and the absence of run-report fields.
The same envelope reports diagnostics in a selected
[module immutable value initializer](types.md#module-immutable-value-initializers),
even when the entry does not read the value. The example in
`examples/specification/run/module-value-divisor-boundary-json/` checks the
unsupported-form, literal-zero remainder, and type diagnostics.

Variant-refinement diagnostics use this gate even when recovery retains the
referenced type or constructor identity. Both output modes use the same underlying diagnostic. JSON includes
structured details and full spans. Human output shows the diagnostic ID,
message, starting location, and renderable related notes. The rejected run
creates no backend artifact or Java process.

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

Reachable `begin` and `defer` forms are executable and do not create a
readiness blocker by themselves. Their runtime behavior is specified by the
[execution boundary](execution.md#runtime-readiness-and-host-boundaries).

The envelope also reports the [pre-entry gates](command-run.md#analysis-and-execution-gates),
including parse errors and invalid casing in written module headers in the
selected analysis. These checks do not depend on entry reachability. Apart
from the module immutable value and whole-project variance checks described
above, semantic errors in declarations block execution when the selected
entry depends on those declarations. An unused import path does not by
itself include its target in that closure. Recovery ambiguity remains a
diagnostic error and is not converted into a recovered name.

## Runtime failures

A `net::system()` scope that cannot confirm closure of all retained resources
produces a generic runtime failure when the body otherwise completes or returns
an `Err` for propagation. Its `error.kind` is `"runtime"`, its only
cleanup-specific detail is `phase: "runtime"`, and its message is
`network system cleanup could not confirm closure of N resource(s) with M producer(s) still active`,
where `N` and `M` are the retained-resource and active-producer counts after
the bounded cleanup attempts. It does not project the operation, resource id,
lifecycle phase, or commit facts from an individual close attempt. When a
contract failure, another runtime failure, or cancellation is already primary,
the cleanup failure is attached to that primary failure. It appears in
`error.related` only if a structured cleanup failure record is emitted. If the
primary failure is reported only as a JVM stack trace, the attached failure
appears as a `Suppressed:` entry in captured `stderr` instead. The checked
[`deferred-cleanup-runtime-primary-transport-related`](../../examples/specification/run/deferred-cleanup-runtime-primary-transport-related/)
case covers the structured projection of a network cleanup failure.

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

The located record and the recognized message fallback for a shift-count
failure both report `details.id: "runtime.invalid_shift_count"` with `operator`,
`actual_count`, `minimum_count`, and `maximum_count`. When constant folding
reduces a closed count expression to an out-of-range value but leaves the
failing shift executable, the located record adds `count_span` for the original
count expression and `operation_span` for the complete shift. It also adds
an `operation` related note with the complete shift span. Captured output
includes output from registered cleanup. An invalid dynamic shift count can
use the message fallback, which does not add either span or an `operation`
note. The checked
[`schema-runtime-refinement-predicate-invalid-shift-json`](../../examples/specification/run/schema-runtime-refinement-predicate-invalid-shift-json/)
case covers the unlocated projection in a schema predicate. The checked
[`literal-constant-folding-shift-failure-json`](../../examples/specification/run/literal-constant-folding-shift-failure-json/)
case covers the located folded-count projection.

When an escaping JVM arithmetic exception from `Int` division by zero is
reported through the [runtime fallback](#envelope), the division contributes
no diagnostic ID, divisor span, or related operation note. The message
typically comes from stderr: `java.lang.ArithmeticException: / by zero`.
The fallback normally reports only `phase: "runtime"` in `details`. If the
selected message matches the invalid shift count format, the fallback also
reports the unlocated invalid-shift fields above. Those fields describe the
selected message, not necessarily the JVM exception that ended the run.
Captured output includes output produced before the failure and from
registered cleanup, but not from later statements. The checked
[`integer-division-binding-zero-json`](../../examples/specification/run/integer-division-binding-zero-json/)
case shows a division failure with a divisor read from a binding. Its cleanup
remainder failure appears as a `Suppressed:` entry in captured `stderr`,
leaving `error.related` empty. The remaining cleanup still produces output.
Division by zero during contract predicate arithmetic uses the same shape when
it reaches the entry. A spawned task's JVM division exception instead becomes an
[`Err(JoinError)` at `task::join`](effects.md#concurrency-calls),
not a division failure record for the command.

A remainder divisor discovered to be zero at runtime uses
`details.id: "runtime.remainder_by_zero"`, `operator: "%"`, and numeric
`divisor: 0`. `divisor_span` identifies the divisor expression and
`operation_span` identifies the complete operation. The primary message is
`remainder divisor is zero`. Captured output remains in `stdout`; the human
command renders the divisor location and the related operation location
without exposing a host arithmetic exception. A zero divisor evaluated inside
a runtime contract predicate uses this same record instead of a contract
failure record. The checked
[`integer-remainder-binding-zero-json`](../../examples/specification/run/integer-remainder-binding-zero-json/)
case covers preservation with a zero read from a binding.

At the [residual typed-IR boundary](execution.md#runtime-readiness-and-host-boundaries),
if the JVM supplies a located `runtime.division_by_zero` trace, the report
projects the same divisor and operation fields with `operator: "/"` and the
message `division divisor is zero`. The report test in
`crates/veln-cli/src/commands/run_report/tests.rs` checks this trace independently
of source execution. This projection does not apply to binding-sourced
division or to source rejected before JVM launch.

## Returned result values

An entry returning `Err(value)` has `error.kind: "result"` and details
`kind: "result"`, `phase: "runtime"`, and the rendered returned value in
`value`. The rendered value is retained even when typed details are projected
from it. A carried failed external `listen` or `connect` record instead uses
the runtime transport projection described above. A plain value without a
recognized diagnostic form does not acquire typed fields.

A generated binary-schema decoder that encounters integer division by zero in
a predicate returns an ordinary entry result failure. Its envelope keeps
`error.kind: "result"` and renders `schema predicate division by zero` in
`details.value`; it does not project a generic runtime failure or a host
arithmetic exception. The checked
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

Both failures retain the supplied offset. Their paths do not start at a public
alias used to reach the terminal schema. Source-ADT constructors and payloads
use `field` segments; positional payload names are zero-based decimal indices.
Regular direct and mutual recursion appends those segments for every visited
value occurrence, including repeated uses of the same validation shape. The
checked
[`schema-runtime-recursive-source-adt-validation`](../../examples/specification/run/schema-runtime-recursive-source-adt-validation/)
case fixes the resulting deep recursive path.
Container indices and dictionary keys also use `field` segments whose `name`
is the decimal index or decoded key. The
optional `field_path_display` retains the JSON Pointer spelling, where `~` is
escaped as `~0` and `/` as `~1`.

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
