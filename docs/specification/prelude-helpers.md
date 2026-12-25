---
role: specification
authority: normative
update-when: The compiler-known descriptor table, prelude helper surface, or helper behavior changes.
specification-coverage: usage=#representative-usage; behavior=#value-semantics; limits=#diagnostics-and-limits
---

# Prelude Helpers

## Representative usage

The following API signature excerpt names ordinary source functions exposed by
the standard package; it is descriptive and not a standalone declaration:

```veln
pub fn byte(value: Int) -> Result<Byte, String>
pub fn byte_chunk(bytes: Vec<Byte>) -> ByteChunk
pub fn byte_view(chunk: ByteChunk, offset: ByteOffset, count: ByteCount) -> Result<ByteView, String>
pub fn byte_view_to_chunk(view: ByteView) -> ByteChunk
```

`byte` rejects values outside `0..=255`; view constructors return `Err` for an
invalid range.

This page specifies compiler-known descriptor metadata and prelude helper behavior.

## Compiler-Known Descriptor Table

Semantic analysis owns a standard symbol table for compiler-known library
symbols. The table records the source-visible module, name, symbol kind, effect
labels, lowering identity, and stability class for the descriptor-backed
subset.

The descriptor-backed subset covers stdio effect metadata, concurrency effect
metadata, minimal `fs`, `time`, and `process` intrinsics, observation-export
adapters, private network host adapters, private filesystem IO adapters,
private production metric-index adapters, private numeric conversion adapters,
the [private HTTP/2 join adapter](#private-http2-join-adapter), and opaque
network and filesystem IO resource type identities.
The private filesystem IO adapter surface and its runtime-readiness boundary
are specified by
[Standard-library filesystem and byte IO](standard-library-filesystem-io.md).
That surface includes the private `io_provider_state`,
`io_provider_state_update`, and bounded `io_provider_dispatch1` through
`io_provider_dispatch3` adapters. The state signatures preserve the value,
callback context, replacement, and callback result types across the public
generic `io_provider` wrappers. The dispatch signatures preserve the facade's
checked result type while the standard wrapper fixes the nominal effect and
operation. All remain unavailable as bare or application-callable helpers.
The private `fs_system_open` adapter accepts a `Path` and returns the standard
filesystem result containing a mutable-filesystem token. It backs the
`fs::system_handler()` clause and is not a bare or application-callable helper.
The filesystem and byte IO specification owns its JVM runtime readiness and
rooted-host limits.

The private `numeric_int_to_float` and `numeric_float_to_int` adapters have
fixed signatures with no effects. They are available only to embedded
standard-package source, through the reserved `prelude_builtin` route. The
public conversions are ordinary declarations in the exported numeric modules,
not prelude helpers. The [numeric module specification](standard-library-numeric-constants.md)
owns their public signatures and rounding and truncation rules.

Public network operations are ordinary declarations in the exported
`std::net` module, not compiler-known descriptors. The resource descriptors
have no constructors and allow exported standard-package aliases to name host
resources without exposing their representation. Compiler-known ADT
descriptors classify their variant-refinement availability.
Constructor-bearing descriptors such as `Option`, `Result`, and `List` expose
a finite set. The compiler-owned `Dict` identity has an opaque descriptor for
public type-alias resolution; an alias retains dictionary identity without
gaining constructors or variant refinements. The network and filesystem IO
resource descriptors are also opaque. The
[type](types.md#compatibility-and-limits) and
[diagnostic](diagnostics-json.md#diagnostic-families) specifications own the
observable refinement rules and failures. The toolchain
`std` package is the source of truth for prelude declarations, visibility,
source-declared types and ADTs, and Veln helper bodies. Compiler descriptors
instead own the nominal identities and refinement availability of `Option`,
`Result`, `List`, and `Dict`. Only declarations resolved to that package's
`std::prelude` module receive standard-prelude descriptor identity. A
same-spelled type or module owned by an application keeps its package-qualified
identity and cannot replace or acquire a compiler-owned standard descriptor.
Compiler adapters retain expected-type and callback inference for public
helper names declared by the standard package.

The `time::wall_time` descriptor returns the structural record type named by
the public `std::prelude::WallTime` alias. The descriptor therefore supplies
record-field typing without creating a compiler-owned `WallTime` constructor.
Its `time` effect and boundary behavior are specified in
[effects.md](effects.md#network-and-time-boundary-calls).

## Private HTTP/2 Join Adapter

The private `prelude_builtin::http2_join_with_network_cleanup` adapter is
available only through the [private compiler lookup route](source-less-lookup.md#lookup-consumers).
It requires three value arguments: `Task<T>`, `NetStream`, and
`Option<NetListener>`, in that order. The call does not accept explicit type
arguments. It returns `Result<T, JoinError>` with `T` inferred from the task
argument, not from the expected result type. When private inference sees a
complete `Task<T>` operand, the caller can omit its return type and bind the
result without an annotation.

For an `Int`-returning job, the worker argument can supply `Task<Int>` using
`task::spawn(work)`, `task::spawn<Int>(work)`, or `task::spawn_with(work, 1)`
for a job with an `Int` parameter. This also works when the spawn is in a
block within the worker argument and that block yields the spawned task.
A declared operation that returns `Task<Int>` can supply the worker through
`perform` inside the worker argument. A private caller that omits its return
type can also read an earlier `perform` binding annotated `Task<Int>`. An
earlier unannotated `perform` binding can pass surface checking but leave the
inferred result incomplete at the checked Core boundary (`core.type_incomplete`).
A caller with an explicit return type can use an earlier unannotated binding
when surface checking establishes the full task type.

If an earlier binding or a separate function has an independently incomplete
task item, the call does not complete it. Reading that binding at the tail of
a worker block does not change this rule. Surface checking rejects a non-task
worker or an unresolved task item even when the expected result specifies the
item type. The worker must have the opaque runtime `Task<T>` type. A source
ADT named `Task` does not supply `T` or satisfy this parameter, even if it
has one type argument. This check does not change public `task::join` or
ordinary assignability. The stream and listener arguments are checked
against `NetStream` and `Option<NetListener>`, respectively.

Only an admitted invocation adds `std::net::IO` and `concurrency` to the
caller's effect requirements, including an inferred private signature.
An adapter call with the wrong number of value arguments or with explicit
type arguments checks each supplied value argument independently, without
parameter context. It retains independent evaluation effects and diagnostics
but does not commit binding completions or admit the adapter invocation.
For example, if one argument passes an empty vector binding to a function
that takes `Vec<Int>`, another argument or a statement after the call can
still complete it as `Vec<String>`.
In a resolved three-argument call, the stream and listener keep their fixed
parameter contexts even if a sibling argument is rejected.
For example, a listener expression can still use `Option<NetListener>` as
its expected type when the stream has the wrong type. A rejected call does
not complete bindings in the caller.

The same independent operand checking applies to calls with an unresolved
callee inside an adapter argument, with or without written type arguments.
For example, `stdio::println("probe")` in an operand block of
`missing<Int>(...)` contributes `stdio`, but a wrong-arity `stdio::println()`
in that block does not. Neither another operand of `missing` nor the next
statement in the adapter argument sees a binding completion from a `missing`
operand. Neither the unresolved call nor the adapter invocation is admitted.
An independently admitted `time::monotonic_ms()` in a sibling adapter argument
still contributes `time` when the worker argument is rejected.

Inside an adapter argument, a qualified builtin contributes invocation
effects only if checking admits the call. This includes builtins with
written type arguments and compatibility `prelude_builtin::*` calls. A
rejected builtin does not contribute its own effects, but calls in its
operands can still contribute theirs. If rejection discards a tentative
binding completion, a nested call contributes effects only if it can be
admitted without that completion. For example, `time::monotonic_ms(1)`
contributes no `time`; if its argument is a block that prints before
yielding `1`, the admitted print still contributes `stdio`.

Inside adapter arguments, `task::spawn` and `task::spawn_with`
retain the selected job's effects even when the enclosing block discards the
task handle. For example, a block, a match on `channel::recv`, or a declared
operation can supply a job function with a `stdio` invocation effect. An
ordinary generic job can be selected when explicit type arguments on the
spawn or a local `Task` annotation provide a complete job parameter type.
An expected result type on the adapter call cannot select the job.

Evaluating the job expression can require effects of its own. For example,
if a call requires `time` and returns a job that requires `stdio`, spawning
that job requires `time`, `stdio`, and `concurrency`. If `perform` supplies
the job, its nominal effect counts as an evaluation effect. These
requirements reach public callers through an inferred private signature.
If a sibling adapter argument is rejected, a spawn still contributes its
effects if it can be admitted without a binding completion from the rejected
adapter call. This argument checking does not extend private inference
outside the adapter arguments.

A correctly typed block tail does not make up for a rejected call earlier in
the block. For example, if the worker block creates a channel with
`channel::bounded<Int>(1)` then tries to send a `String` on its sender,
`channel::send` rejects that item. The adapter does not add `std::net::IO` or
`concurrency`. The channel creation still contributes `concurrency`, and an
accepted `stdio` call in a sibling argument still contributes `stdio`.
See the [diagnostic details](diagnostics-json.md#diagnostic-families) for
rejected arguments.

If join returns a result, the adapter returns it unchanged and does not close
either resource.
The [HTTP/2 service specification](http2.md#propagated-worker-failures)
owns the observable cleanup behavior when join propagates a worker failure.

## Prelude Helpers

`string::concat(left: String, right: String) -> String` is a pure
compiler-known call that returns the left text followed by the right text.
Empty strings contribute no characters. It does not change either input or
insert a separator. This qualified helper is separate from the numeric `+`
operator. The [executable rule `runtime_string_concat`](typing/README.md#fixed-string-concatenation)
checks the signature without running the helper.

Every selected module is checked with an implicit import of `std::prelude`.
The single bootstrap exception is `std::prelude` itself. Other `std` modules
and standard-package tests receive the same-package import.
Prelude helper exports are ordinary pure helper calls for name-resolution
purposes: bare helper names resolve when no local declaration shadows them and
no written import creates an ambiguity, and `prelude::name` selects the
standard helper explicitly. Project analysis resolves those calls to the
package function declaration and lowers reachable Veln bodies as ordinary
functions with collision-resistant internal names. A call to a private
`prelude_builtin::*` adapter inside the package remains intrinsic. For
source-backed prelude helpers, the compiler uses the public package
signatures to check arguments. Direct low-level surface analysis without
project loading retains the descriptor fallback. Most public helpers are
pure; explicitly effectful helpers contribute the effects in their public
prelude signatures.
No `List`/`Vec` conversion helpers are part of this public helper set; names
such as `list_to_vec` or `vec_to_list` resolve only when user declarations put
them in scope.

`option_unwrap_or<A>(value: Option<A>, fallback: A) -> A` uses ordinary
inferred generic constraints. The payload and fallback constrain the same
parameter, so `option_unwrap_or(None, 7)` determines `A = Int` without a
result annotation, while `option_unwrap_or(Some("text"), 7)` is rejected.
Independent calls can select different payload types. An unresolved instance
is not defaulted to Object or admitted through runtime erasure. Loaded calls
retain the standard Veln declaration target; low-level source-less analysis
uses a cached scheme collected from the same embedded declaration and retains
the intrinsic target. The payload-preserving `vec_push<A>` and `vec_concat<A>` helpers use the
same ordinary constraints. For example, `vec_concat([], [1])` and
`vec_concat([1], [])` both infer `Vec<Int>`; without any payload context,
`vec_concat([], [])` is ambiguous. This does not change the accepted erasure
of a discarded empty Vec literal. `list_cons<A>` and `list_reverse<A>`
also preserve their payload through ordinary instances. A known head can
complete a `Nil` tail, and reversing a known `List<Int>` retains `List<Int>`
without a result annotation. Reversing `Nil` alone still needs payload
context. `vec_fold<A, B>` likewise solves its item, accumulator, and pure callback
constraints together. An empty input can obtain its item from the callback,
while an `Int` initial value and a callback requiring a `String` accumulator
are incompatible. `vec_map<Item, A>` and its private worker share ordinary
schemes too: a callback returning `Float` retains `Vec<Float>`, including
when it determines the item of an empty input. `option_map<A, B>` and
`option_and_then<A, B>` likewise infer the input from a typed pure callback
and retain its output payload, even for `None`. Mapping does not invoke the
callback for an absent input; chaining also preserves an absent callback result.
`result_map<A, B, E>`, `result_map_err<A, E, F>`, and
`result_and_then<A, B, E>` use the same ordinary path. Success and error
parameters remain independent: mapping a `Result<Int, String>` with an
`Int -> Float` callback produces `Result<Float, String>`, while mapping its
error with a `String -> Bool` callback produces `Result<Int, Bool>`.
Chaining must preserve the input error type. A bare `Ok(1)` does not by itself
determine an unrelated error parameter; `result_map(Ok(1), floating)` still
needs input or result context for that error, rather than defaulting it.
The remaining collection traversals, including fallible and context-carrying
variants, also use ordinary binders for their item, key/value, callback,
accumulator, context, and independent error parameters. For example,
`dict_map_with(7, {}, callback)` can determine key and input value types
from a typed callback without an output annotation; the worker retains both
that callback and its context even on an empty dictionary. Query helpers
(`vec_len`, `vec_is_empty`, `list_is_empty`, `dict_contains`) retain their
contextual rules in this boundary. The empty producer `list_nil<A>` uses an
ordinary binder. A local initialized with `list_nil()` can wait for an independent
same-scope use, such as `list_cons(1, empty)`, to complete its payload. A scalar
query alone does not determine that payload; `list_is_empty(list_nil())` rejects
as ambiguous instead of leaving an unknown type for lowering.
The tests in `crates/veln-sema/src/tests/prelude_schemes.rs` check instance
completion, target identity, private result inference, and Core/IR types.
The checked [`human diagnostics`](../../examples/specification/check/prelude-unwrap-inference-human/)
and [`JSON diagnostics`](../../examples/specification/check/prelude-unwrap-inference-json/)
exercise incompatible payload provenance through the CLI. The checked
[`generic Float ABI`](../../examples/specification/run/prelude-unwrap-generic-abi/)
case exercises the loaded body and subsequent numeric lowering. API value behavior
is checked in `crates/veln-stdlib/veln/prelude.test.veln`. The compiler
regressions in `crates/veln-sema/src/tests/prelude_vec_schemes.rs` also check
empty-sibling order, nested payloads, rejection, and Core/IR retention.
The List counterparts are checked in
`crates/veln-sema/src/tests/prelude_list_schemes.rs`. Fold instance retention,
rollback, aliases, function-value selection, and its pure callback boundary
are checked in `crates/veln-sema/src/tests/prelude_fold_schemes.rs`. The
[`human`](../../examples/specification/check/prelude-fold-inference-human/) and
[`JSON`](../../examples/specification/check/prelude-fold-inference-json/) cases
check rejected callback provenance; the
[`Float fold ABI`](../../examples/specification/run/prelude-fold-generic-abi/)
case checks the callback result through the loaded generic wrapper and a
subsequent numeric operator. Map callback constraints, empty input, and
source-target retention are checked in
`crates/veln-sema/src/tests/prelude_map_schemes.rs`; the
[`Float map ABI`](../../examples/specification/run/prelude-map-generic-abi/)
case exercises the source worker's generic record and callback boundary.
The [`map callback diagnostic`](../../examples/specification/check/prelude-map-callback-human/)
retains the completed input signature and fallible-traversal hint in human output;
the [`JSON counterpart`](../../examples/specification/check/prelude-helper-diagnostics/)
checks the same rejection through the machine interface.
Option instance types, rejection rollback, source targets, and transparent
aliases are checked in `crates/veln-sema/src/tests/prelude_option_schemes.rs`.
The [`Float Option ABI`](../../examples/specification/run/prelude-option-generic-abi/)
case checks callback and pattern payload metadata through the source wrappers.
Result's independent parameters, rejected error constraints, unresolved errors,
and source targets are checked in `crates/veln-sema/src/tests/prelude_result_schemes.rs`.
The [`Float Result ABI`](../../examples/specification/run/prelude-result-generic-abi/)
case carries the inferred payload through a callback, postfix `?`, and Float
numeric lowering.

The remaining collection constraints, rejected-call rollback, and loaded private
workers are checked in `crates/veln-sema/src/tests/prelude_collection_schemes.rs`.
The [`collection Float ABI`](../../examples/specification/run/prelude-collection-generic-abi/)
case checks completed callback, record, and accumulator metadata through numeric
lowering. Companion tests check exact traversal results, early errors, callback context,
empty dictionaries, and preservation of original dictionary values.

The private `net_system_*` compiler adapters back the operation clauses of
`std::net::system()`. They are available through the reserved
`prelude_builtin` route, but they are not bare prelude helpers or public
standard-package declarations. Each adapter checks its operation arity and
uses the enclosing handler clause's expected result type; the public
operation parameter and result types remain owned by `std::net::IO`.

The private `production_metric_index_*` compiler adapters back the bounded
metric-series index used by `std::observe::production`. They create an index,
test and insert internal series identities, and expose deterministic comparison
work to standard-package companion tests. They are available only through the
reserved `prelude_builtin` route. They are not bare prelude helpers or public
standard-package declarations. The public policy, identity, health, and effect
contract remains owned by
[Standard-library Observability](standard-library-observability.md).

The private `string_contains_nul(value: String) -> Bool` adapter returns true
exactly when `value` contains the NUL character. It lets source-defined
standard modules validate arbitrary strings without embedding NUL in repository
source. The private `string_nul() -> String` adapter returns the one-character
NUL string for standard-package companion tests.
`string_split_all(value: String, separator: String) -> List<String>` preserves
every component, including empty leading, trailing, and adjacent components,
when splitting on a non-empty separator. `string_split_last(value: String,
separator: String)` has the same result shape as `string_split_once`, but
selects the last separator. These adapters let source-defined standard modules
traverse component-dense strings without source recursion. All four adapters
are pure and available only through the reserved `prelude_builtin` route; none
is a public prelude helper.

The `observation_json_line`, `observation_export_write`,
`observation_export_permit_create`, `observation_export_permit_revoke`,
`observation_export_permit_discard`, `observation_export_permit_count`,
`observation_export_write_coordinated`, and `observation_export_identity`
compiler adapters back the configured JSON Lines handlers in `std::observe`.
They validate and encode records, write to configured host destinations,
coordinate revocable buffered writes, and allocate host identities. Embedded
standard-package source calls them through the reserved `prelude_builtin`
route. They are not bare prelude helpers or public standard-package
declarations.

The line encoder accepts nine arguments and uses its contextual record result
type. The ordinary writer accepts a destination value, line string, and
diagnostic flag and returns `Bool`. The coordinated writer adds an integer
permit and an optional internal completion sender. It returns `-1` without
invoking the destination when that permit was revoked, `0` when an entered
write is rejected, and `1` when an entered write is accepted. When the sender
is present, the writer sends unit after it records the entered call's result
and before task cancellation can interrupt its caller. Permit creation takes no
arguments and returns an integer permit. Revocation accepts that permit and
returns `1` for an entered write, `2` for a confirmed rejection, `3` for a
confirmed acceptance, or `4` when the pending write was revoked. Discard
accepts a permit and returns unit. Permit count takes no arguments and returns
the number of retained host permits; companion tests use it to verify that
cancellation during call preparation does not retain an unpublished permit.
The identity adapter accepts a string prefix, string kind, and integer sequence
and returns `String`. The JSON schema, destination behavior, permit use,
identity use, and failure contract remain owned by
[Standard-library Observability](standard-library-observability.md).

`std` is owned by the toolchain. A root package named `std` is accepted only
when its manifest, exports, and non-test sources exactly match the embedded
bundle; extra `*_test.veln` and `.test.veln` files are allowed. Other packages
named `std` and manifest dependencies on `std` report
`manifest.reserved_standard_package`. Explicit imports from package `std`
resolve against the embedded export set, but a source-written alias named
`prelude` remains reserved. The standard package does not participate in
dependency selection and has no lockfile entry.

### Standard Byte ADTs

```veln
type StreamInput
	Chunk(bytes: ByteChunk)
	End
end

type StreamAdapterAction
	SendBytes(bytes: ByteChunk)
	EndStream
	Ignore
end

type AcceptOutcome
	Stream(stream: NetStream)
	End
	DeadlineExpired
	Cancelled
end

type StreamReadOutcome
	Chunk(bytes: ByteChunk)
	End
	DeadlineExpired
	Cancelled
end

type StreamWriteOutcome
	Completed
	DeadlineExpired
	Cancelled
end

type CancellableWaitOutcome
	Completed
	Cancelled
	Interrupted
end

type DecodeError
	WithoutReason(id: String, offset: ByteOffset, field_path: String)
	WithReason(id: String, offset: ByteOffset, field_path: String, reason: String)
end

type DecodeReadiness
	NeedBytes(count: ByteCount)
	NeedEnd
end

type DecodeStep<T>
	Decoded(value: T, consumed: ByteCount)
	NeedMore(readiness: DecodeReadiness)
	Invalid(error: DecodeError)
end

type EncodeError
	EncodeError(id: String, field_path: String, reason: String)
end

type EncodeStep<TState>
	Encoded(chunks: List<ByteChunk>)
	Partial(chunks: List<ByteChunk>, produced: ByteCount, state: TState)
	Invalid(error: EncodeError)
end
```

`StreamInput` is the source-visible incremental input event type. `Chunk`
carries an ordinary immutable `ByteChunk`, including empty chunks, and `End`
is the explicit end-of-stream event.

Source code can model retained pending input by appending incoming
`StreamInput.Chunk` bytes into an immutable `ByteChunk`, checking a
source-owned `ByteCount` limit, taking bounded `ByteView` prefixes for parsing,
dropping consumed bytes, and tracking the next absolute `ByteOffset`
separately for diagnostics. Source code can also collect outgoing immutable
`ByteChunk` values in `List<ByteChunk>` protocol action values without a
separate output chunk type.

`DecodeStep<T>` is the source-visible incremental decode transition type.
`Decoded` carries the decoded value and consumed `ByteCount`, `NeedMore`
carries `DecodeReadiness`, and `Invalid` carries a structured `DecodeError`.
`NeedBytes` names the minimum buffered byte count required before retrying, and
`NeedEnd` represents decoders that need an explicit end-of-stream event.

`EncodeStep<TState>` is the source-visible incremental encode transition
type. `Encoded` carries the complete immutable output chunks, `Partial`
carries committed output chunks, their produced `ByteCount`, and the encoder
state that owns the remaining work, and `Invalid` carries a structured
`EncodeError`. `EncodeError` carries a stable id, source-visible field path,
and representation-failure reason.

`ByteView` is the source-visible bounded immutable byte view. Programs create
checked views with `byte_view(chunk, offset, count)` and inspect the bounded
bytes with the byte-view helper functions; the runtime does not expose a
source-visible borrow lifetime or zero-copy layout guarantee.

### Helper Signatures

The following catalog is an API signature reference. Individual lines omit
function bodies and are not standalone source declarations.

```veln
byte(value: Int) -> Result<Byte, String>
byte_to_int(value: Byte) -> Int
byte_chunk(bytes: Vec<Byte>) -> ByteChunk
byte_chunk_count(chunk: ByteChunk) -> ByteCount
byte_chunk_len(chunk: ByteChunk) -> ByteCount
byte_append(left: ByteChunk, right: ByteChunk) -> ByteChunk
byte_chunk_from_hex(text: String) -> Result<ByteChunk, String>
byte_chunk_to_visible_ascii_string(chunk: ByteChunk) -> Result<String, String>
byte_chunk_from_visible_ascii_string(text: String) -> Result<ByteChunk, String>
byte_take(chunk: ByteChunk, count: ByteCount) -> Result<ByteChunk, String>
byte_drop(chunk: ByteChunk, count: ByteCount) -> Result<ByteChunk, String>
byte_view(chunk: ByteChunk, offset: ByteOffset, count: ByteCount) -> Result<ByteView, String>
byte_view_to_chunk(view: ByteView) -> ByteChunk
byte_view_count(view: ByteView) -> ByteCount
byte_view_len(view: ByteView) -> ByteCount
byte_view_take(view: ByteView, count: ByteCount) -> Result<ByteView, String>
byte_view_drop(view: ByteView, count: ByteCount) -> Result<ByteView, String>
byte_view_slice(view: ByteView, offset: ByteCount, count: ByteCount) -> Result<ByteView, String>
byte_chunks_empty() -> List<ByteChunk>
byte_chunks_one(chunk: ByteChunk) -> List<ByteChunk>
byte_chunks_append(left: List<ByteChunk>, right: List<ByteChunk>) -> List<ByteChunk>
byte_chunks_produce(chunks: List<ByteChunk>, budget: ByteCount) -> {chunks: List<ByteChunk>, produced: ByteCount, remaining: List<ByteChunk>}
byte_read_u8_be(view: ByteView) -> Result<Int, String>
byte_expect_fixed_u8_be(view: ByteView, expected: Int, schema_name: String, field_name: String) -> Result<Int, String>
http2::frame::decode(view: ByteView) -> Result<{length: Int, kind: Int, flags: Int, stream_id: Int, payload: ByteView}, String>
http2::diagnostic::protocol_closed_with_pending(offset: Int, pending_count: Int, active_continuation: String, expected_stream: Int, started_kind: Int, started_offset: Int, accumulated_header_block_bytes: Int, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_partial_preface(offset: Int, pending_count: Int, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_invalid_preface(offset: Int, expected_byte: Int, actual_byte: Int, matched_count: Int, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_initial_peer_settings_required(offset: Int, actual_kind: Int, actual_flags: Int, stream_id: Int, endpoint_role: String, active_state: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_continuation_expected(offset: Int, actual_kind: Int, actual_stream: Int, expected_stream: Int, started_kind: Int, started_offset: Int, active_continuation: String, accumulated_header_block_bytes: Int, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_invalid_frame_kind(offset: Int, actual_kind: Int, stream_id: Int, expected_kind: Int, active_state: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_invalid_stream_id(offset: Int, frame_kind: Int, stream_id: Int, required_domain: String, endpoint_role: String, active_state: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_invalid_payload_length(offset: Int, frame_kind: Int, stream_id: Int, observed_length: Int, expected_length: Int, active_state: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_invalid_window_update_increment(offset: Int, stream_id: Int, observed_increment: Int, accepted_min_increment: Int, accepted_max_increment: Int, active_state: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_invalid_request_header_list(offset: Int, frame_kind: Int, stream_id: Int, failed_header_fact: String, header_name: String, decoded_header_names: String, active_state: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_invalid_response_header_list(offset: Int, frame_kind: Int, stream_id: Int, failed_header_fact: String, header_name: String, decoded_header_names: String, active_state: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_content_length_mismatch(offset: Int, frame_kind: Int, stream_id: Int, expected_length: Int, observed_length: Int, active_state: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_settings_not_allowed_for_endpoint(offset: Int, setting_identifier: Int, setting_name: String, endpoint_role: String, frame_kind: Int, active_state: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_invalid_priority_dependency(offset: Int, stream_id: Int, dependency_stream_id: Int, active_state: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::protocol_stream_after_goaway(offset: Int, stream_id: Int, last_stream_id: Int, shutdown_state: String, endpoint_role: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::peer_limit_frame_size_exceeded(offset: Int, observed_length: Int, allowed_length: Int, frame_kind: Int, stream_id: Int, receive_limit_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::peer_limit_header_list_size_exceeded(offset: Int, observed_size: Int, allowed_size: Int, frame_kind: Int, stream_id: Int, receive_limit_provenance: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::peer_limit_header_table_size_exceeded(offset: Int, observed_size: Int, allowed_size: Int, frame_kind: Int, stream_id: Int, receive_limit_provenance: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::peer_limit_flow_control_window_exceeded(offset: Int, observed_length: Int, allowed_window_credit: Int, frame_kind: Int, stream_id: Int, active_state: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::peer_limit_concurrent_streams_exceeded(offset: Int, stream_id: Int, attempted_count: Int, allowed_count: Int, endpoint_role: String, active_state: String, receive_limit_provenance: String, rule_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::diagnostic::peer_limit_settings_value_out_of_range(offset: Int, setting_identifier: Int, setting_name: String, observed_value: Int, accepted_min_value: Int, accepted_max_value: Int, peer_limit_provenance: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::hpack::diagnostic::table_size_update_malformed(offset: Int, observed_size: Int, observed_first_byte: Int, expected_fixture: String, codec_module: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::hpack::diagnostic::table_size_update_not_at_start(offset: Int, observed_size: Int, observed_first_byte: Int, observed_update_size: Int, frame_kind: Int, stream_id: Int, active_state: String, expected_fixture: String, codec_module: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
http2::hpack::diagnostic::table_size_update_trailing_bytes(offset: Int, observed_size: Int, observed_first_byte: Int, observed_update_size: Int, frame_kind: Int, stream_id: Int, active_state: String, expected_fixture: String, codec_module: String, preview: ByteView) -> Result<(), RuntimeDiagnostic>
byte_read_u16_be(view: ByteView) -> Result<Int, String>
byte_read_u24_be(view: ByteView) -> Result<Int, String>
byte_read_u31_be(view: ByteView) -> Result<Int, String>
byte_read_u32_be(view: ByteView) -> Result<Int, String>
byte_read_u40_be(view: ByteView) -> Result<Int, String>
byte_read_u48_be(view: ByteView) -> Result<Int, String>
byte_read_u56_be(view: ByteView) -> Result<Int, String>
byte_read_u64_be(view: ByteView) -> Result<Int, String>
byte_read_u16_le(view: ByteView) -> Result<Int, String>
byte_read_u24_le(view: ByteView) -> Result<Int, String>
byte_read_u31_le(view: ByteView) -> Result<Int, String>
byte_read_u32_le(view: ByteView) -> Result<Int, String>
byte_read_u40_le(view: ByteView) -> Result<Int, String>
byte_read_u48_le(view: ByteView) -> Result<Int, String>
byte_read_u56_le(view: ByteView) -> Result<Int, String>
byte_read_u64_le(view: ByteView) -> Result<Int, String>
byte_write_u8_be(value: Int) -> Result<ByteChunk, String>
byte_write_u16_be(value: Int) -> Result<ByteChunk, String>
byte_write_u24_be(value: Int) -> Result<ByteChunk, String>
byte_write_u31_be(value: Int) -> Result<ByteChunk, String>
byte_write_u32_be(value: Int) -> Result<ByteChunk, String>
byte_write_u40_be(value: Int) -> Result<ByteChunk, String>
byte_write_u48_be(value: Int) -> Result<ByteChunk, String>
byte_write_u56_be(value: Int) -> Result<ByteChunk, String>
byte_write_u64_be(value: Int) -> Result<ByteChunk, String>
byte_write_u16_le(value: Int) -> Result<ByteChunk, String>
byte_write_u24_le(value: Int) -> Result<ByteChunk, String>
byte_write_u31_le(value: Int) -> Result<ByteChunk, String>
byte_write_u32_le(value: Int) -> Result<ByteChunk, String>
byte_write_u40_le(value: Int) -> Result<ByteChunk, String>
byte_write_u48_le(value: Int) -> Result<ByteChunk, String>
byte_write_u56_le(value: Int) -> Result<ByteChunk, String>
byte_write_u64_le(value: Int) -> Result<ByteChunk, String>
byte_count(value: Int) -> Result<ByteCount, String>
byte_count_to_int(value: ByteCount) -> Int
byte_offset(value: Int) -> Result<ByteOffset, String>
byte_offset_to_int(value: ByteOffset) -> Int
stream_adapter_drain_actions(stream: NetStream, handler: fn(StreamInput) -> List<StreamAdapterAction>) -> List<StreamAdapterAction> effects [net, concurrency]
stream_adapter_drain_actions_until_cancellable(stream: NetStream, handler: fn(StreamInput) -> List<StreamAdapterAction>, deadline: Deadline, token: CancelToken) -> StreamWriteOutcome effects [net, time, concurrency]
vec_len(items: Vec<A>) -> Int
vec_is_empty(items: Vec<A>) -> Bool
vec_push<A>(items: Vec<A>, value: A) -> Vec<A>
vec_concat<A>(left: Vec<A>, right: Vec<A>) -> Vec<A>
vec_map<Item, A>(items: Vec<Item>, f: fn(Item) -> A) -> Vec<A>
vec_filter<A>(items: Vec<A>, f: fn(A) -> Bool) -> Vec<A>
vec_fold<A, B>(items: Vec<A>, initial: B, f: fn(B, A) -> B) -> B
vec_try_map<Item, A, E>(items: Vec<Item>, f: fn(Item) -> Result<A, E>) -> Result<Vec<A>, E>
vec_try_map_with<C, Item, A, E>(context: C, items: Vec<Item>, f: fn(C, Item) -> Result<A, E>) -> Result<Vec<A>, E>
list_nil<A>() -> List<A>
list_cons<A>(head: A, tail: List<A>) -> List<A>
list_is_empty(items: List<A>) -> Bool
list_fold<Item, B>(items: List<Item>, initial: B, f: fn(B, Item) -> B) -> B
list_reverse<A>(items: List<A>) -> List<A>
list_map<Item, A>(items: List<Item>, f: fn(Item) -> A) -> List<A>
list_filter<A>(items: List<A>, f: fn(A) -> Bool) -> List<A>
list_try_map<Item, A, E>(items: List<Item>, f: fn(Item) -> Result<A, E>) -> Result<List<A>, E>
dict_get<K, V>(dict: Dict<K, V>, key: K) -> Option<V>
dict_contains(dict: Dict<K, V>, key: K) -> Bool
dict_insert<K, V>(dict: Dict<K, V>, key: K, value: V) -> Dict<K, V>
dict_remove<K, V>(dict: Dict<K, V>, key: K) -> Dict<K, V>
dict_map<K, V, A>(dict: Dict<K, V>, f: fn(K, V) -> A) -> Dict<K, A>
dict_map_with<C, K, V, A>(context: C, dict: Dict<K, V>, f: fn(C, K, V) -> A) -> Dict<K, A>
dict_filter<K, V>(dict: Dict<K, V>, f: fn(K, V) -> Bool) -> Dict<K, V>
dict_filter_with<C, K, V>(context: C, dict: Dict<K, V>, f: fn(C, K, V) -> Bool) -> Dict<K, V>
dict_fold<K, V, A>(dict: Dict<K, V>, initial: A, f: fn(A, K, V) -> A) -> A
dict_fold_with<C, K, V, A>(context: C, dict: Dict<K, V>, initial: A, f: fn(C, A, K, V) -> A) -> A
dict_try_map<K, V, A, E>(dict: Dict<K, V>, f: fn(K, V) -> Result<A, E>) -> Result<Dict<K, A>, E>
dict_try_map_with<C, K, V, A, E>(context: C, dict: Dict<K, V>, f: fn(C, K, V) -> Result<A, E>) -> Result<Dict<K, A>, E>
option_map<A, B>(value: Option<A>, f: fn(A) -> B) -> Option<B>
option_and_then<A, B>(value: Option<A>, f: fn(A) -> Option<B>) -> Option<B>
option_unwrap_or<A>(value: Option<A>, fallback: A) -> A
result_map<A, B, E>(value: Result<A, E>, f: fn(A) -> B) -> Result<B, E>
result_map_err<A, E, F>(value: Result<A, E>, f: fn(E) -> F) -> Result<A, F>
result_and_then<A, B, E>(value: Result<A, E>, f: fn(A) -> Result<B, E>) -> Result<B, E>
string_split_once(text: String, separator: String) -> Option<{left: String, right: String}>
string_parse_int(text: String) -> Result<Int, String>
int_to_string(value: Int) -> String
```

The generated schema helper signatures in this list are compatibility and
runtime adapter signatures. Source code should apply schemas through explicit
schema `decode` and `encode` expressions or through ordinary wrapper
functions that call those expressions.

`byte_chunk_len` and `byte_view_len` are public function aliases of
`byte_chunk_count` and `byte_view_count`. The aliases preserve the target
parameter type, `ByteCount` result type, and returned value. Bare calls,
`prelude::`-qualified calls, and function-value uses resolve with the ordinary
public function-alias rules.

### Value Semantics

Container update helpers return new frozen values and do not mutate their input
containers in place. `vec_len` returns the number of items in the input vec.
`vec_concat` returns a vec containing the left input's items followed by the
right input's items. `vec_is_empty` returns whether a vec contains no items.
`dict_contains` returns true when `dict_get` would return `Some` for the same
dictionary and key, and false when `dict_get` would return `None`.
`dict_map`, `dict_map_with`, `dict_filter`, `dict_filter_with`, `dict_fold`,
`dict_fold_with`, `dict_try_map`, and `dict_try_map_with` visit dictionary
entries in insertion order and pass each key and value to the callback. The
`_with` aliases pass the unchanged context value as the first callback
argument. `dict_map` and `dict_map_with` preserve keys and map values.
`dict_filter` and `dict_filter_with` preserve entries whose callback returns
true. `dict_fold` and `dict_fold_with` thread the accumulator through each
entry. `dict_try_map` and `dict_try_map_with` stop calling their callback
after the first `Err`; otherwise they return `Ok` containing the mapped frozen
dictionary.
`vec_try_map` evaluates items in source order, stops at the first `Err`, and
otherwise returns `Ok` containing the mapped frozen vec in source order.
`vec_try_map_with` follows the same traversal and passes the unchanged context
value as the first callback argument. `vec_map`, `vec_filter`, and `vec_fold`
also visit vec items in source order.
`list_nil` and `list_cons` construct `List` values equivalent to `Nil` and
`Cons`. `list_is_empty` returns true for `Nil` and false for `Cons`.
`list_reverse` returns a list with the input items in reverse order.
`list_map`, `list_filter`, `list_fold`, and `list_try_map` visit list items in
source order. `list_try_map` stops at the first `Err`; otherwise it returns
`Ok` containing the mapped list in source order. List traversal helpers are
implemented without relying on source-level tail-recursion syntax. Public JVM
helper calls for large list traversals do not consume one host stack frame per
list element, and this remains runtime support rather than a general
tail-call optimization guarantee.

When a runtime-backed prelude helper accepts a call-site-aware callback, the
helper call supplies the callback's hidden source location without changing
its declared function type or arity. Forwarding and runtime invocation
preserve that value as specified by
[Call-site Declarations](call-site-declarations.md#declaration-behavior).

`string_split_once` splits at the first occurrence of `separator`, returning
`None` when the separator is absent. `string_parse_int` accepts the backend
integer spelling and returns the original input string in `Err` when parsing
fails. `int_to_string` renders an integer for display and string composition.

`byte(value)` accepts integers from `0` through `255` and returns `Err(String)`
for values outside that range.
`byte_chunk(bytes)` returns an immutable owned
chunk containing the supplied bytes. `byte_chunk_count(chunk)` and
`byte_chunk_len(chunk)` return the chunk length as `ByteCount`.
`byte_append(left, right)` returns a new chunk with the left bytes followed by
the right bytes. `byte_chunk_from_hex(text)`
accepts only ASCII hex byte pairs with ASCII whitespace between complete bytes
and returns `Ok(ByteChunk)` for the decoded bytes. It returns `Err(String)`
with `fixture.hex.invalid_character` for non-hex text, prefixes, underscores,
comments, separators, non-ASCII characters, or whitespace inside a byte pair,
and `fixture.hex.odd_length` for a dangling final nibble. The error text
includes the decoded byte offset and the high or low nibble position. When the
error propagates out of `run --json`, the runtime result details expose the
fixture text span, decoded `ByteOffset`, nibble position, and nearby context.
`byte_chunk_to_visible_ascii_string(chunk)` returns `Ok(String)` when every
byte in the chunk is visible ASCII from `0x21` through `0x7e`, preserving byte
order as characters, and returns `Err(String)` for any byte outside that range.
`byte_chunk_from_visible_ascii_string(text)` returns `Ok(ByteChunk)` when every
character is visible ASCII from `0x21` through `0x7e`, preserving character
order as bytes, and returns `Err(String)` for any character outside that range.
`byte_take(chunk, count)` and `byte_drop(chunk, count)` return `Ok(ByteChunk)`
when `count` is within the chunk length, and `Err(String)` when the count is
outside that chunk.
`byte_view(chunk, offset, count)` returns a bounded immutable `ByteView` when
the non-negative offset and count describe a range within the chunk, and
returns `Err(String)` when the range exceeds the chunk length. `byte_view` and
byte reads report negative direct-constructor payloads with the same
non-negative offset and count error strings as the construction helpers.
`byte_view_to_chunk(view)` materializes exactly the bounded bytes as an
immutable owned `ByteChunk`.
Schema-facing byte conversions are ordinary source-visible helper calls, not
implicit schema coercions: source code uses `byte_view` when schema input or
payload fields need bounded `ByteView` values over owned bytes, and
`byte_view_to_chunk` when schema-decoded bounded bytes must be materialized as
an owned `ByteChunk`.
`byte_view_count(view)` and `byte_view_len(view)` return the view length as
`ByteCount`.
`byte_view_take(view, count)`, `byte_view_drop(view, count)`, and
`byte_view_slice(view, offset, count)` derive bounded immutable views within
the supplied view and return `Err(String)` when the requested local range
exceeds the view length. The `offset` argument to `byte_view_slice` is a
`ByteCount` measured from the start of the supplied view, not an absolute
`ByteOffset`. These helpers let source code represent pending input
as bounded `ByteView` values while keeping the absolute `ByteOffset` carried by
the view. `byte_chunks_empty()`, `byte_chunks_one(chunk)`, and
`byte_chunks_append(left, right)` construct and combine `List<ByteChunk>`
values for outgoing chunks without introducing an output-only byte type.
`byte_chunks_produce(chunks, budget)` returns the prefix chunks that fit within
the supplied `ByteCount` budget, the produced byte count, and the remaining
suffix. It preserves chunk order, never splits a `ByteChunk`, returns no
produced chunks for a zero budget, and leaves the remaining suffix unchanged
when the first chunk does not fit.
The fixed-width unsigned big-endian and little-endian read helpers read from
the start of the view and return `Err(String)` when the view is too short.
The `u31` and `u64` reads also return `Err(String)` when the decoded value
would exceed the source-visible `Int` maximum for the helper width. The
source-visible `u56` helpers read and write the same seven-byte big-endian or
little-endian representation as `UInt56be` and `UInt56le`, accept values in
the `0..72057594037927935` range, and reject shorter views or unrepresentable
write values with `Err(String)`.
The `byte_expect_fixed_u8_be` helper reads one byte and returns
`schema.fixed_field_mismatch` diagnostic details when the actual byte differs
from the expected fixed byte for the supplied schema and field names.
Schema-owned binary decoder helpers are generated from local declarations;
the standard prelude does not export fixed sample layouts. Binary schema
helper lowering accepts `UInt16le`,
`UInt24le`, `UInt31le`, `UInt32le`, `UInt40le`, `UInt48le`, `UInt56le`, and
`UInt64le` as little-endian unsigned fields. `UInt40be` uses the matching
five-byte big-endian representation, `UInt48be` uses the matching six-byte
big-endian representation, `UInt56be` uses the matching seven-byte
big-endian representation, and `UInt64be` uses the matching eight-byte
big-endian representation. Those
fields decode to ordinary `Int` when representable and encode with the same
representability boundaries as their matching unsigned widths.
Source `format binary` schema declarations whose fields
all use implemented exact-width unsigned primitives retain compatibility
`byte_decode_<schema>` helpers in their declaring module. Those helpers decode
fields in schema order, check supported field-local `where` predicates after
the owning field is decoded, project field-local fixed equality predicates
through `Err(RuntimeDiagnostic(...))` with `schema.fixed_field_mismatch` when
the decoded value differs, return ordinary `Int` values when validation
passes. Projection from the schema-local record into a domain shape is ordinary
source code at the explicit operation or compatibility helper boundary.
They report `schema.validation_failed` with field path, predicate, decoded
values, and structured byte preview fields when validation fails. The same
helpers evaluate predicate operators with ordinary expression precedence and
evaluate a schema-level `validate` predicate after all fields are decoded. A
predicate evaluation failure, including division by a dynamic zero divisor,
returns an ordinary `Err(String)` instead of the structured validation
diagnostic or a JVM exception. The matching compatibility encoders check
supported field-local predicates against the supplied values before returning
bytes. A false predicate returns a structured `schema.validation_failed`
encode error, and a predicate evaluation failure returns a structured
`codec.metadata` encode error. Predicate operand and operator limits are
specified under [operators and diagnostics](types.md#operators-and-diagnostics).

Generated `byte_decode_<schema>` and `byte_encode_<schema>` helpers for
format-neutral composition retain checked `Int` and `Bool` predicate operands.
A composed target evaluates its field predicates in declaration order and its
schema-level predicate before the containing schema continues. A false nested
predicate returns `schema.validation_failed` with the complete containing and
target schema path, and neither direction returns a partial containing value or
byte sequence.

The same
eligible schema declarations also retain compatibility
`byte_decode_step_<schema>` helpers that accept `ByteView` plus `ByteOffset`
and return `DecodeStep<T>` (typing rule
[`schema_binary_decode`](typing/README.md#selected-schema-step-decoder-calls))
with `Decoded(value, consumed)` for a complete buffered value or
`NeedMore(NeedBytes(count))` for an open view that is too short to decide. The
exact-width, supported reserved-bit, length-bounded `ByteView`, closed
dispatch, extension dispatch, and eligible nested dispatch payload encode
slices retain compatibility
`byte_encode_<schema>` helpers for eligible binary schemas whose
source-visible fields are exact-width unsigned primitives, supported
byte-aligned `ReservedBits(width, value)` fields, the supported
`ReservedBits(1, 0)` before `UInt31be` layout, the supported
general non-byte-aligned `ReservedBits(width, value)` before `UInt8`
byte-prefix layouts whose padded group fits in at most eight big-endian bytes,
supported
prefix `ReservedBits(width, value)` plus `UIntN` layouts whose widths
complete one, two, three, or four big-endian bytes, supported `UIntN` plus
reserved suffix layouts whose widths complete one, two, three, four, five, six,
seven, or eight big-endian bytes, supported visible `UInt8` plus
non-byte-aligned multi-byte `ReservedBits(width, value)` suffix layouts that
fit in one three-byte through eight-byte big-endian storage unit with low
padding, supported `UIntN` plus middle
`ReservedBits(width, value)` plus `UIntN` layouts whose widths complete one,
two, three, or four big-endian bytes, including the narrow two-byte
interleaved middle layout with a sub-byte visible `UIntN`, a reserved field,
`UInt8`, and a final sub-byte visible `UIntN`, supported
`ReservedBits(width, value)` plus two visible sub-byte or byte-width `UIntN`
prefix groups whose widths complete one, two, three, or four big-endian bytes,
supported consecutive non-byte-aligned
`UIntN` and `ReservedBits(width, value)` groups whose widths complete one,
two, three, four, five, six, seven, or eight big-endian bytes,
visible-only packed `UInt1` through `UInt7` groups whose widths complete one,
two, three, four, five, six, seven, or eight big-endian bytes,
bounded `Repeat(count_field, Payload)` fields whose count names an earlier
visible exact-width field and whose payload is an exact-width unsigned
primitive, an eligible nested binary schema, or
`ByteView(length_field)` whose length names an earlier visible exact-width
field,
anonymous record fields whose leaves are exact-width unsigned primitives,
length-bounded
`ByteView(length_field)` fields whose
length names an earlier visible exact-width field,
`ByteView(left_length - right_length)` fields whose operands both name earlier
visible exact-width fields, closed dispatch fields, or extension-tolerant
dispatch fields with earlier visible exact-width tag and length fields. Dispatch
payload forms may be exact-width visible primitive payloads, including
lowercase `uint...` spelling, or eligible nested binary schema
payloads named as earlier same-module binary schemas or public imported binary
schemas through written `use` paths. Those helpers
accept a schema-local visible
record, using ordinary `Int` fields for visible primitives, `ByteView` fields
for length-bounded payloads, `List<ByteView>` fields for repeated bounded
byte-view payloads, and `SchemaDispatchPayload<T>` for extension dispatch
payload fields, and return `Result<ByteChunk, EncodeError>` with field-order
output using each primitive's declared byte order, each supplied byte view's
bounded bytes, or a structured encode error. The
supported reserved-bit encode layout omits byte-aligned
`ReservedBits(width, value)` fields from the value record and writes their
declared fixed values. It also omits `ReservedBits(1, 0)` from the value
record when it immediately precedes `UInt31be`; it omits
`ReservedBits(width, value)` from the value record when it immediately
precedes `UInt8`, the positive width is not byte aligned, the value fits that
width, and the padded group fits in at most eight big-endian bytes. It writes
the declared reserved prefix, visible byte, and trailing zero padding in that
storage group;
supported packed
prefix layouts omit the reserved field and write the declared high bits with
the visible low-bit record field in the shared storage unit. Supported suffix
layouts omit the reserved field and write the visible high-bit record field
with the declared low reserved bits in the shared storage unit. Supported
middle layouts omit the reserved field and write both adjacent visible record
fields around the declared reserved bits in the shared storage unit. Supported
consecutive non-byte-aligned `UIntN` and `ReservedBits(width, value)` groups
omit every reserved field and write visible and declared reserved values in
declaration order in the shared storage unit. The closed
dispatch encode layout selects the payload width from the earlier visible tag
field and reports `schema.dispatch_unknown_tag` when no
tag matches. The extension dispatch encode layout writes `Known` selected
payloads, preserves matching unknown raw payload bytes, reports
`schema.dispatch_mismatch` for tag or variant disagreements, and reports
`schema.dispatch_length_mismatch` when the explicit length field differs from
the emitted payload byte count. The fixed-width unsigned big-endian and
little-endian read helpers return `Ok(Int)` when the bounded `ByteView`
contains enough bytes and the decoded unsigned value fits the helper width;
they return `Err(String)` for short views or values larger than the helper
width can represent, such as the 31-bit maximum check. The fixed-width
unsigned big-endian and little-endian write helpers return `Ok(ByteChunk)` for
values in range and `Err(String)` for negative values or values larger than
the helper width can encode.
`byte_count(value)` and `byte_offset(value)` accept non-negative integers.
The `*_to_int` helpers expose the stored integer value for ordinary source
logic and display.

### Standard Package Boundary

The implemented standard symbol table has this current pure-helper split.
This table records compiler-known runtime symbols, including compatibility
helpers, rather than the public schema application surface.

- public `std::prelude` functions with compiler type adapters: `byte`,
  `byte_to_int`, `byte_chunk`,
  `byte_chunk_count`, `byte_append`, `byte_chunk_from_hex`,
  `byte_chunk_to_visible_ascii_string`,
  `byte_chunk_from_visible_ascii_string`, `byte_take`, `byte_drop`,
  `byte_view`, `byte_view_to_chunk`, `byte_view_count`,
  `byte_view_take`, `byte_view_drop`, `byte_view_slice`,
  `byte_chunks_empty`, `byte_chunks_one`, `byte_chunks_append`,
  `byte_chunks_produce`,
  `byte_read_u8_be`,
  `byte_expect_fixed_u8_be`,
  `http2::frame::decode`,
  `http2::diagnostic::protocol_closed_with_pending`,
  `http2::diagnostic::protocol_partial_preface`,
  `http2::diagnostic::protocol_invalid_preface`,
  `http2::diagnostic::protocol_initial_peer_settings_required`,
  `http2::diagnostic::protocol_continuation_expected`,
  `http2::diagnostic::protocol_invalid_frame_kind`,
  `http2::diagnostic::protocol_invalid_stream_id`,
  `http2::diagnostic::protocol_invalid_payload_length`,
  `http2::diagnostic::protocol_invalid_window_update_increment`,
  `http2::diagnostic::protocol_invalid_request_header_list`,
  `http2::diagnostic::protocol_invalid_response_header_list`,
  `http2::diagnostic::protocol_content_length_mismatch`,
  `http2::diagnostic::protocol_invalid_priority_dependency`,
  `http2::diagnostic::protocol_stream_after_goaway`,
  `http2::diagnostic::peer_limit_frame_size_exceeded`,
  `http2::diagnostic::peer_limit_header_list_size_exceeded`,
  `http2::diagnostic::peer_limit_header_table_size_exceeded`,
  `http2::diagnostic::peer_limit_flow_control_window_exceeded`,
  `http2::diagnostic::peer_limit_concurrent_streams_exceeded`,
  `http2::diagnostic::peer_limit_settings_value_out_of_range`, `byte_read_u16_be`,
  `byte_read_u24_be`, `byte_read_u31_be`, `byte_read_u32_be`,
  `byte_read_u40_be`, `byte_read_u48_be`, `byte_read_u56_be`,
  `byte_read_u64_be`,
  `byte_read_u16_le`, `byte_read_u24_le`, `byte_read_u31_le`,
  `byte_read_u32_le`, `byte_read_u40_le`, `byte_read_u48_le`,
  `byte_read_u56_le`, `byte_read_u64_le`, `byte_write_u8_be`,
  `byte_write_u16_be`, `byte_write_u24_be`, `byte_write_u31_be`,
  `byte_write_u32_be`, `byte_write_u40_be`, `byte_write_u48_be`,
  `byte_write_u56_be`, `byte_write_u64_be`, `byte_write_u16_le`,
  `byte_write_u24_le`, `byte_write_u31_le`, `byte_write_u32_le`,
  `byte_write_u40_le`, `byte_write_u48_le`, `byte_write_u56_le`,
  `byte_write_u64_le`, `byte_count`, `byte_count_to_int`, `byte_offset`,
  `byte_offset_to_int`,
  `vec_len`, `vec_is_empty`, `vec_push`, `vec_concat`, `vec_map`,
  `vec_filter`, `vec_fold`, `vec_try_map`, `vec_try_map_with`,
  `list_nil`, `list_cons`, `list_is_empty`, `list_fold`, `list_reverse`,
  `list_map`, `list_filter`, `list_try_map`, `dict_get`, `dict_contains`,
  `dict_insert`, `dict_remove`, `dict_map`, `dict_map_with`, `dict_filter`,
  `dict_filter_with`, `dict_fold`, `dict_fold_with`, `dict_try_map`,
  `dict_try_map_with`, `option_map`, `option_and_then`, `option_unwrap_or`,
  `result_map`, `result_map_err`, `result_and_then`, `string_split_once`,
  `string_parse_int`, and `int_to_string`
- compatibility-only float operator adapters remain compiler-owned

The `http2::diagnostic::protocol_invalid_payload_length` helper is a Veln package function
and returns `Result<(), RuntimeDiagnostic>`, matching the source-visible
invalid-payload-length detail used by the HTTP/2 protocol-core fixed
payload-length examples, including `WINDOW_UPDATE`.

The package manifest exports `prelude.veln`; `compiler_support.veln` remains a
private module. The embedded distribution bundle contains every non-test Veln
source exactly once and excludes `*_test.veln` and `.test.veln` files.

The prelude also exports `WallTime` as the structural record shape
`{unix_seconds: Int, nanosecond: Int}`. This name is a type boundary for
`time::wall_time`; it is not an ADT and does not add a constructor or pattern.

The generic runtime diagnostic types are implemented by the private
`std::diagnostic` module. The prelude re-exports `RuntimeDiagnostic`,
`RuntimeDiagnosticDetail`, `RuntimeDiagnosticFieldPathSegment`,
`RuntimeByteDiagnosticFacts`, and `RuntimeBytePreview` as public type aliases,
so established source spelling remains available. HTTP/2 and HPACK protocol
facts use the source-visible inner types `Http2DiagnosticDetail` and
`HpackDiagnosticDetail`. `RuntimeDiagnosticDetail` contains those facts only
through `Http2Diagnostic(...)` and
`Http2HpackDiagnostic(...)`; the concrete protocol constructors belong
to the inner types.

The source-visible diagnostic constructor set includes
`ValueDiagnostic(...)` for projecting generated binary schema encode
value diagnostics from source-visible `RuntimeDiagnostic(...)` error values,
`Http2Diagnostic(ProtocolClosedWithPendingDiagnostic(...))` for projecting
`http2.protocol.closed_with_pending` failures,
`Http2Diagnostic(ProtocolPartialPrefaceDiagnostic(...))` for projecting
`http2.protocol.partial_preface` failures,
`Http2Diagnostic(ProtocolInvalidPrefaceDiagnostic(...))` for projecting
`http2.protocol.invalid_preface` failures,
`Http2Diagnostic(ProtocolInitialPeerSettingsRequiredDiagnostic(...))` for projecting
`http2.protocol.initial_peer_settings_required` failures,
`Http2Diagnostic(ProtocolContinuationExpectedDiagnostic(...))` for projecting
`http2.protocol.continuation_expected` failures,
`Http2Diagnostic(PeerLimitHeaderListSizeDiagnostic(...))` for projecting
`http2.peer_limit.header_list_size_exceeded` failures,
`Http2Diagnostic(PeerLimitHeaderTableSizeDiagnostic(...))` for projecting
`http2.peer_limit.header_table_size_exceeded` failures,
`Http2Diagnostic(PeerLimitConcurrentStreamsDiagnostic(...))` for projecting
`http2.peer_limit.concurrent_streams_exceeded` failures,
`Http2Diagnostic(PeerLimitSettingsValueDiagnostic(...))` for projecting
`http2.peer_limit.settings_value_out_of_range` failures,
`Http2Diagnostic(ProtocolInvalidFrameKindDiagnostic(...))` for projecting
`http2.protocol.invalid_frame_kind` failures from returned diagnostic values,
`Http2Diagnostic(ProtocolInvalidStreamIdDiagnostic(...))` for projecting
`http2.protocol.invalid_stream_id` failures from returned diagnostic values,
`Http2Diagnostic(ProtocolInvalidDataPaddingDiagnostic(...))` for projecting
`http2.protocol.invalid_data_padding` failures from returned diagnostic
values,
`Http2Diagnostic(PeerLimitFlowControlWindowDiagnostic(...))` for projecting
`http2.peer_limit.flow_control_window_exceeded` failures from returned
diagnostic values,
`Http2Diagnostic(ProtocolContentLengthMismatchDiagnostic(...))` for projecting
`http2.protocol.content_length_mismatch` failures from returned diagnostic
values,
`Http2Diagnostic(ProtocolInvalidRequestHeaderListDiagnostic(...))` for projecting
`http2.protocol.invalid_request_header_list` failures from returned diagnostic
values,
`Http2Diagnostic(ProtocolInvalidResponseHeaderListDiagnostic(...))` for projecting
`http2.protocol.invalid_response_header_list` failures from returned
diagnostic values,
`Http2Diagnostic(ProtocolInvalidWindowUpdateIncrementDiagnostic(...))` for
projecting `http2.protocol.invalid_window_update_increment` failures from
returned diagnostic values,
`Http2Diagnostic(ProtocolUnexpectedSettingsAckDiagnostic(...))` for projecting
`http2.protocol.unexpected_settings_ack` failures from returned diagnostic
values,
`Http2Diagnostic(ProtocolSettingsNotAllowedForEndpointDiagnostic(...))` for
projecting `http2.protocol.settings_not_allowed_for_endpoint` failures from
returned diagnostic values,
`Http2Diagnostic(ProtocolPriorityDependencyDiagnostic(...))` for projecting
`http2.protocol.invalid_priority_dependency` failures from returned diagnostic
values, and
`Http2Diagnostic(ProtocolStreamAfterGoawayDiagnostic(...))` for projecting
`http2.protocol.stream_after_goaway` failures from returned diagnostic values.
`http2::diagnostic::protocol_closed_with_pending(...)`,
`http2::diagnostic::protocol_partial_preface(...)`,
`http2::diagnostic::protocol_invalid_preface(...)`,
`http2::diagnostic::protocol_initial_peer_settings_required(...)`,
`http2::diagnostic::protocol_continuation_expected(...)`,
`http2::diagnostic::protocol_invalid_frame_kind(...)`,
`http2::diagnostic::protocol_invalid_stream_id(...)`,
`http2::diagnostic::protocol_invalid_data_padding(...)`,
`http2::diagnostic::protocol_invalid_window_update_increment(...)`,
`http2::diagnostic::protocol_content_length_mismatch(...)`,
`http2::diagnostic::protocol_unexpected_settings_ack(...)`,
`http2::diagnostic::protocol_settings_not_allowed_for_endpoint(...)`,
`http2::diagnostic::protocol_invalid_priority_dependency(...)`,
`http2::diagnostic::protocol_stream_after_goaway(...)`,
`http2::diagnostic::peer_limit_frame_size_exceeded(...)`,
`http2::diagnostic::peer_limit_header_list_size_exceeded(...)`,
`http2::diagnostic::peer_limit_header_table_size_exceeded(...)`,
`http2::diagnostic::peer_limit_flow_control_window_exceeded(...)`,
`http2::diagnostic::peer_limit_concurrent_streams_exceeded(...)`, and
`http2::diagnostic::peer_limit_settings_value_out_of_range(...)`,
`http2::diagnostic::protocol_invalid_request_header_list(...)`, and
`http2::diagnostic::protocol_invalid_response_header_list(...)` return these payloads
directly as `Result<(), RuntimeDiagnostic>`.

Use [Helper Signatures](#helper-signatures) for the implemented signature of
each helper and [Value Semantics](#value-semantics) for behavior. The embedded
source is ordinary Veln source in `std::prelude`. Its public declarations are
the helper admission and visibility boundary, while compiler adapters preserve
expected-type inference and diagnostics at user call sites. Helper bodies and
their reachable private functions lower through the ordinary function path.
Package source may call compiler-known prelude
runtime operations through the reserved `prelude_builtin` module, such as
`prelude_builtin::vec_fold(items, initial, f)`, to avoid spelling a runtime
operation like an ordinary recursive call to the helper being defined.
`vec_len` delegates to `prelude_builtin::vec_len` so the runtime can use the
host vec size directly. The vec traversal helpers use
`prelude_builtin::vec_fold`, and vec append support uses
`prelude_builtin::vec_push`; their step helpers are implementation details, and
this source placement does not expose or stabilize a public vec
representation. Byte hex decoding and byte slice helpers delegate
through `prelude_builtin::byte_chunk_from_hex`,
`prelude_builtin::byte_chunk_to_visible_ascii_string`,
`prelude_builtin::byte_take`, and `prelude_builtin::byte_drop` because text
decoding, visible ASCII conversion, and bounded slicing
currently cross the runtime container boundary. The `vec_fold` entry is
declared in the shared `prelude`
source and delegates to `prelude_builtin::vec_fold`. The list
helpers use the descriptor-backed `List<A>` constructors and pattern coverage;
their private step helpers are ordinary support source and do not expose a
public list representation beyond `Nil` and `Cons`. The dict helpers keep
using the existing prelude runtime operation through
`prelude_builtin::dict_get`, `prelude_builtin::dict_insert`, and
`prelude_builtin::dict_remove`; their public bare names remain ordinary package
function entry points, and `dict_contains` derives its result from the
builtin get operation. Private support functions such as
`vec_try_map_with_step` and `list_try_map_step` are ordinary support source and
are not public compiler adapter entries.

### Inference boundary inventory

The source package owns public declarations and their explicit binders; a
compiler descriptor does not make a same-spelled application declaration a
standard helper. The following inventory distinguishes ordinary schemes from
intentional contextual boundaries. Context-only does not mean that an unknown
payload can be replaced with Object, a host resource, or erased payload.

| Family and source owner | Export and type contract | Fact producer and consumers | Core/IR target and evidence |
| --- | --- | --- | --- |
| Option and Result transformations, `std::prelude` | Public map/chaining/default helpers have explicit ordinary binders; success and error remain independent | Ordinary checker instances; shared scheme kernel also supplies private and effect queries | Loaded source function/callback boundary, source-less authorized intrinsic; `prelude_schemes`, `prelude_option_schemes`, `prelude_result_schemes` |
| Vec and List payload operations, `std::prelude` | Public push/concat/cons/reverse/map/filter/fold/fallible helpers and their private workers have explicit binders | Ordinary argument/result constraints and accepted call instances; private worker inference and effect acceptance use the same declaration scheme | Source function or callback boundary, private intrinsic only where declared; `prelude_vec_schemes`, `prelude_list_schemes`, `prelude_map_schemes`, `prelude_fold_schemes`, `prelude_collection_schemes` |
| Dict payload operations, `std::prelude` | Public get/insert/remove and map/filter/fold/fallible variants have independent key/value, context, accumulator, and error binders as applicable | Ordinary instances retain all callback and container types; private workers carry callback/context in their state | Source function/callback boundary; `prelude_collection_schemes` and companion tests check declared workers and input preservation |
| Empty List producer, `std::prelude` | Public `list_nil<A>` owns an ordinary result-only binder | Ordinary call admission retains its selected instance; pending local initialization waits for an independent same-scope payload constraint | Standard source function or authorized source-less intrinsic; `prelude_query_boundaries` checks independent Int/String instances, pending completion and unresolved rejection |
| Unobserving queries, `std::prelude` | Public `vec_len`, `vec_is_empty`, `list_is_empty` and `dict_contains` retain contextual signatures rather than requiring an immediately selected ordinary instance | Contextual checker accepts known payloads and permits later same-scope local completion; completed locals supply lowering's concrete local types | Standard source functions or authorized source-less intrinsics; `prelude_query_boundaries` checks payloads, targets, later completion and unresolved rejection |
| Option/Result/List constructors, match, and postfix `?` | Compiler-owned ADT identities with contextual payload constraints; not ordinary helper schemes | Constructor constraints, checked scrutinee and try operand types; pattern and try lowering consume those payloads | Constructor/match/try Core nodes; ADT, match and try-operand regressions |
| Byte/string/numeric utilities, `std::prelude` | Public byte/chunk/view/count/offset and text utilities, plus private arithmetic support, have concrete payload contracts | Declared or fixed descriptor signatures, not generic payload defaults | Source functions and their fixed private intrinsics; byte/string companions and compiler adapter argument tests |
| Stream adapter forwards, `std::prelude` | Public forwards have concrete stream/input/action types and declared net/concurrency/time effects | Ordinary declared signatures and callback/effect checks | Source wrappers and net call boundaries; net companions and standard-library effect tests |
| Atomic state, `std::io_provider` | Public `state`/`update` are contextual facades preserving the nominal `State<T>`, callback context, replacement and result; not ordinary binder normalization | Owner-resolved state evidence and checked state allocation facts; private/effect queries preserve the same typed boundary | Standard source facade and private state callback adapter; `standard_library_effects::lowering_and_types::io_provider` and `io_provider.test.veln` |
| Private IO dispatch and resource adapters | Only standard owners can call the descriptor adapters; wrappers fix nominal effect/operation and resource ABI, supplying the result context | Contextual dispatch/state/resource signatures and wrapper/handler annotations | Private host adapters, not new public helpers; filesystem/IO integration and io-provider companion tests |
| Private network, filesystem, observation and metric adapters | Descriptor-owned fixed ABI; genuinely contextual results come from their wrapper/handler contract | Contextual host signatures and fixed argument checks, not generic inference defaults | Private host boundaries; standard-library effect tests and scoped Veln support plus real-host integration |
| Private HTTP/2 join adapter | Standard-package-only call returns `Result<T, JoinError>` with `std::net::IO` and `concurrency` | The task operand supplies `T`; result context does not choose it | Direct intrinsic call; semantic tests check argument-derived result typing, both effects and checked-core lowering |
| Effect-row forwarding utilities | Explicit effect-row schemes retain their existing supported result/callback contract; no implicit ordinary/effect-row joint inference is added | Existing explicit-call/row substitutions, callable selection and effect acceptance | Source calls/callback boundaries; generic scheme-alias and effect-row regressions |

For queries, `vec_len([])`, `list_is_empty(Nil)`, and
`dict_contains({}, "key")` lack the payload context required by their direct
empty arguments and are rejected. A local `items = []` may instead be observed
by `vec_len(items)` and subsequently completed as `Vec<Int>` or `Vec<String>`
by an independent same-scope constraint. The query result does not choose that
element type. Without a completing constraint the local remains an error, not
an erased accepted argument. The existing numeric-fallback and changing-capture
regressions also check this distinction through branches, aliases and deferred
captures with bounded work.

Names and values retain their existing selection rules. Bare/qualified names,
implicit imports, declaration aliases/re-exports, transparent local schemes,
and complete function-value selections preserve the selected declaration owner.
A local or foreign declaration cannot acquire private adapter authority by name.
Source-less descriptor fallback for a direct call does not promise the full
loaded package's function-value/export surface. Ordinary generic function
values in aggregates still need an admissible complete monotype; recovery
shapes do not certify a selected value. The scheme, scheme-alias, monotype-value,
source-less lookup and io-provider resolution tests cover these independent
contracts.

### Compiler-Support Source

The private `std::compiler_support` module contains
`load_source_text(path: Path) -> Result<String, FsError> effects [fs]`. It is
not a prelude export and receives the same-package implicit prelude import. It
exercises Veln source checking and JVM execution through `fs::read_to_string`.

### Diagnostics And Limits

When `vec_map` receives a callback whose return type is `Result`, the checker
reports the ordinary callback type mismatch and adds a repair hint to use
`vec_try_map` for fallible traversal.

The language specification does not promise asymptotic complexity, allocation
counts, representation identity, structural sharing, hashing, or tree-balancing
behavior for these helpers. Those are implementation details until a concrete
container representation is specified. Consumers should rely on value semantics,
source-order traversal, `Result` short-circuiting, diagnostics, and effect
behavior rather than timings or allocation counts.

## References

- Embedded helper declarations: `crates/veln-stdlib/veln/prelude.veln` and
  `crates/veln-stdlib/veln/bytes.veln`.
- Descriptor and lookup metadata: `crates/veln-sema/src/standard_symbols/` and
  `crates/veln-sema/src/source_less_lookup.rs`.
- The private HTTP/2 join semantic tests in
  `crates/veln-sema/src/tests/standard_library_effects/http2_join_adapter.rs`
  and its submodules check runtime task identity, checked Core result types,
  and effect inference. Rejection cases distinguish effects retained from
  admitted operands from effects excluded for rejected invocations. They
  also check that tentative binding completions do not affect later
  statements or retained effects.
  Run them with `bash scripts/agent-test -p veln-sema http2_join_adapter`.
