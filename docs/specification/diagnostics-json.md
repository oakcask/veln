---
role: specification
authority: normative
update-when: The `veln check --json` diagnostic schema, human `veln check` rendering, stable check detail fields, check diagnostic producers, executable check diagnostic evidence, or source-visible runtime diagnostic projection changes.
specification-coverage: usage=#usage; behavior=#diagnostic-families; limits=#limits
---

# Check JSON And Diagnostics

This page specifies the shared diagnostic envelope used by `veln check --json`
and by static failures from `run --json`. Test reports reuse the diagnostic
object shape within their own [test envelope](test-json.md).

## Usage

Run `veln check --json [INPUTS ...]` when a consumer needs structured analysis
diagnostics. The command emits one JSON object on stdout. Use
[commands.md](commands.md) for input discovery and exit behavior; use
[run-json.md](run-json.md) and [test-json.md](test-json.md) for completed
execution records.

## Envelope and common fields

The envelope has these fields:

| Field | Contract |
| --- | --- |
| `schema_version` | Number `1`. |
| `tool` | Object with string `name` and `version`. |
| `status` | `error` if any diagnostic has severity `error`; `partial` if there is no error and at least one `hole` diagnostic; otherwise `ok`. |
| `diagnostics` | Ordered array of diagnostic objects. |
| `summary` | Object with `diagnostic_count`, `by_severity`, and `by_kind`; each map counts the corresponding strings. |

Each diagnostic has non-null string fields `id`, `severity`, `kind`, and
`message`, plus `span`, `details`, and `related`. `span` is `null` for a
spanless diagnostic or an object with `file`, `start`, and `end`. `file` is
the source path. Each position has one-based `line` and Unicode-scalar
`column`, and zero-based byte `offset`; the end position is exclusive.
`details` is the producer's JSON
value and may be `null`. `related` is always an array of producer-supplied
JSON values.

The primary message names the failed fact at its reported span. Causes,
provenance, repair hints, and other locations belong in `related` or
structured `details`. Producers omit detail keys when the fact is unavailable;
consumers must preserve diagnostic and related-note order.

## Diagnostic families

A known expression form outside the module immutable value finite-data
language reports `value.module_initializer_unsupported` at the smallest
unsupported expression. Its details contain `phase: "type_check"` and the
declaration `name`. Its first related entry has kind
`module_value_declaration` and the complete declaration span. Its second has
kind `permitted_initializers`, has no span, and names the admitted categories.
When a call has a callee that is not a name path, the complete call is the
smallest unsupported expression.
When a name path selects a compiler-known effect operation, the complete call
is unsupported, including when it occurs inside an otherwise admitted
constructor payload.
Unresolved names and call targets retain `name.unresolved`, and a constructor
with the wrong payload arity retains `core.constructor_arity_mismatch`; these
failures do not add `value.module_initializer_unsupported`.

Passing an observation token to `time::cancel` reports `type.mismatch` at the
token argument. The message is `` expected `CancelOwner`, but found `CancelToken` ``.
Its JSON details contain `phase: "type"`, `constraint: "call_argument"`,
`expected_type: "CancelOwner"`, and `actual_type: "CancelToken"`. This is a
static argument failure, not an observer-only runtime permission failure. The
[time boundary](effects.md#network-and-time-boundary-calls) owns the capability
contract. The checked
`examples/specification/check/cancellation-token-authority-human/` and
`examples/specification/check/cancellation-token-authority-json/` examples fix
the primary span and diagnostic projection.

The [explicit numeric conversions](standard-library-numeric-constants.md) use
ordinary call and assignment diagnostics. Passing a `Float` to
`float::from_int` or an `Int` to `int::from_float` reports `type.mismatch` at
the argument with `constraint: "call_argument"`. Assigning the checked
`Option<Int>` result of `int::from_float` to an `Int` binding reports
`type.mismatch` at the initializer with `constraint: "assignable"`.

A function type binder that shadows a visible type reports
`name.type_parameter_shadow` at the binder. Its details identify the
`name_resolution` phase, `function_type_parameter` boundary, binder `name`,
zero-based declaration-order `ordinal`, and `shadowed_kind` as either
`builtin_type` or `visible_type`.
When source context exists, `related` contains a
`shadowed_type_declaration` entry with that declaration's span. If multiple
unqualified imported aliases expose the same terminal type identity, changing
their declaration or source-discovery order does not change the declaration
selected for that related entry. Only imports owned by the binder declaration's
package and module participate; a same-spelled module in another package does
not produce this diagnostic. When the binder spelling names both a
compiler-owned descriptor and a visible source declaration, `shadowed_kind`
remains `builtin_type` and the source declaration remains in `related`. The
checked [`human`](../../examples/specification/check/generic-function-semantic-binders-human/)
and
[`JSON`](../../examples/specification/check/generic-function-semantic-binders-json/)
cases fix the rendered and structured forms, including an unbound binder name
outside its owning declaration remaining `name.unresolved`. The result is
unchanged when another analyzed source contains an inaccessible generic
declaration whose binder has the same spelling. The same cases also fix
qualified function-annotation failures: a missing final type, or a private
final type that is not available through exact test-companion access, reports
`name.unresolved`, and `details.symbol` retains the complete written type path.
A qualified path rooted at the declaration's own binder, such as `T::Leaf`,
also reports `name.unresolved` for the complete path. Applying type arguments
to that binder, as in `T<Int>`, instead reports `type.invalid_annotation` over
the application with the zero-arity mismatch in its message. These outcomes
apply in parameter, result, and local body annotations.

Schema-reference validation resolves an owning function's rigid binders before
it searches the schema namespace. The same spelling in an ADT payload remains
unresolved because the ADT does not own that binder. A qualified type path must
resolve its written qualifier before a compiler-known final type can be
selected; an unrelated qualifier does not make a built-in type visible. When a
binder shadows a compiler-owned descriptor that also has a visible source
declaration, the diagnostic keeps `builtin_type` in `shadowed_kind` and includes
the source declaration in `related`. This classification applies to the
complete compiler descriptor registry, including descriptors that are not
opaque. The checked
[`generic semantic gap human`](../../examples/specification/check/generic-function-semantic-gap-human/)
and
[`generic semantic gap JSON`](../../examples/specification/check/generic-function-semantic-gap-json/)
cases fix these rendered and structured outcomes.

A joint declaration, transparent local alias, or public scheme alias call with a complete explicit
ordinary list reports a wrong type-argument count with `type.type_argument_count` at the type-applied
callee and relates the owning declaration. A wrong value-argument count reports
`core.call_arity_mismatch` at the call. An incompatible value, callback, or row
upper bound reports `type.mismatch` at the failed argument; an incompatible
result context reports it at the call. The primary message names the compared
types, not binder history or repair advice. Related entries retain explicit
instantiation and ordinary binder provenance. An `effect_parameter_declaration`
entry names the row and spans its declaration binder list. For an argument
mismatch after row solving, `effect_row_bound` entries identify arguments that
supplied non-empty row lower bounds. Internal call-row names are not rendered.
Rejected calls do not create a missing-effect diagnostic from their tentative
callee effects. Independent argument errors and effects remain observable.
The checked [`joint human`](../../examples/specification/check/generic-explicit-joint-calls-human/)
and [`joint JSON`](../../examples/specification/check/generic-explicit-joint-calls-json/)
examples cover these facts and related locations.

A result annotation that rejects an otherwise compatible explicit joint call
reports the same `type.mismatch` at the call, with `constraint: "call_result"`.
For example, `let bad: String = kept<Float>(xs)` reports expected `String` and
actual `Vec<Float>` when `kept` returns `Vec<T>`. Related notes identify the
explicit instantiation and the original effect-row and ordinary binders, even
through a public or transparent local alias. Under the
[type rollback rules](types.md#explicit-types-with-an-inferred-effect-row), the
rejected call cannot cause extra mismatches at a later `Vec<Int>` use of the
previously incomplete `xs`, or at an omitted ordinary sibling call using its
subsequent `Int` shape. Independent invocation and argument effects can still
report `effect.missing_public`, with the private wrapper call in related
context; the rejected call's effects cannot. The result-rejection
[`human`](../../examples/specification/check/generic-joint-public-rejected-results-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-rejected-results-json/)
examples corroborate the primary mismatch, binder notes, absence of derivative
mismatches, and retained effect provenance in both operand orders and separate
statements.

For monomorphic consumers, ordinary-only generic consumers, and joint consumers
with a complete explicit ordinary list, a nested explicit joint call's result
is constrained by known consumer parameters. When that result conflicts with a
known parameter, `type.mismatch` spans the nested call, not the consumer or an
enclosing `begin` block. Its details retain `constraint: "call_result"` and
`expected_type_source: "declared_parameter"`, even if the consumer is rejected.
The result is unchanged by a pure or effectful consumer, or by wrapping the
argument in parentheses or a `begin` block. This diagnostic boundary also
holds when ordinary type inference for the consumer fails, an explicit type
argument is unresolved, or its value-argument count is wrong. A supplied argument
corresponding to a known fixed parameter still receives that parameter's result
constraint, including structure supplied by an independently resolved explicit
type argument. Another unresolved type argument, or an unresolved nested part,
does not erase that known structure. An extra argument has no parameter context;
unresolved ordinary binders and rejected inferred substitutions do not provide
one under the [inference rules](types.md#inference-rules).
Related entries retain the nested call's explicit instantiation and original
ordinary and effect-row binders.
The [effect rules](effects.md#effect-labels) determine whether a public caller
also reports `effect.missing_public`: rejected inner and outer invocation
effects do not cause it, but independent argument-evaluation effects can.
The result-context [`JSON`](../../examples/specification/check/generic-joint-public-result-contexts-json/)
and [`human`](../../examples/specification/check/generic-joint-public-result-contexts-human/)
examples corroborate the call span, detail fields, binder notes, and effect
provenance through public chains and transparent local aliases, including
ordinary-inference failure and too many or too few value arguments. Accepted
calls retain both inner and outer invocation-effect requirements; rejected
calls retain only legitimate argument-evaluation effects.
With a complete explicit ordinary list, those written types also determine the
known prefix of a joint scheme consumer with invalid arity. The scheme-arity
[`JSON`](../../examples/specification/check/generic-joint-public-scheme-arity-json/)
and [`human`](../../examples/specification/check/generic-joint-public-scheme-arity-human/)
examples corroborate the nested call span and binder notes alongside the outer
arity diagnostic, without using the rejected consumer's row solution.
The unresolved-consumer
[`JSON`](../../examples/specification/check/generic-joint-public-unresolved-consumer-json/)
and [`human`](../../examples/specification/check/generic-joint-public-unresolved-consumer-human/)
examples show `name.unresolved` at `Missing` in a written `<String, Missing>`
list alongside the inner call's result mismatch and binder notes. The resolved
`String` still supplies the outer `T` parameter's result constraint; failure to
resolve the other binder does not remove it. Only the independent argument's
`fs` effect causes a public-effect diagnostic, not the rejected invocations'
`stdio` or `net`. They contrast a wrong ordinary-type-list length and an invalid
type annotation or unavailable refinement base, which exit before parameter checking:
there is no nested result mismatch, and the independently valid nested call
still requires its invocation effect.

An unsupported joint consumer with an omitted ordinary list is outside this
parameter-context guarantee, even for a fixed parameter type. It reports
`type.explicit_type_arguments` and checks its arguments independently under the
[inference rules](types.md#inference-rules). The omitted-consumer
[`JSON`](../../examples/specification/check/generic-joint-public-omitted-consumer-json/)
and [`human`](../../examples/specification/check/generic-joint-public-omitted-consumer-human/)
examples report no nested `call_result` mismatch: the accepted inner call's
`stdio` remains required, but the rejected consumer's `net` does not. The
explicit-consumer
[`JSON`](../../examples/specification/check/generic-joint-public-explicit-consumer-json/)
and [`human`](../../examples/specification/check/generic-joint-public-explicit-consumer-human/)
controls report the nested `call_result` mismatch with binder notes and neither
invocation's missing-effect diagnostic.

A monomorphic indirect call does not instantiate ordinary type binders. If its
parameter retains one declaration's rigid `T`, an argument with a different
declaration's same-spelled rigid `T` cannot satisfy it. The resulting
`type.mismatch` stays at the failed argument and renders the source spelling on both sides. Its first
related entry has kind `expected_rigid_type_parameter`, identifies the expected
parameter's owning function, and spans the callee binder. Its second entry has
kind `actual_rigid_type_parameter`, identifies the actual parameter's owning
function, and spans the caller binder. This order is deterministic, and neither
entry exposes the internal rigid identity. When the callee is selected through
a transparent function alias, the expected entry still identifies and spans
the original function's binder. The focused semantic coverage checks both
local callable bindings and transparent function aliases, including messages
and exact binder spans. By contrast, an
[inferred direct call](types.md#inferred-generic-direct-calls) can substitute
the caller's rigid parameter for the callee's binder. For example, a direct
`identity(value)` inside `helper<T>(value: T) -> T` succeeds without equating
the two declarations' binder identities. The checked generic-binder human and
JSON cases confirm that this direct-call pattern has no argument mismatch.

A rejected generic function-body result, such as returning `0` where `T` is
required, keeps `type.mismatch` at the failed value expression. For an empty
body or one ending in a statement, the implicit `()` mismatch instead spans the
whole function. Its details retain `actual_type_source: "implicit_unit"` and
function node IDs. In both cases, the `expected_rigid_type_parameter` related
note identifies the function that declares the expected `T` and spans that
binder. A concrete-only operand check,
such as `value + 1` in a body or `result % 2` in an executable contract, keeps
its mismatch at the failed operand. When the actual operand is rigid `T`, its
`actual_rigid_type_parameter` note identifies and spans that type's binder.
The primary message and `expected_type` / `actual_type` details retain the
required and actual source-visible types. Binder provenance belongs in related
notes, not the primary message.

Call-argument mismatches also carry provenance when only one compared type is
rigid. Passing `Int` through a monomorphic callable whose parameter retains
the callee's rigid `T` adds only `expected_rigid_type_parameter` for the callee
binder. Passing a rigid `T` to
an `Int` parameter adds only `actual_rigid_type_parameter` for the argument
type's binder. The primary span remains the failed argument.

These notes follow the declaration-owned types used in the comparison, not a
lookup by the spelling `T` or by the function currently being checked. If a
call result supplies the invalid operand, the note points to the return type's
original binder. A concrete caller does not specialize the definition. Existing
related notes are retained; each applicable binder-side note appears once,
with expected-side provenance before actual-side provenance. The notes expose
neither rigid identities nor transient inference identifiers. Ordinary type
mismatches do not acquire unrelated binder notes, even inside a generic
function, and correct rigid returns remain accepted. The checked
[`rigid-body human`](../../examples/specification/check/generic-rigid-body-context-human/)
and
[`rigid-body JSON`](../../examples/specification/check/generic-rigid-body-context-json/)
cases fix these messages, required types, primary spans, and exact binder spans.

The focused semantic and scaling coverage is in
[`generic_function_semantic_binders.rs`](../../crates/veln-sema/src/tests/generic_function_semantic_binders.rs)
and
[`generic_function_semantic_diagnostics.rs`](../../crates/veln-sema/src/tests/generic_function_semantic_diagnostics.rs),
with binder-provenance, original-owner, related-note preservation, and bounded
identity-lookup coverage in
[`generic_function_semantic_rigid_diagnostics.rs`](../../crates/veln-sema/src/tests/generic_function_semantic_rigid_diagnostics.rs).

For [explicit generic direct calls](types.md#explicit-generic-direct-calls),
`type.type_argument_count` reports the expected and supplied counts at the
applied callee. Its details include `expected_type_argument_count`, and a
`generic_declaration` related note identifies the declaration and required
count. Unsupported direct-call boundaries report `type.explicit_type_arguments`
at that callee with the same declaration context. A type-changing recursive
call reports `type.polymorphic_recursion` at the changing type argument and
relates the selected generic declaration. The same locations and related-note
rules apply when an import path or module import alias selects a declaration in
another module or source-loaded dependency package. Related declaration and binder spans
refer to that declaration's source file, not a caller-local namesake.

A type-changing recursive call in a numeric operand's block prefix retains this
same diagnostic through public and transparent local scheme aliases. The
[type rules](types.md#explicit-types-with-an-inferred-effect-row) discard its
tentative local completion; it must not cause extra `type.mismatch` diagnostics
at a later compatible annotation or inferred operand call. The recursive-prefix
[`human`](../../examples/specification/check/generic-joint-public-numeric-recursive-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-numeric-recursive-json/)
examples check the changing type-argument spans and original declaration notes
without mismatches from discarded completion, in both operand orders.

For [generic monotype function-value selection](types.md#generic-declarations-as-monomorphic-function-values),
`type.mismatch` reports that the generic function cannot satisfy the expected
function type at the declaration reference. An undetermined ordinary binder
reports `type.generic_ambiguity` at that reference. Related notes appear in
order: `generic_declaration` identifies the resolved owner,
`type_parameter_declaration` identifies each binder, and
`generic_function_context` identifies the origin of the expected monotype.
Imported references retain the selected declaration's source locations. A
later incompatible call to an already selected value uses the ordinary
argument mismatch, not a fresh generic instantiation. The checked
[`human`](../../examples/specification/check/generic-monotype-function-values-human/)
and [`JSON`](../../examples/specification/check/generic-monotype-function-values-json/)
cases fix primary spans, expected-type messages, and related-note locations.

An otherwise type-compatible selection that changes the caller's rigid
instance within its recursive group instead reports
`type.polymorphic_recursion` at the function reference. Its
`generic_declaration` related note identifies the original declaration.
The recursive-admission
[`human`](../../examples/specification/check/generic-joint-public-recursive-admission-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-recursive-admission-json/)
examples contrast this reference span with an explicit recursive call's
changing type-argument span. They also observe the
[effect separation](effects.md#effect-labels): rejecting a selection inside an
argument block preserves independent effects and later valid completion, but
adds no missing-effect diagnostic for the rejected enclosing invocation.
A recursive target rejected before parameter checking does not impose its
fixed parameter on the nested argument call; that independently accepted call
retains its own effect requirements. An unresolved explicit ordinary type name
does not bypass this early rejection. In a source function, it adds
`name.unresolved` at that type name alongside `type.polymorphic_recursion`,
without a fabricated nested call-result mismatch. The recursive-admission
examples retain both `stdio` from the accepted nested invocation and `fs` from
its argument evaluation.

An expected callable with a remaining effect-row tail is not a complete
monotype selection context, even when all ordinary types are fixed. This
includes an enclosing rigid row tail. The reference reports
`type.generic_ambiguity` with `generic function value requires a complete
monomorphic function type` and a `generic_declaration` related note. A
concrete incompatible expected type instead reports `type.mismatch` with the
selection provenance above. A valid tail after either rejected initializer
does not admit an enclosing joint invocation or produce missing-effect
diagnostics from that invocation. Independent evaluation effects and later
valid calls retain their own effect requirements. The function-selection
[`human`](../../examples/specification/check/generic-joint-public-function-selection-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-function-selection-json/)
examples corroborate the reference spans, related notes, effect separation,
and later local-type outcomes, with complete-selection controls.

[Local scheme alias](types.md#local-generic-function-scheme-aliases) calls use the
same explicit-count, argument-mismatch, bound-conflict, and recursive-instance
diagnostics as their owning declaration. Related notes identify the original
owner and binders, not a fresh declaration named after the local alias.
`type.explicit_type_arguments` reports `monomorphic value does not accept type
arguments` at an applied monomorphic local or parameter. A retained annotation
origin appears as a `type_origin` note. An ordinary-only scheme alias used
without a complete expected function type outside a transparent alias initializer reports
`type.generic_ambiguity` at the reference, with its `generic_declaration` note.
An incorrect value-argument count reports `core.call_arity_mismatch` at the alias
call, with `details.facts.expected_argument_count`,
`details.facts.actual_argument_count`, and the generic declaration note.
Rejected calls do not publish tentative instance types or complete related
locals. The checked
[`human`](../../examples/specification/check/generic-local-scheme-aliases-human/)
and [`JSON`](../../examples/specification/check/generic-local-scheme-aliases-json/)
examples pin primary failures, argument positions, declaration and binder notes,
competing bound locations, and the monotype origin.

A joint declaration, transparent local alias, or public scheme alias called
without its ordinary type list reports
`type.explicit_type_arguments` at the callee with the primary message
`this function requires explicit ordinary type arguments`. A joint alias
reference used as a function value outside a transparent initializer reports
the same identifier at the reference with `joint generic function value
requires an explicit call`. This value-selection rejection also applies to a
joint declaration reference whose unchanged callable shape fits the complete
expected monotype because its binders are unused. An annotated initializer does not
turn that reference into an accepted monomorphic value. Both call and
value-selection failures relate the original `generic_declaration`.
The checked [`joint alias human`](../../examples/specification/check/generic-joint-local-explicit-aliases-human/)
and [`JSON`](../../examples/specification/check/generic-joint-local-explicit-aliases-json/)
examples cover these failures, original binders, and rejected-instance isolation.
The [`joint public human`](../../examples/specification/check/generic-joint-public-explicit-aliases-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-explicit-aliases-json/)
examples check the same diagnostics through public chains. Count notes select
the terminal declaration; parameter, ordinary-binder, row-binder, and row-bound
notes retain that owner and the contributing call arguments, not a new alias binder.

The omitted-call rejection also applies when neither ordinary nor row binders
appear in the value signature. Its `details.expected_type_argument_count`
records the ordinary binder count, and its `generic_declaration` note identifies
the terminal declaration through dependency re-exports. Under the
[effect rules](effects.md#effect-labels), that rejected callee does not cause
`effect.missing_public` at a public caller of a private wrapper. Independently
evaluated argument effects can still cause that diagnostic, with the wrapper
call as related provenance. The omitted-call
[`human`](../../examples/specification/check/generic-joint-public-omitted-effects-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-omitted-effects-json/)
examples corroborate the rejection span, owning declaration note, and public
effect provenance for direct declarations and dependency re-exports, with
accepted explicit calls as controls.

Nested argument failures retain their own diagnostic locations. An ordinary type
mismatch in a `match` arm reports `type.mismatch` at the incompatible arm
expression. An incompatible constructor payload pattern reports `type.mismatch`
at that payload, with `constraint: "constructor_payload_pattern"`. A duplicate
payload binding or one that shadows the built-in `callsite` keeps
`name.duplicate` or `name.callsite_shadow` at the binding, with the original
binding or modifier in related context. A nested joint call reports an omitted
ordinary list at its callee, a wrong explicit count at its type-applied callee,
or an unresolved explicit type at that type name. A fixed declared result type or a valid enclosing block tail does not
suppress that failure. Under the [argument rejection rules](types.md#explicit-types-with-an-inferred-effect-row),
neither the inner nor the outer rejected invocation causes an additional
`effect.missing_public`. Independent argument effects still do, with the
private-wrapper call as related provenance. Accepted inner and outer calls
retain their effect requirements. The argument-admission
[`human`](../../examples/specification/check/generic-joint-public-argument-admission-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-argument-admission-json/)
examples corroborate the primary spans, original-declaration notes, and effect
provenance through bare calls and blocks containing initializers or non-tail
statements. The scoped-admission
[`human`](../../examples/specification/check/generic-joint-public-scoped-admission-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-scoped-admission-json/)
examples corroborate constructor payload and binding failures, unsupported
joint value selection through declarations and aliases, and the separation
of their diagnostics from public effect requirements. Accepted calls under
arm-local refinements retain `effect.missing_public` for undeclared invocation
effects; rejecting an enclosing argument does not add that diagnostic for
the rejected callee.

The same rejection rules apply when an argument block contains a failed
ordinary-only monotype selection, field access, result propagation, deferred
computation, `let` pattern, or value or call-target lookup. A successful block
tail does not suppress the original failure or publish tentative local
completion. The diagnostics retain these boundaries:

| Failed argument operation | Primary diagnostic and span | Related context |
| --- | --- | --- |
| Selecting `identity<T>(value: T) -> T` as `fn(Int) -> String` | `type.mismatch` at the function reference | Original declaration and binder, expected monotype, and enclosing explicit instantiation. |
| Reading `{present: 0}.missing` | `type.field_missing` at `missing` | `field_base` at the base expression. |
| Propagating `1?` | `type.mismatch` at the propagation expression, expecting `Result<unknown, unknown>` rather than `Int` | Enclosing explicit instantiation and its original binders. |
| Decomposing `{present: 0}` with `let {missing: value}` | `type.field_missing` at the missing pattern field | No field-access base note. |
| Returning `42` from a deferred block | `defer.non_unit` at the non-Unit result | `repair_hint` at the deferred body; the hint remains a related note in human output. |
| Registering another `defer` inside a deferred computation, including through a nested block or branch | `defer.nested` at the nested registration | `repair_hint` identifying where to move the registration. |
| Using `?` inside a deferred computation | `defer.propagation` at the `?` token | `repair_hint` to handle the result inside the deferred computation. |
| Leaving `let pending = []` unresolved when its block ends | `type.local_inference_incomplete` at the local binding | `repair_hint` to add an annotation or a constraining use. |
| Leaving `let pending = None` unresolved when its block ends | `type.inference_ambiguous` at the constructor | No related context for this ambiguous constructor. |
| Repeating a record literal field name | One `name.duplicate` at each repeated field name | `duplicate_origin` at the first field with that name. |
| Using a literal in a `let` pattern, including inside a record or constructor | `pattern.refutable_let` at the offending literal | `let_pattern` with the supported pattern forms. |
| Reading an unresolved value in an initializer | `name.unresolved` at the reference, with `details.namespace: "value"` | No additional binder or instantiation notes for the failed lookup. |
| Calling a missing or inaccessible named target in an initializer or non-tail statement | `name.unresolved` at the callee, with `details.namespace: "call_target"` | No additional binder or instantiation notes for the failed lookup. |
| Calling an ambiguous bare imported target | `name.ambiguous` at the callee | One `import_candidate` note per contributing import, with its qualified spelling. |
| Calling a field with method syntax, such as `record.callback(value)` | `type.method_call` at `callback` | A `call_style` note at the call recommends a named function call with an explicit receiver. |

The call-target and method-syntax failures also reject the enclosing
argument when its block has an otherwise compatible tail. Independent
callee-base and argument diagnostics remain visible. For example,
`record.callback(missing(value))` retains both `type.method_call` and
`name.unresolved`. Independent evaluation effects and later accepted calls can
still require `effect.missing_public`, with private-wrapper call provenance;
neither rejected invocation adds its own effects. The call-admission
[`human`](../../examples/specification/check/generic-joint-public-call-admission-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-call-admission-json/)
examples corroborate the call-target spans, import candidates, method repair
notes, and public-effect provenance. The
[`semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/call_admission.rs)
also check nested operand diagnostics and effects from evaluating a method's
base expression.

When written imports and the implicit prelude provide the same bare call
name, `name.ambiguous` retains one `import_candidate` note for each candidate,
including `std::prelude` with its `prelude::` spelling. A matching prelude
signature does not suppress the ambiguity or admit the enclosing invocation.
Independent argument effects and a later accepted call still appear in
`details.inferred_effects`; rejected invocation effects do not. The
prelude-admission
[`human`](../../examples/specification/check/generic-joint-public-prelude-admission-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-prelude-admission-json/)
examples corroborate the bare-name primary span, all three candidate notes,
and private-wrapper effect provenance.

Impossible, redundant, and non-exhaustive matches inside arguments retain
`type.match_impossible_variant`, `type.match_redundant_arm`, and
`type.match_non_exhaustive`, respectively, with their existing spans and related
context. Non-exhaustive matching is still diagnosed for a block-valued scrutinee
that cannot establish a stable refinement place. These failures do not require
the rejected consumer's invocation effects. Independent argument effects and
later valid instances can still require `effect.missing_public` through the
private wrapper. With an otherwise compatible block tail, a non-Unit deferred
result, unsupported `let` literal, or unresolved initializer retains its original
diagnostic without an additional type error from the recovery result.
The producer-admission
[`human`](../../examples/specification/check/generic-joint-public-admission-producers-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-admission-producers-json/)
examples also corroborate static failures whose recovery types could fit the
argument:

- A literal zero remainder divisor reports `type.remainder_by_zero` at the divisor.
- An out-of-range literal shift count reports `type.invalid_shift_count` at the count.
- An incompatible enclosing `Result` error type reports `type.mismatch` at the `?` expression.
- A malformed wildcard annotation reports `type.invalid_annotation` at the `let` statement.
- A context-free discarded `None` reports `type.inference_ambiguous` at the constructor.

None of these failures adds a missing-effect diagnostic for the rejected
invocation. Independent argument evaluation and later valid calls can still
require public effects, with the private-wrapper call in related context.
Argument admission does not reissue these diagnostics. A rejected enclosing
call does not complete an outer local; a later valid instance can
complete it with a different type and require that later callee's effects.

A [constant zero `Int` divisor](types.md#constant-integer-divisor-admission)
remains an error at the divisor even when an annotation supplies the expected
type of a result that depends on it. This includes saving a private call's
refused result in an annotated local or annotating the result of `encode`
followed by `?` when the encoder's operand was rejected. Under the
[private inference rules](types.md#inference-rules), the recovery type does not
cause a mismatch with an independently inferred parameter type. The
checks in `examples/specification/check/integer-zero-divisor-value-recovery/`
and `examples/specification/check/integer-zero-divisor-required-inputs/`
corroborate these diagnostic boundaries. If an omitted private return
or a comparison depends on the refused result, it cannot create a new type
conflict with independent argument evidence. A private function can still
have a written return type or an independently inferred result. A caller that
expects an incompatible type still reports a mismatch in those cases. A
[provisional recursive return](types.md#inference-rules) does not cause a
caller mismatch if rechecking finds a zero-divisor refusal in an evaluation
required by the return. If the dividend's `Int` evidence depends solely on a
withdrawn return candidate, the affected private signature can instead report
`type.private_inference_incomplete`, without `type.division_by_zero` at that
operator. With independent `Int` evidence, the divisor diagnostic remains.
For example, if a `defer` inside a `begin` block
calls a helper that divides by constant zero, the error remains at the
helper's divisor. Saving and later reading the dependent block result does
not move the error to the caller or add a missing-effect error there. The
JSON check in
`examples/specification/check/integer-zero-divisor-private-recovery-publication/`
covers a saved recursive result used as an explicit generic argument. The
human check in `examples/specification/check/integer-zero-divisor-private-return-scoping-human/`
contrasts the divisor error with mismatches at callers whose results do not
depend on the refusal. It reports no missing `time` effect for the invocation
that needs the refused return. The same refusal boundary applies when a
[handler construction or operation argument is refused](effects.md#refused-effect-arguments)
even if its block tail or independent branch has the expected type.

Semantic annotation failures retain their original diagnostics even when the
annotation parses and its recovered type or the block tail fits the argument.
An `Int::Bogus` annotation reports `type.variant_refinement_base` at the
annotation, with the non-ADT provider explanation in a related note. A
schema-only width type in an ordinary local annotation, including nested
`Vec<UInt8>`, retains `schema.exact_width_primitive`. Wildcard bindings do not
suppress these failures. Argument checking does not repeat an annotation
diagnostic already emitted for the owning source.

Conversely, a valid function-type annotation whose nominal effect resolves to
the callback's declared effect does not produce a type or refinement diagnostic.
An imported effect label remains an effect label, not a qualified type path.
The [nominal annotation rules](effects.md#effect-labels) preserve an accepted
enclosing invocation's effects through private wrappers. If a public caller
declares only the callback's nominal effect but omits the enclosing invocation's
`stdio`, `effect.missing_public` spans that public declaration. Its
`details.inferred_effects` includes both the nominal owner-qualified effect and
`stdio`; an `effect_provenance` note identifies the wrapper call. Declaring both
effects adds no diagnostic. The nominal-annotation
[`human`](../../examples/specification/check/generic-joint-public-nominal-annotations-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-nominal-annotations-json/)
examples corroborate these outcomes for local and imported nominal effects,
including calls through public and transparent local schemes.

A legal qualified generic annotation inside an argument block, such as
`api::Item<Int>`, likewise adds no annotation diagnostic and does not suppress
`effect.missing_public` for the enclosing invocation. An unresolved explicit
type argument in a compiler-known typed call such as
`channel::bounded<Missing>(1)` instead reports `name.unresolved` at `Missing`.
A nested `fn() -> Int effects [Missing]` type argument reports `effect.unknown`
at `Missing`, and an unbound `...E` reports `effect.row_unbound` at the complete
tail. These effect/row diagnostics identify `boundary: "explicit_type_argument"`
and use the caller's scope, just as a source-generic explicit argument does.
The annotation-selection
[`human`](../../examples/specification/check/generic-joint-public-annotation-selection-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-annotation-selection-json/)
examples retain those primary spans and the independent clean-field parameter
constraint. An invalid typed-call annotation does not add an enclosing
invocation's missing-effect diagnostic or a later mismatch derived only from that invocation's rolled-back local completion.
Independent argument-evaluation effects remain required. The admission-boundary
[`human`](../../examples/specification/check/generic-joint-public-admission-boundaries-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-admission-boundaries-json/)
examples check these annotation outcomes and rejected-result recovery through
private parameters, locals, and wrappers.

The same diagnostic boundary follows a rejected selected value through `begin`,
`if`, and `match` results under the
[selected-value rules](types.md#inference-rules).
An unsupported joint function value still reports `type.explicit_type_arguments`
at the original declaration reference, with a `generic_declaration` note for
its owner. An unresolved explicit type argument still reports `name.unresolved`
at that type name. Neither recovery path adds a `type.mismatch` merely because
an independent caller or clean sibling field supplies `String` to a private
signature. It also adds no `effect.missing_public` for the rejected invocation.
The selected-transport
[`human`](../../examples/specification/check/generic-joint-public-selected-transport-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-selected-transport-json/)
examples check the original refusals and absence of these derived diagnostics.

Collections, constructor payloads, and payloads saved in annotated or
unannotated locals preserve this diagnostic boundary. Extracting a refused
callback through a projection or pattern and invoking it does not add a mismatch
at an independent string caller or a public-effect error from that callback's
recovery signature. Independent initializer effects and a clean payload's
invocation effects still produce their own `effect.missing_public`, with the
private wrapper call in related context. The aggregate-provenance
[`human`](../../examples/specification/check/generic-joint-public-aggregate-provenance-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-aggregate-provenance-json/)
examples check the original joint-value refusals without derivative diagnostics.
The saved-payload
[`human`](../../examples/specification/check/generic-joint-public-concrete-payload-locals-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-concrete-payload-locals-json/)
examples distinguish those refused effects from independent `fs` and clean
payload `db` requirements.

Function-type annotations validate effect labels even when a pure value is
assignable to their written effect set. Unknown or inaccessible labels report
`effect.unknown` at the effect path. An unbound row reports
`effect.row_unbound` at the complete `...Name` tail. Local annotations identify
`boundary: "local_type"`; function types nested in explicit ordinary type
arguments identify `boundary: "explicit_type_argument"`. Both preserve
independent argument diagnostics but add no missing-public-effect diagnostic
for the rejected invocation. Invalid explicit annotations make `check` report
an error, not a successful check with an unavailable checked instance. Valid
explicit annotations still require the callee's invocation effects. The
annotation-error
[`human`](../../examples/specification/check/generic-joint-public-effect-annotation-errors-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-effect-annotation-errors-json/)
examples check the original source spans and later independent completion.
The explicit-argument [`human`](../../examples/specification/check/generic-joint-public-explicit-effect-arguments-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-explicit-effect-arguments-json/)
examples also check this distinction at explicit effect-entry spans.

Each written occurrence has its own primary span, even when another nested
function type uses the same label or row name. Known labels and bound rows do
not consume or redirect another entry's location. This includes multiline
annotations and nested parameter, result, and outer effect clauses. The
occurrence [`human`](../../examples/specification/check/generic-joint-public-effect-occurrences-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-effect-occurrences-json/)
examples check distinct offsets and line/column ranges for local annotations
and explicit ordinary type arguments.

Callback effect inference does not change the rejection diagnostics. An
inferred `Ask` callback assigned to a binding permitting only `Other` retains
`type.mismatch` at the initializer, with the annotation and original generic
binders in related notes. An omitted private wrapper result retains
`type.private_inference_incomplete`; an unused caller local without another
constraint retains `type.local_inference_incomplete`. No additional mismatch
may derive only from that rejected invocation's tentative result. The
private-publication
[`human`](../../examples/specification/check/generic-joint-public-private-effect-publication-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-private-effect-publication-json/)
examples check these failures alongside valid inferred-effect controls.

A recursive callback dependency retains that mismatch and its annotation and
binder notes without adding `effect.missing_public` for effects supplied only
by the rejected invocation. Written effects and independently evaluated
arguments remain required. The cyclic-recovery
[`human`](../../examples/specification/check/generic-joint-public-cyclic-effect-recovery-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-cyclic-effect-recovery-json/)
examples check both outcomes.

A separate peer-call cycle can keep propagating provisional effects while
two consumers keep comparing the same callback. Checking still completes with
`type.mismatch` at each incompatible callback argument, not a compiler failure.
For a pure `fn() -> Int` bound, the primary message reports the observed
`fn() -> Int effects [net]`. The nested effect-set comparison, declared
parameter origin, explicit instantiation, and original ordinary and effect-row
binders remain related notes. The rejected consumers add no
`effect.missing_public` for `net`; independent `fs` and `db` requirements still
report that diagnostic at a public caller, with its private call in related
context. The constant-comparison
[`human`](../../examples/specification/check/generic-joint-public-constant-comparison-orbits-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-constant-comparison-orbits-json/)
examples check these spans and notes. The
[`accepted controls`](../../examples/specification/check/generic-joint-public-constant-comparison-controls/)
produce no diagnostics with a pure consumer or a widened callback bound.

The same diagnostics apply when a record, list, or nested aggregate carries
that monomorphic callback. A mismatch identifies the incompatible argument,
including a local or field read that transports the aggregate. A wider callback
bound that admits the invocation does not produce that mismatch; its invocation
effects still contribute to public-effect checking. The aggregate-cycle
[`human`](../../examples/specification/check/generic-joint-public-aggregate-cycles-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-aggregate-cycles-json/)
examples check aggregate rejection and accepted widening alongside written,
independent argument, and later-call effects. The
[`transport semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/aggregate_cyclic_values.rs)
also check mismatch spans at local and field arguments in either declaration
order.

When another monomorphic function's parameter or result contains the callback,
the diagnostic still reports `type.mismatch` at the incompatible argument.
`details.nested_incompatibility` identifies the failing nested function position
and effect set. Related notes retain the parameter's `expected_type_origin`,
explicit instantiation, and original type and effect binders. A recursive
comparison reports an observed incompatible callable type, not a synthetic
union of effects from separate comparisons. The admission-boundary examples
above check a nested function-result failure and its human related notes.
When a shared row makes the conflict depend on multiple arguments in a
recursive comparison, `effect_row_bound` notes distinguish a retained
comparison's lower-bound effects from a callback's currently published effect
requirements. The shared-row
[`human`](../../examples/specification/check/generic-joint-public-shared-row-orbits-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-shared-row-orbits-json/)
examples retain the nested input direction, bound source, explicit
instantiation, and original binders without a missing-public-effect error
from the rejected invocation.

A monomorphic factory with an omitted return type can transport the recursive
callback without invoking it. Under the
[recursive effect rules](effects.md#effect-labels), an incompatible factory
result still produces `type.mismatch` at the consumer's argument, rather than
preventing `check` from completing. For example, a pure `fn() -> Int` parameter
rejects a transported `fn() -> Int effects [net]`. The nested-type note identifies
the effect-set comparison; parameter-origin notes remain attached to the
consumer, and explicit calls retain their instantiation and original binder
notes. A more specific nested mismatch does not also produce an aggregate
mismatch from replaying the same rejected comparison. An independent call that
becomes compatible after recursive rejection adds no stale mismatch. A widened
callback bound remains accepted. The factory-orbit
[`human`](../../examples/specification/check/generic-joint-public-factory-orbits-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-factory-orbits-json/)
examples check the argument spans and related notes through joint aliases,
ordinary-only generic consumers, and monomorphic consumers, without a
missing-public-effect diagnostic for the rejected invocations.

Omitting both the factory's and wrapper's result annotations still returns
normal source diagnostics. A recursive mismatch can render an unresolved
ordinary result as `unknown`, for example `fn() -> unknown effects [net]`;
it does not infer `Int` solely from the rejected generic invocation. An omitted
private result without an independent constraint also reports
`type.private_inference_incomplete` at its function. The ordinary-shape-orbit
[`human`](../../examples/specification/check/generic-joint-public-ordinary-shape-orbits-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-ordinary-shape-orbits-json/)
examples check these spans and the retained nested-comparison and binder notes,
with written-result, clean-tail, and accepted widening controls.

A recursive group can contain both an ordinary argument mismatch and a
callback effect rejection. In the
[mixed-rejection example](effects.md#effect-labels), passing `b()` to a
`fn() -> Int` parameter reports `type.mismatch` at the entire `b()` argument;
passing `b` to the same pure callback bound reports a separate `type.mismatch`
at that function reference. Checking completes with source diagnostics, not a
compiler failure. The ordinary mismatch retains the explicit-instantiation and
original binder notes. The callback mismatch also retains the nested effect-set
comparison and the callee parameter's `expected_type_origin` before those
instantiation and binder notes. Human output renders these as related notes,
not as part of the primary mismatch message.

The rejected invocations add no `effect.missing_public` for their provisional
`net`. Independent argument evaluation and later accepted instances still
contribute their own effects. If a public caller omits those requirements, each
`effect.missing_public` spans that caller and relates the private call that
requires the effect. The mixed-rejection
[`human`](../../examples/specification/check/generic-joint-public-mixed-rejection-orbits-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-mixed-rejection-orbits-json/)
examples check both argument spans, ordered provenance notes, independent
`fs` and `db` requirements, and an accepted widened-callback control.

A callable-result cycle can leave the ordinary result type itself unresolved,
not just its effects. For the
[factory/callback cycle](effects.md#effect-labels) that requires a result type
containing itself, each unresolved private return reports
`type.private_inference_incomplete` at its function declaration. The primary
message identifies the missing inferred return type; the annotation hint is a
related `repair_hint`, not part of that message. With a written result or an
independent tail, a finite callable type can instead expose `type.mismatch` at
the incompatible consumer argument. Its related notes retain the nested result
comparison, parameter origin, explicit instantiation, and original binders.
A written result also receives a mismatch at an incompatible tail. Independent
argument effects remain required, without a missing-public-effect diagnostic
from the rejected consumer, and a later valid instance remains independent.
The callable-result-cycle
[`human`](../../examples/specification/check/generic-joint-public-callable-result-cycles-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-callable-result-cycles-json/)
examples check these diagnostics through direct calls, ordinary-only consumers,
public aliases, and transparent local aliases, with annotated and independent-tail
controls.

A recovered independent comparison adds no stale mismatch even when two other
recursive invocations remain rejected. Its own invocation effects can still
produce `effect.missing_public` at a public caller, with the private call in
related context. The conflicting-release
[`human`](../../examples/specification/check/generic-joint-public-conflicting-release-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-conflicting-release-json/)
examples retain both recursive argument mismatches and the independent `db`
requirement, without a mismatch at the harmless invocation or a public `net`
requirement from the rejected consumers.

The deferred-computation diagnostics in the table also apply when the `defer`
surrounds the call, rather than appearing inside its argument. A forbidden `?`
or nested registration retains its primary span and repair hint in related
notes, without an extra mismatch merely because the block tail has a usable
type. The rejected invocation contributes no missing-public-effect diagnostic
and commits no provisional local completion. Independent argument effects and
a later valid call remain observable. Conversely, admitted same-type numeric
arithmetic and refined or inline `Result` propagation retain the accepted
invocation's public-effect requirements. Through a private wrapper, any
`effect.missing_public` spans the public caller and relates the wrapper call. The
context-admission
[`human`](../../examples/specification/check/generic-joint-public-admission-contexts-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-admission-contexts-json/)
examples corroborate these outcomes for declaration, public-alias, and local-alias
calls; the JSON example also checks the schema-only annotation failure.

A numeric operand context can reject an omitted ordinary generic call during
argument checking. For `identity<T>(value: T) -> T`, the operand call
in `identity(1) + 1.0` reports `type.mismatch` at `1`, with expected `Float`,
actual `Int`, and `constraint: "call_argument"`. Related notes identify the
original type binder, the contributing argument, and the expected result
context. When this expression occurs inside an explicit joint call's argument,
notes for that enclosing instantiation and its original binders follow. A
rejected call with an independently known `Float` shape can still give the
sibling operand the same context; an incompatible sibling call reports its own
argument mismatch. No extra operator-result mismatch replaces these failures.

A valid fixed explicit `Float` instance, including one returned from a `begin`
block, is accepted alongside a `Float` operand without a mismatch. Under the
[effect rules](effects.md#effect-labels), its invocation effects can require
`effect.missing_public`; a rejected contextual invocation and its rejected
consumer do not. Independent argument evaluation and later valid calls retain
their public-effect diagnostics, with the private-wrapper call in related
context. The numeric-operand
[`human`](../../examples/specification/check/generic-joint-public-numeric-operand-calls-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-numeric-operand-calls-json/)
examples check the mismatch spans, ordered inference and instantiation notes,
and accepted and rejected invocation-effect requirements.

The sibling's `Float` context can also come from a legally propagated
`Result<Float, String>` success value or source-order local completion in an operand
block. An incompatible omitted ordinary call reports `type.mismatch` at its
argument with `constraint: "call_argument"`. A producer with
a complete valid ordinary type list but missing or extra value arguments
reports `core.call_arity_mismatch` without suppressing that sibling mismatch.
A valid explicit `Float` call through a transparent scheme created inside an
operand block retains its `Float` result without a `call_result` mismatch. A rejected
prefix call retains its original diagnostic, but cannot supply tentative local
completion that causes a sibling argument mismatch. The numeric-shape
[`human`](../../examples/specification/check/generic-joint-public-numeric-shapes-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-numeric-shapes-json/)
examples check these outcomes, original binder and enclosing instantiation
notes, and the retained public-effect diagnostics from independent evaluation
and accepted calls.

Known numeric context also applies inside an operand-block prefix. If an
accepted prefix completes a local as `Float`, an incompatible omitted ordinary
sibling call reports its `call_argument` mismatch at the sibling's argument,
not at the prefix. Conversely, a prefix containing `identity(1) + 1.0` reports
its mismatch at the inner `1`, with expected `Float`, actual `Int`, and the
original binder and expected result context in related notes. That rejected
prefix cannot cause a sibling mismatch through tentative completion. A later
valid prefix call can still complete the local with another type. Rejection of
the enclosing consumer discards that completion; without a later valid use,
the local retains `type.local_inference_incomplete`. Neither failure adds a
`call_result` mismatch merely because a numeric result is known. The
contextual-prefix
[`human`](../../examples/specification/check/generic-joint-public-contextual-prefix-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-contextual-prefix-json/)
examples check these primary spans, related instantiation context, and the
[public-effect distinctions](effects.md#effect-labels), including expected-only
negation and fixed-`Float` comparison operands. The structured-peer
[`human`](../../examples/specification/check/generic-joint-public-structured-peers-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-structured-peers-json/)
examples check the same spans and related context for nested numeric results.

Active match refinements of immutable fields and module values also apply to
numeric operand-block prefixes, including reads through transparent aliases.
A prefix call that accepts the refined value can establish the sibling's
`Float` context. An incompatible omitted ordinary call then reports its argument
mismatch, not a spurious mismatch at the refined field. A rejected monomorphic
prefix instead retains its own argument diagnostic or
`core.call_arity_mismatch`; its tentative completion does not constrain the
sibling. A later accepted prefix call can still complete the local at another
type. The scoped-prefix
[`human`](../../examples/specification/check/generic-joint-public-scoped-prefixes-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-scoped-prefixes-json/)
examples check the argument spans, original binder and enclosing instantiation
notes, and private-wrapper provenance for independent public-effect requirements.
Rejected prefixes and enclosing invocations add no missing-public-effect
diagnostic for their own invocation effects.

A legal replacement of a `defer`-captured binding likewise preserves the
prefix's numeric context without a `name.duplicate` diagnostic. An incompatible
omitted ordinary sibling call still reports `type.mismatch` at its argument,
with the original binder, expected result, and enclosing joint instantiation
in related notes. Rejection leaves an incomplete local available for later
completion at another type. The captured-prefix
[`human`](../../examples/specification/check/generic-joint-public-numeric-defer-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-numeric-defer-json/)
examples check that mismatch and its related context. They also distinguish
retained argument-evaluation effects from rejected invocation effects and
an accepted explicit-instance control.

Accepted module-data reads and top-level `match` literal
patterns admitted by the [type recovery rules](types.md#explicit-types-with-an-inferred-effect-row)
retain invocation-effect requirements. An unavailable module value instead
reports `name.unresolved` at its reference; its declared annotation does not
make the enclosing invocation valid. The admission-recovery
[`human`](../../examples/specification/check/generic-joint-public-admission-recovery-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-admission-recovery-json/)
examples corroborate these primary spans, related notes, and public-effect
provenance, including the accepted `let` decomposition control.

[Public scheme aliases](types.md#public-generic-function-scheme-aliases) use
the owning declaration's count and substitution diagnostic rules. Ordinary-only
schemes also use its monotype-selection diagnostics. An incorrect explicit count reports `type.type_argument_count` at the
applied alias callee. Its `generic_declaration` note identifies the terminal
function and binder count, not an intermediate re-export. An incompatible
argument reports the expected and actual types at that argument; related
`explicit_instantiation` and `type_parameter_declaration` notes retain the
applied callee and original binder locations. A failed function-value selection
retains the original declaration and binder notes before the expected-monotype
context. Human output renders these related notes in the same order as JSON.
The checked [`human`](../../examples/specification/check/generic-public-scheme-aliases-human/)
and [`JSON`](../../examples/specification/check/generic-public-scheme-aliases-json/)
examples corroborate these spans and provenance through a public alias chain.

When an inferred generic call lacks independent information to select a
callback, `type.generic_ambiguity` reports `generic function value requires a
complete monomorphic function type` at the callback reference, not at a later
use of the call result. The same primary failure applies to a direct generic
declaration reference, a local scheme alias, and a reference nested in a list
or record argument. The `generic_declaration` note identifies the callback's
owner; `type_parameter_declaration` notes identify unresolved enclosing-callee
binders, and `generic_argument_bound` notes identify contributing arguments.
A later result annotation does not replace this failure with
`type.local_inference_incomplete` or complete the rejected call. The checked
[`callback ambiguity human`](../../examples/specification/check/generic-scheme-callback-ambiguity-human/)
and [`JSON`](../../examples/specification/check/generic-scheme-callback-ambiguity-json/)
examples fix the primary and related locations and distinguish a complete
initializer annotation from an annotation on a later use.

For [immediate inferred direct calls](types.md#inferred-generic-direct-calls),
`type.generic_ambiguity` reports that ordinary type arguments are not uniquely
determined at the complete call expression. A `generic_declaration` note
identifies the owner; `type_parameter_declaration` notes identify binders and
suggest an annotation or explicit type arguments. Argument or contextual bound
conflicts use `type.mismatch` at the failed argument, or at the call when
conflicting expected-result projections supply the failure. The primary
message states the incompatible types, not their provenance or repair.
`generic_argument_bound` notes identify contributing argument locations, and
`generic_result_context` identifies the available expected result's origin.
Applicable rigid-parameter provenance remains attached to the compared owner.
These notes do not expose internal solver names or change successful sibling
instances. Rejected calls retain independent argument diagnostics and do not
complete enclosing monomorphic locals. The checked
[`human`](../../examples/specification/check/generic-inferred-direct-calls-human/)
and [`JSON`](../../examples/specification/check/generic-inferred-direct-calls-json/)
cases corroborate primary and related locations, immediate ambiguity, and
unchanged local inference after failure.

A [pending direct-call initializer](types.md#inferred-generic-direct-calls) that
remains unresolved reports `type.local_inference_incomplete` at the omitted
binding name, not `type.generic_ambiguity` at the call. Details retain
`slot_kind: "local_binding"`, `binding`, and `inferred_type`. A
`generic_initializer` related note points to the complete initializing call;
`type_parameter_declaration` notes identify only its unresolved binders and
suggest an annotation or explicit type arguments. Standalone unresolved calls,
result-absent binders, and nested calls outside this exception retain immediate
ambiguity.

A completing context that conflicts with retained bounds reports `type.mismatch`
at the binding use supplying that context. The primary message states the
incompatible types. Related notes identify the expected-type origin, the
initializing call, the owning generic declaration and binders, and the original
argument contributions (`generic_argument_bound`). Rejected completion leaves
the binding pending; a subsequent valid context can complete it. The
[`pending-local human`](../../examples/specification/check/generic-pending-local-completion-human/)
and [`JSON`](../../examples/specification/check/generic-pending-local-completion-json/)
examples check these primary and related spans, including an incompatible use
after successful completion.

An input lower bound is not a fixed expected-result context. A typed singleton
argument and an independently propagated base-ADT argument can select the base
type without a mismatch. In contrast, an explicit singleton type argument or a
complete singleton result annotation rejects that base contribution. If the
fixed type reaches a nested `Result` call through `?`, `type.mismatch` points
at the nested expression whose result fails that expected type. Related notes
identify the expected-type origin and the applicable explicit instantiation or
inferred-call binder, argument bounds, and result context. A separate argument
error, such as an `Int` supplied for `Bool`, remains observable. Rejecting the
call also discards nested completion of an enclosing monomorphic local and its
aliases, so a later compatible use can still select another type. The checked
[`fixed-context human`](../../examples/specification/check/generic-inferred-provisional-bounds-human/)
and [`JSON`](../../examples/specification/check/generic-inferred-provisional-bounds-json/)
examples corroborate the nested primary spans, related origins, independent
argument error, and absence of new errors on later local and alias uses.

Completing an existing monomorphic local inside an argument block removes only
that local's ambiguity. The call retains its concrete result type, so a later
incompatible annotated use reports `type.mismatch` at that use. Independent
argument errors remain visible, including when another part of a list or call
is still ambiguous. The composite
[`human`](../../examples/specification/check/generic-inferred-composite-completion-human/)
and [`JSON`](../../examples/specification/check/generic-inferred-composite-completion-json/)
examples corroborate these primary spans and the related invariant and list
constraint locations.

If a private wrapper invokes a callback transported by an accepted ordinary
generic instance, its public caller reports `effect.missing_public` for any
undeclared invocation effect. The primary span is the public declaration;
an `effect_provenance` related note points to the call to the private wrapper.
The diagnostic's `details.inferred_effects` retains the concrete effect. Merely
transporting the callback produces no invocation-effect diagnostic. The
[effect rules](effects.md#effect-labels) own this distinction. The checked
[`human`](../../examples/specification/check/generic-inferred-private-callback-effects-human/)
and [`JSON`](../../examples/specification/check/generic-inferred-private-callback-effects-json/)
companions corroborate the same diagnostic and provenance for explicit and
inferred instances, including nested generic calls carrying an ADT callback
payload, alongside pure transport-only controls. The checked branch-selection
[`human`](../../examples/specification/check/generic-inferred-branch-callback-effects-human/)
and [`JSON`](../../examples/specification/check/generic-inferred-branch-callback-effects-json/)
companions verify that a function name selected within a branch has the same
public-declaration primary span and wrapper-call provenance as explicit and
typed-local controls. The same distinction holds for
callbacks returned by a monomorphic lexical factory inside a generic argument's
block or branch. The lexical-call
[`human`](../../examples/specification/check/generic-inferred-lexical-call-effects-human/)
and [`JSON`](../../examples/specification/check/generic-inferred-lexical-call-effects-json/)
cases compare omitted, explicit, typed-local, and ordinary-call controls while
checking the public primary span, `inferred_effects`, and related wrapper-call
provenance.

When a complete callback parameter selects a generic declaration, an accepted
ordinary generic call still requires the callee's own concrete effects, even
if the selected callback is pure. If a private wrapper makes that call, an
undeclared callee effect produces `effect.missing_public` at the public caller,
with the concrete effect in `details.inferred_effects` and an
`effect_provenance` note at the wrapper call. The contextual-callback
[`human`](../../examples/specification/check/generic-monotype-callback-effects-human/)
and [`JSON`](../../examples/specification/check/generic-monotype-callback-effects-json/)
companions corroborate this diagnostic for inferred and explicit calls,
parenthesized declaration references, and an already selected local value.

The same callee-effect diagnostic applies when a generic declaration or its
local scheme alias is selected inside a list or record argument. Independent
sibling arguments or the available expected result can complete the member's
monomorphic function context under the
[local scheme alias rules](types.md#local-generic-function-scheme-aliases).
Transporting that member does not invoke it, but an accepted enclosing call
still requires the callee's own effects, regardless of sibling argument order.
A rejected selection or conflicting sibling bounds add no callee effects;
independent argument effects remain subject to the ordinary effect checks.
The aggregate-selection
[`human`](../../examples/specification/check/generic-local-scheme-aggregate-effects-human/)
and [`JSON`](../../examples/specification/check/generic-local-scheme-aggregate-effects-json/)
companions corroborate the public-declaration primary span, concrete
`inferred_effects`, and wrapper-call `effect_provenance` note for inferred,
explicit, direct-declaration, and already selected local-value calls.

An unresolved callback selection obeys that same rejection rule even when the
callee's unresolved binders all occur in its result. For example, if
`invoke<T>(f: fn(T) -> T, n: Int) -> Vec<T> effects [stdio]` receives an
unselected `identity` and an independent argument requiring `time`, the callback
reports `type.generic_ambiguity`. A private wrapper retains `time`, not `stdio`.
A public caller declaring `time` adds no effect diagnostic; one declaring only
`stdio` reports undeclared `time`. Supplying `Vec<Int>` at the initializing call
selects the callback and makes `stdio` required as well. Annotating a later use
of the rejected result does not do so. These outcomes apply to direct and alias
calls and to bare, list, and record callbacks. The callback-rejection
[`human`](../../examples/specification/check/generic-scheme-callback-effect-rejection-human/)
and [`JSON`](../../examples/specification/check/generic-scheme-callback-effect-rejection-json/)
companions check the ambiguity spans and related notes together with the
independent-argument and selected-callee effect diagnostics.

A complete callee parameter context also selects callbacks in the result of an
argument's `begin` block or `if` branches. If that inner call requires `stdio`,
a private wrapper retains it just as for an ordinary expression argument. A
public caller declaring only `time` reports `effect.missing_public` for
undeclared `stdio` at its declaration, with an `effect_provenance` note at the
wrapper call. The argument-region
[`human`](../../examples/specification/check/generic-callback-region-effects-human/)
and [`JSON`](../../examples/specification/check/generic-callback-region-effects-json/)
companions check this diagnostic and provenance across ordinary, block, and
branch arguments.

Conversely, a nested call with an unselected callback reports
`type.generic_ambiguity` at that callback even if its written result is a fixed
`Int`. The fixed result does not authorize the enclosing call's callee effects.
A public caller that declares all independent argument effects receives no
additional effect error from either rejected call. Completing the inner call
with explicit type arguments selects the callback and restores the accepted
calls' effect requirements. The nested-call
[`human`](../../examples/specification/check/generic-callback-nested-effects-human/)
and [`JSON`](../../examples/specification/check/generic-callback-nested-effects-json/)
companions check both outcomes for direct and alias calls, including callback
owner and bound notes on rejection and wrapper-call provenance on success.

These diagnostic boundaries also hold when a pipeline supplies the parameter
context for a block or branch argument. An independently inferred nonempty list
can likewise select an accepted generic instance without an annotation; its
callee effects still require public declarations. Conversely, a concrete branch
result does not remove ambiguity at an unselected nested callback or add either
rejected callee's effects. Independent argument effects still produce their own
public boundary diagnostic when undeclared. The argument-context
[`human`](../../examples/specification/check/generic-argument-context-effects-human/)
and [`JSON`](../../examples/specification/check/generic-argument-context-effects-json/)
companions check callback-reference spans, declaration and bound notes, and
public wrapper-call effect provenance for these outcomes.

Storing a known monomorphic argument in an unannotated local or obtaining it
from a match payload does not suppress an accepted generic call's effect
diagnostic. An undeclared `stdio` effect still reports `effect.missing_public`
at the public declaration, retains `stdio` in `details.inferred_effects`, and
relates the private wrapper call with `effect_provenance`. A public caller
that declares `stdio` receives no diagnostic. The local-binding
[`human`](../../examples/specification/check/generic-local-binding-effects-human/)
and [`JSON`](../../examples/specification/check/generic-local-binding-effects-json/)
companions and the pattern-binding
[`human`](../../examples/specification/check/generic-pattern-binding-effects-human/)
and [`JSON`](../../examples/specification/check/generic-pattern-binding-effects-json/)
companions check these outcomes without argument or result annotations.

The same diagnostic and wrapper-call provenance remain required when a later
use completes an initially incomplete monomorphic argument. For example,
`let xs = []` followed by `let fixed: Vec<Int> = xs` allows a subsequent
inferred generic call to use `xs` at `Vec<Int>`; it does not remove the accepted
callee's effects from the private wrapper. Completion through a transparent
monomorphic alias or a known parameter has the same diagnostic behavior,
including for `None` and pending generic call results. The completed-binding
[`human`](../../examples/specification/check/generic-completed-binding-effects-human/)
and [`JSON`](../../examples/specification/check/generic-completed-binding-effects-json/)
companions check `effect.missing_public`, `details.inferred_effects`, and
`effect_provenance` at the wrapper call. Their public caller declaring `stdio`
adds no diagnostic.

Completion within the same call has the same public diagnostic boundary.
When a known parameter completes a local for another argument, the accepted
instance's effects remain required. If an unannotated local stores the completed
result, a later accepted generic call using that result also retains its effects.
Neither call needs an extra annotation or a prior completing statement to report
an undeclared effect. The same-call completion
[`human`](../../examples/specification/check/generic-same-call-completion-effects-human/)
and [`JSON`](../../examples/specification/check/generic-same-call-completion-effects-json/)
companions check `effect.missing_public` at each public declaration,
`details.inferred_effects` containing `stdio`, and the private wrapper call's
`effect_provenance` note. Their public caller declaring `stdio` receives no
diagnostic.

The same diagnostic remains required when completion reaches a later
argument's lexical region. For example, after `let xs = []`, passing `xs` to
`choose<T>(fixed: Vec<Int>, value: T) -> T` completes it for an inner generic
call in a later block initializer or a match on `Some(xs)`. An accepted inner
call requiring `stdio` makes the private wrapper require that effect, even
when the block does not return the call directly. The public caller omitting
`stdio` reports `effect.missing_public` at its declaration with
`details.inferred_effects` containing `stdio`; the `effect_provenance` related
note identifies the wrapper call. The region-completion
[`human`](../../examples/specification/check/generic-same-call-region-effects-human/)
and [`JSON`](../../examples/specification/check/generic-same-call-region-effects-json/)
companions check this projection for block initializers, match payloads, and
match-arm blocks. Declaring the effect permits the corresponding
[`execution example`](../../examples/specification/run/generic-same-call-regions/).

Explicit ordinary-type calls and monomorphic calls with known parameter types
have the same diagnostic boundary, through both direct declarations and local
function aliases. A pure outer callee does not suppress the accepted inner
call's effect diagnostic at the public wrapper caller. The known-parameter
[`human`](../../examples/specification/check/generic-known-call-region-effects-human/)
and [`JSON`](../../examples/specification/check/generic-known-call-region-effects-json/)
companions check the public-declaration primary span, `details.inferred_effects`
containing `stdio`, and the wrapper-call `effect_provenance` note for these
forms. Declaring `stdio` permits their
[`execution counterpart`](../../examples/specification/run/generic-known-call-regions/).
Rejected calls do not export tentative completion or rejected callee effects;
independently evaluated argument effects remain subject to the
[ordinary effect rules](effects.md#effect-labels).

A row-only argument call has the same public diagnostic boundary during
sibling monotype completion. For `noisy(xs, invoke(id(callback)))`, where
`let id = identity` retains an ordinary scheme, the accepted call requires both
the outer callee's `stdio` effect and the invoked callback's `random` effect.
A public caller declaring only `stdio` reports `effect.missing_public` with
`details.effect = "random"` and a primary message identifying the undeclared
`random` effect. Annotating `xs` or supplying complete explicit type arguments
to `id` does not suppress or introduce that diagnostic. The row-argument
[`human`](../../examples/specification/check/generic-row-argument-effects-human/)
and [`JSON`](../../examples/specification/check/generic-row-argument-effects-json/)
companions check the public-declaration primary span, `details.inferred_effects`
containing both effects, and the private wrapper call in a related
`effect_provenance` note and structured provenance. Their
[`declared control`](../../examples/specification/check/generic-row-argument-effects-declared/)
receives no diagnostic when both effects are declared. The same boundary
applies without an outer call or incomplete local: transporting a callback into
`invoke` does not hide its invocation effects. A row-only callee that only
returns the callback does not require those callback effects, but calling an
effectful transport function still requires that function's own effects. The
[`nominal callback example`](../../examples/specification/check/generic-row-callback-nominal-json/)
checks `details.effect = "main::Ask"` when the transported callback performs
`Ask::get`, with the public-declaration primary span and wrapper-call related
note. Declaring `Ask` accepts that call. Rejected row constraints
or non-row arguments follow the [effect rejection rules](effects.md#effect-labels);
they do not publish tentative completion or rejected callee effects.

Passing a callback-bearing record through `if` or `match` does not suppress
these diagnostics. If the row-only callee invokes a record's `stdio` callback,
a pure public caller reports undeclared `stdio`; calling an ordinary transport
with `time` in the branch also requires `time`. The record-branch
[`human`](../../examples/specification/check/generic-row-record-branch-effects-human/)
and [`JSON`](../../examples/specification/check/generic-row-record-branch-effects-json/)
companions check the public-declaration primary span and private-wrapper call
provenance for both effects. The
[`declared control`](../../examples/specification/check/generic-row-record-branch-effects-declared/)
accepts the same calls when the required effects are declared.

Lists of callback-bearing records have the same diagnostic boundary under a
partial expected element type. For `invoke(begin [id({call: callback})] end)`,
where `id` transports the record with `stdio` and `invoke` declares the
callback's `time` through its row, a pure public caller reports a separate
`effect.missing_public` for each effect. This remains true when a known sibling
parameter completes an earlier `let xs = []`. The row effect is required even
if `invoke` does not call the callback in its body; it follows the accepted
instance's declared effects. A row-free relay that only returns the list does
not require the callback's invocation effects. The
[effect rules](effects.md#effect-labels) own that distinction. The list
[`human`](../../examples/specification/check/generic-row-list-effects-human/)
and [`JSON`](../../examples/specification/check/generic-row-list-effects-json/)
companions check both undeclared-effect messages, public-declaration primary
spans, and private-wrapper calls in related `effect_provenance` notes for the
block and sibling-completion forms. The
[`declared control`](../../examples/specification/check/generic-row-list-effects-declared/)
accepts both forms when `stdio` and `time` are declared.

A `perform` argument does not weaken this public boundary when another
argument needs monotype completion. An accepted call requiring `stdio` and
evaluating `perform Supply::supply()` requires both effects, whether the earlier
empty-list local has an annotation or completes from a known parameter. The
perform-argument
[`human`](../../examples/specification/check/generic-perform-argument-effects-human/)
and [`JSON`](../../examples/specification/check/generic-perform-argument-effects-json/)
companions check `effect.missing_public` at the public declaration, concrete
`details.inferred_effects`, and both the related `effect_provenance` note and
structured `details.provenance` identifying the private wrapper call. The
[`declared control`](../../examples/specification/check/generic-perform-argument-effects-declared/)
receives no diagnostic when both effects are declared. These examples cover an
inferred scheme-alias call and a monomorphic direct call.

An operation's declared parameter context can select an ordinary generic
instance inside its argument. That context does not suppress the selected
callee's missing-effect diagnostic. For example,
`perform Consume::take(call(id, []))` requires `stdio` when the selected
`call` instance declares it, including when a block returns the argument call.
Handling `Consume` alone still leaves `stdio` required at the public boundary.
The operation-context
[`human`](../../examples/specification/check/generic-perform-context-effects-human/)
and [`JSON`](../../examples/specification/check/generic-perform-context-effects-json/)
companions check `effect.missing_public` at the public declaration, the remaining
`details.inferred_effects`, and the private wrapper call in both related
`effect_provenance` notes and structured provenance. Direct declarations and
explicit ordinary-type alias calls have the same diagnostic boundary. The
[`declared control`](../../examples/specification/check/generic-perform-context-effects-declared/)
receives no diagnostic when the caller declares the remaining effects. The
[effect rules](effects.md#effect-labels) own which effects remain after handling.

A handler construction parameter's expected type has the same public diagnostic
boundary. Selecting an ordinary generic instance in `answer(call(id, []))`
retains the call's concrete invocation effects, including through a block
argument or a direct declaration call. Handling the nominal effect does not
remove effects from evaluating that handler's own construction arguments. An
undeclared remaining effect reports `effect.missing_public` at the public
declaration, with the private wrapper call in both a related `effect_provenance`
note and structured `details.provenance`. The handler-context
[`human`](../../examples/specification/check/generic-handler-context-effects-human/)
and [`JSON`](../../examples/specification/check/generic-handler-context-effects-json/)
companions compare inferred alias, block, direct, explicit, and pre-annotated
calls. The
[`declared control`](../../examples/specification/check/generic-handler-context-effects-declared/)
receives no diagnostic when `stdio` is declared. The
[effect rules](effects.md#effect-labels) own contextual selection and rejection
without tentative completion.

Constructor-pattern scrutinee contexts and schema `encode` input contexts
also retain a selected ordinary instance's missing-effect diagnostic. A
`Present(42)` pattern can select `Maybe<Int>` for a generic scrutinee call;
a schema's declared input record can select a call in an input member. These
contexts come from the patterns or schema input, not from the match arms' or
schema operation's result type. Returning the input from a `begin` block does
not suppress the diagnostic. A constructor payload carrying the selected call
preserves the same diagnostic, including when the payload is returned by a
block. A monomorphic variadic consumer also retains the diagnostic for a call
selected by its element type, whether invoked directly or through a monomorphic
alias. A pure consumer does not discharge its argument-evaluation effects.
The input-context
[`human`](../../examples/specification/check/generic-input-context-effects-human/)
and [`JSON`](../../examples/specification/check/generic-input-context-effects-json/)
companions compare inferred alias, block, direct, explicit, and pre-annotated
calls. Each undeclared `stdio` effect reports `effect.missing_public` at the
public declaration, with `details.inferred_effects` containing `stdio` and the
private wrapper call in both a related `effect_provenance` note and structured
`details.provenance`. The
[`declared control`](../../examples/specification/check/generic-input-context-effects-declared/)
receives no diagnostic when `stdio` is declared. The
[effect rules](effects.md#effect-labels) own input admission and rejection
without tentative local completion, including retention of independent
expression effects.

A schema argument has the same public diagnostic boundary when a sibling local
needs monotype completion. Accepted calls using `encode`, `decode`, or
format-neutral `validate` retain their callee's concrete invocation effects;
leaving an empty-list local unannotated does not suppress
`effect.missing_public`. Its primary span identifies the public declaration.
The private wrapper call appears in both a related `effect_provenance` note
and structured `details.provenance`. The schema-argument
[`human`](../../examples/specification/check/generic-schema-argument-effects-human/)
and [`JSON`](../../examples/specification/check/generic-schema-argument-effects-json/)
companions check these projections for inferred and explicit local-alias calls
and a monomorphic direct call. Their
[`declared control`](../../examples/specification/check/generic-schema-argument-effects-declared/)
receives no diagnostic when `stdio` is declared. Rejected inputs and enclosing
calls follow the [effect rejection rules](effects.md#effect-labels): they add no
rejected callee effects, but retain independent argument effects.

A wrong handler construction argument count reports `core.call_arity_mismatch`
at the handler path. `details.facts.expected_argument_count` and
`actual_argument_count` record the declared and supplied counts. A related
`declaration` note with message `Handler declared here.` points to the handler
declaration. Rejected construction does not export tentative monotype
completion or contextual generic instances. The handler argument-error
[`human`](../../examples/specification/check/generic-handler-argument-errors-human/)
and [`JSON`](../../examples/specification/check/generic-handler-argument-errors-json/)
examples check the primary count and related declaration context. After an
arity or type error, a resolved handler still participates in the
[ordered effect calculation](effects.md#ordered-handler-applications).
The arity examples therefore do not report a missing `Ask` effect from the
handled body. In contrast, a construction that requires a refused divisor
input does not discharge the handled effect or add the declaration's effects,
even when arity is also wrong. If refusal is confined to surplus arguments,
the divisor error still appears alongside the arity error, but the resolved
handler keeps its mask and declaration effects. In either case, an independent
argument effect can still cause `effect.missing_public`; the related
`effect_provenance` note identifies the call that contributes it. If the
public function uses the effect through a private wrapper, the note points to
the wrapper call. An unresolved call inside a construction argument still
reports `name.unresolved` at its target and reports a divisor error within
that argument if present. For a handler that masks `Ask` and declares `time`,
`unknown(x / 0)` in a required position leaves `Ask`, not `time`, as the
missing effect. With `unknown(x / 1)`, or with the refusal confined to a
surplus position, the diagnostic instead identifies `time`. The
check in `examples/specification/check/integer-zero-divisor-handler-recovery-context-human/`
covers these outcomes both directly and through a private wrapper.
The check in `examples/specification/check/integer-zero-divisor-handler-effects-human/`
covers a retained effect that uses an earlier argument's local completion.

A wrong operation argument count reports `core.call_arity_mismatch` at the
whole `perform` expression. `details.facts.expected_argument_count` and
`actual_argument_count` record the declared and supplied counts. A related entry
with `kind: "declaration"` and message `Effect operation declared here.` points
to the operation's name. A wrong argument type reports `type.mismatch` at that
argument. Neither failure admits the enclosing generic callee's effects or
commits tentative completion of its other arguments. Independently evaluated
argument effects remain required. The operation-error
[`human`](../../examples/specification/check/generic-perform-argument-errors-human/)
and [`JSON`](../../examples/specification/check/generic-perform-argument-errors-json/)
companions check arity facts, declaration notes, the type mismatch, and later
compatible completion without a rejected callee-effect diagnostic.

This diagnostic contract also applies when a concrete dictionary context
completes a local `{}` through a transparent monomorphic alias. The accepted
generic call still contributes its declaration's effects to the private wrapper.
The dictionary argument
[`human`](../../examples/specification/check/generic-dictionary-argument-effects-human/)
and [`JSON`](../../examples/specification/check/generic-dictionary-argument-effects-json/)
companions check `effect.missing_public` with `details.inferred_effects` containing
`stdio` and an `effect_provenance` note at the wrapper call. Their public caller
that declares `stdio` receives no diagnostic.

A wrong value-argument count reports `core.call_arity_mismatch` at the call.
For an explicit generic direct call, a `generic_declaration` related note
identifies the selected declaration and its ordinary binder count. Its
`details.facts` retain `expected_argument_count` and `actual_argument_count`.
Rejected value arity does not commit tentative completion of enclosing locals.
The checked
[`arity human`](../../examples/specification/check/generic-cross-module-explicit-arity-human/)
and [`arity JSON`](../../examples/specification/check/generic-cross-module-explicit-arity-json/)
cases check those counts and cross-file context.

An argument incompatible with a fixed explicit substitution uses the existing
`type.mismatch` at the failed value expression. Its explicit-call context
contains an `explicit_instantiation` note for the type-applied callee followed
by a `type_parameter_declaration` note for each callee binder in declaration
order. When a fixed substitution is an enclosing function's rigid parameter,
the applicable rigid-parameter provenance precedes those explicit-call notes.
For example, a rejected `identity<T>(0)` inside `caller<T>` first identifies
`caller`'s expected `T`, then the explicit call and `identity`'s declared binder.
These notes do not move provenance into the primary mismatch message.
Unresolved explicit type names retain `name.unresolved`; an incompatible result
context retains the ordinary `type.mismatch`. The checked
[`human`](../../examples/specification/check/generic-explicit-direct-calls-human/)
and [`JSON`](../../examples/specification/check/generic-explicit-direct-calls-json/)
cases corroborate primary spans and related locations. The
[`cross-module human`](../../examples/specification/check/generic-cross-module-explicit-calls-human/)
and [`cross-module JSON`](../../examples/specification/check/generic-cross-module-explicit-calls-json/)
cases corroborate imported declaration/binder provenance, unchanged local
completion after a rejected nested instance, visibility and shadowing failures,
concrete effects, and cross-module recursive groups. The
[`source-dependency human`](../../examples/specification/check/generic-cross-package-explicit-calls-human/)
and [`source-dependency JSON`](../../examples/specification/check/generic-cross-package-explicit-calls-json/)
cases also check the dependency-owned declaration and binder notes, nominal
mismatches, rejected private and unexported access, independent argument
diagnostics, and unchanged local completion. The checked
[`boundary human`](../../examples/specification/check/generic-explicit-boundaries-human/)
and [`boundary JSON`](../../examples/specification/check/generic-explicit-boundaries-json/)
cases also check recursive-call provenance through monomorphic aliases,
contract callback arguments, and selected handler operations. Those paths retain
the changing call as the primary location and the selected generic declaration
as related context. They also check the existing `effect.missing_public`
diagnostic when concrete effects reach a public caller through a private wrapper
or a transported callback. Grouping a qualified contract callback does not
move a recursive-call diagnostic to that callback: the primary span remains
the changing explicit type argument, with the selected generic declaration as
related context. Rejection of an enclosing explicit call also leaves no derived
mismatch at a later compatible completion of an outer local, even when an
argument-local alias was completed by a successful nested call. The checked
[`recovery human`](../../examples/specification/check/generic-explicit-recovery-and-contract-groups-human/)
and [`recovery JSON`](../../examples/specification/check/generic-explicit-recovery-and-contract-groups-json/)
cases fix the diagnostic count, primary spans, and related provenance together.

A cyclic dependency component formed by selected same-module or imported
module-value references reports one `value.module_initializer_cycle` at the
deterministic reference that closes the cycle. Its details contain
`phase: "type_check"`, the referring declaration `name`, and the referenced
`target`. Related entries first list every participating declaration with kind
`cycle_declaration`, ordered by declaration identity and then source location.
They then list every dependency within the component with kind
`cycle_reference`, ordered by source identity, target identity, and reference
location. Every such entry carries the corresponding declaration or reference
span. A reference to a colliding module-value identity selects no declaration
and cannot create a cycle diagnostic from an arbitrary member of the
collision. The checked same-module
[`cycle human`](../../examples/specification/check/module-value-initializer-cycle-human/)
case covers the rendered primary location and related-note order; the checked
[`cycle JSON`](../../examples/specification/check/module-value-initializer-cycle-json/)
case covers the structured details and spans. The checked cross-module
[`human`](../../examples/specification/check/module-value-cross-module-cycle-human/),
[`reordered human`](../../examples/specification/check/module-value-cross-module-cycle-human-reordered/),
[`JSON`](../../examples/specification/check/module-value-cross-module-cycle-json/),
and
[`reordered JSON`](../../examples/specification/check/module-value-cross-module-cycle-json-reordered/)
cases additionally fix transitive quarantine and the same locations after
source and import reordering. The quarantine suppresses diagnostics that would
otherwise arise from direct and multi-hop dependents reading unavailable
module values. The checked bare-import cycle
[`human`](../../examples/specification/check/module-value-bare-imported-cycle-human/),
[`reordered human`](../../examples/specification/check/module-value-bare-imported-cycle-human-reordered/),
[`JSON`](../../examples/specification/check/module-value-bare-imported-cycle-json/),
and
[`reordered JSON`](../../examples/specification/check/module-value-bare-imported-cycle-json-reordered/)
cases fix the same primary and related locations when ordinary import exposure
selects an edge and an aliased package-distinct namesake remains healthy.

A function type in a module value annotation uses the ordinary effect-list
diagnostics. An unbound row tail reports `effect.row_unbound`, and an unknown
effect label reports `effect.unknown`. Their details identify the boundary as
`module_value_type`.

A public module value annotation that recursively names a private type reports
`type.public_annotation_private` at the written type occurrence. Its closed
details contain `boundary: "public_module_value"`, the declaration `name`,
`written_type`, and `resolved_type`. Related entries identify the
`private_type_declaration` when available and then the
`public_module_value_boundary`. The checked
[`human`](../../examples/specification/check/module-value-public-annotation-visibility-human/)
and
[`JSON`](../../examples/specification/check/module-value-public-annotation-visibility-json/)
cases fix the rendered and structured forms.
A private type alias produces this diagnostic even when its terminal target is
public. In that case, `resolved_type` and the `private_type_declaration` related
entry identify the written alias declaration. Nested aggregate occurrences use
the same rule. The checked private-alias
[`human`](../../examples/specification/check/module-value-private-alias-annotation-human/)
and
[`JSON`](../../examples/specification/check/module-value-private-alias-annotation-json/)
cases fix the direct and nested forms.
Annotation resolution uses the imports of the module that declares the value.
It retains the selected type's package and module identity when producing
private-declaration context. An exact written import path takes precedence over
a same-spelled type in the declaration owner's module. The imported type's
identity therefore controls whether the annotation is public; a bare type name
continues to select the owner's type. If the annotation does not resolve from
that owner, the checker instead reports `name.unresolved` at the written type.
An equal type spelling in the consuming package or another package does not
change that diagnostic into `type.public_annotation_private` or supply
private-declaration context. The checked imported-owner
[`human`](../../examples/specification/check/module-value-imported-annotation-owner-human/)
and
[`JSON`](../../examples/specification/check/module-value-imported-annotation-owner-json/)
cases cover package-distinct imports and their private declaration identities.
The checked owner-package fallback
[`human`](../../examples/specification/check/module-value-owner-package-fallback-human/)
and
[`JSON`](../../examples/specification/check/module-value-owner-package-fallback-json/)
cases cover this diagnostic boundary. The checked exact-import collision
[`human`](../../examples/specification/check/module-value-exact-import-owner-collision-human/)
and
[`JSON`](../../examples/specification/check/module-value-exact-import-owner-collision-json/)
cases cover the same-spelled owner boundary and the absence of derivative
unresolved or ambiguity diagnostics.

An available module value selected as a call target reports
`type.not_callable` at that target. Its details identify `call_target` as the
failed constraint and `module_value` as the selected non-callable kind. Related
context identifies the selected declaration. The checked
[`numeric-constants-invalid`](../../examples/specification/check/numeric-constants-invalid/)
case covers this diagnostic for an imported standard-library constant and the
ordinary type mismatch produced when a `Float` constant is returned as `Int`.
An unavailable same-module
identity still reserves its name, but a call through it does not emit
`type.not_callable`, select declaration context, or fall through to another
callable. Diagnostics from independently checked call arguments remain.
An unavailable imported module value exposes neither a bare nor a qualified
name. With no other eligible declaration, either read reports
`name.unresolved`. For a bare name or a qualified path that selects one target
module, a valid imported value with the same name remains selectable without
`name.ambiguous`, and a valid imported function remains callable without
`name.ambiguous` or `type.not_callable`. These results also apply when a module
value initializer contains the read. If a failed imported candidate initially
makes that initializer ambiguous, removing the failed candidate selects the
valid namesake. A dependent declaration that then satisfies its annotation is
available to importers, so their reads produce ordinary type results rather
than derivative unresolved or ambiguous diagnostics. If a declaration in a
cyclic candidate-dependency component recovers and then fails again, the
checker keeps every declaration in that component unavailable. It retains the
diagnostics from the recurring failure even though the final quarantined state
can no longer reproduce them. Reads from rejected declarations remain
unresolved, while declarations outside the component retain independently
valid facts. An intrinsic failure that remains continuously unavailable does
not reject otherwise valid declarations in its candidate component and does
not add recurring-failure diagnostics. Duplicate declarations, invalid-cased
declarations, and initializer cycles do not recover when imported availability
changes. Conversely, a public
function or function alias withheld by a signature-visibility failure does not
make a same-named imported module value ambiguous or unresolved. An available
public function or alias still makes the bare name ambiguous. A same-module
function or alias collision continues to withhold its module value after an
imported dependency causes that module's availability to be checked again; its
importers emit neither a derivative ambiguity nor `type.not_callable` for the
withheld value.
When module-value lookup reports `name.ambiguous`, each contributing import has
one `import_candidate` related entry at the import declaration. Entries are
ordered by resolved package, module, and candidate kind rather than source or
import order. A bare collision identifies whether each candidate is a module
value or function and gives its qualifying alias. A qualified exact-path
collision identifies every package-distinct selected import before member
visibility or availability is considered, so private, missing, and unavailable
members retain the same complete package-origin context. The package, resolved
module, candidate kind, message, and span remain present in JSON; human output
renders the same package-disambiguating messages. The checked imported-lookup
and exact-member ambiguity cases cover value reads, call targets, reversed
imports, and mixed function/module-value candidates.
The checked
invalid-import exposure
[`human`](../../examples/specification/check/module-value-invalid-import-exposure-human/)
and
[`JSON`](../../examples/specification/check/module-value-invalid-import-exposure-json/)
cases cover bare and qualified initializer reads, published and withheld
function collisions, owner rechecks, valid-namesake selection in both import
orders, and recurrent diagnostics from a rejected cyclic component.
An exact test companion that explicitly imports its target may read an
available private module value without `name.unresolved`. An unavailable
private value remains unresolved, and a module value that depends on that read
remains unpublished. The same read from an ordinary source or a companion for
another target also reports `name.unresolved`.
The checked companion initializer
[`human`](../../examples/specification/check/module-value-companion-private-access-human/)
and
[`JSON`](../../examples/specification/check/module-value-companion-private-access-json/)
cases cover access. The unavailable-target
[`human`](../../examples/specification/check/module-value-companion-private-unavailable-human/)
and
[`JSON`](../../examples/specification/check/module-value-companion-private-unavailable-json/)
cases cover invalid-target and dependent suppression, while the wrong-target
[`human`](../../examples/specification/check/module-value-companion-private-wrong-target-human/)
and
[`JSON`](../../examples/specification/check/module-value-companion-private-wrong-target-json/)
cases cover rejection.
Explicit type arguments on the call target preserve both outcomes, and the
primary span covers the complete type-applied callee. The checked typed-call
cases cover the selected declaration, details, related context, primary span,
and absence of an unresolved-call diagnostic in
[`human`](../../examples/specification/check/module-value-typed-call-human/) and
[`JSON`](../../examples/specification/check/module-value-typed-call-json/)
output. The checked
[`unavailable typed call`](../../examples/specification/check/module-value-unavailable-typed-call-json/)
case covers name reservation and independent argument diagnostics.

A public function alias whose target selects an available module value reports
`name.kind_mismatch` at the alias declaration. The primary message identifies
the target as a module value rather than a function. Its details contain
`phase: "name"`, the alias `node_id`, `expected_kind: "function"`,
`actual_kind: "module_value"`, and the written `target`. A target that is
missing, ambiguous, invalid, quarantined, or otherwise unavailable retains
`name.unresolved` instead. The checked
[`human`](../../examples/specification/check/module-value-function-alias-kind-human/)
and
[`JSON`](../../examples/specification/check/module-value-function-alias-kind-json/)
cases cover bare same-module and qualified written-import targets.

An accepted parse-clean module immutable value declaration does not produce a
diagnostic. Unsupported initializers, annotation mismatches, visibility
failures, unresolved references, and dependency cycles retain their focused
diagnostic families and block checked output. The
[source-surface specification](source-surface.md#module-immutable-value-declarations)
defines the accepted declaration syntax and execution boundary.

An unresolved call target that uses one of the
[removed compiler-known network spellings](name-resolution.md#removed-network-call-spellings)
reports one `name.unresolved` diagnostic. The primary message and `details`
retain the ordinary unresolved-call shape. When the source module has no
explicit import whose alias is `net`, the diagnostic adds these spanless
related entries in order:

| `kind` | `message` |
| --- | --- |
| `network_import_migration` | ``Import the exported network module with `use net from "std"`.`` |
| `network_effect_migration` | ``Declare the nominal `net::IO` effect for functions that use network operations.`` |
| `network_handler_migration` | ``At the application boundary, handle `net::IO` with `net::system()`.`` |

An unknown `net::...` spelling outside the removed set, an unresolved value,
or a module that already has a `net` import does not receive these migration
entries. The related context does not add a second diagnostic.

`veln check --json` reports an over-limit cleanup form as
`parse.cleanup_nesting_limit`; the parser error makes the envelope status
`error`. A `defer` token used where an expression is required reports
`parse.expected_expression` at the token, with expression parser context and
skip-token recovery. Recovery preserves the boundary of a following
declaration. An unterminated `begin` or block `defer` reports
`parse.begin_missing_end` or `parse.defer_missing_end`. The missing cleanup
delimiter does not consume an enclosing declaration's closing `end`, an
enclosing `if` expression's following `else` branch, or an enclosing `match`
expression's following arm. It does not merge a following top-level
declaration into the failed body. If that declaration is a malformed public
module `let`, output retains both the cleanup diagnostic and
`parse.module_value_declaration`; recovery also preserves the next top-level
declaration.

A short `defer Expr` requires an expression operand. A missing operand reports
`parse.expected_expression` with parser context `defer_statement`; a bare
`let` is not a valid operand. The short form has no separate closing `end`.
An unclosed operand instead reports the expression's own delimiter failure,
including `parse.begin_missing_end`, `parse.match_missing_end`, or
`parse.group_expression` for a missing `begin`/`match` `end` or grouping `)`.
Recovery preserves a following top-level declaration and the lossless source
tokens rather than absorbing the declaration into the operand.

An omitted final `else` is valid syntax and does not produce
`parse.if_missing_else`. Empty or comment-only written branches still report
`parse.if_branch`, and a missing conditional `end` reports
`parse.if_missing_end`. The [conditional source contract](source-surface.md#conditional-expressions)
distinguishes omission from an empty explicit fallback. Conditional headers
require a logical newline before their direct body; a missing boundary reports
`parse.expected_newline` at the unexpected token, or at a zero-width end-of-input
span when the header ends there. Missing-condition, missing-body, missing-end,
and conditional newline diagnostics keep the primary message on the failed
fact. They provide the conditional opener and repair guidance in a related
entry with `kind: "syntax_context"`, `message`, and the opener's `span`; human
output renders that entry as a located note.

If input ends immediately after `if`, an `if` or `else if` condition, or `else`,
the parser reports the missing newline, body, and conditional `end` at end of
input. A bare
`if` also reports `parse.if_condition`. The parser preserves the lossless source
tokens for these incomplete inputs. Branch-result type mismatches identify the
tail expression, or the final unit-valued `let` / `defer` line, rather than the
whole sequence.

An incomplete `satisfy` clause in a branch-local `let` reports ordinary syntax
diagnostics even when the source ends without a final newline. A missing
candidate reports `parse.satisfy_candidate`, a missing `=>` reports
`parse.satisfy_arrow`, and an empty predicate reports `parse.satisfy_predicate`.
The unclosed conditional also reports `parse.if_missing_end` with its opener
context. Diagnostic spans remain within the input, and lossless tokens are
preserved. If a sibling branch or a following declaration is present, recovery
keeps it available. The example at
`examples/specification/fmt/direct-conditional-satisfy-eof-parse-gate/` checks
syntax-error exit status, human opener context, and preservation of all
selected files through the [format command's parse gate](command-fmt.md).

An incomplete `perform` operand in a branch-local `let` or short `defer`
reports syntax diagnostics rather than aborting parsing, including at end of
input without a final newline. The failed part determines the diagnostic:

| Incomplete part | Diagnostic |
| --- | --- |
| Missing effect or operation path | `parse.perform_expression` with message ``perform expression requires `Effect::operation` ``; a missing path segment also reports `parse.name_path` |
| Missing opening argument delimiter | `parse.perform_expression` with message ``perform expression is missing `(` `` |
| Missing closing argument delimiter | `parse.perform_expression` with message ``perform expression is missing `)` `` |
| Missing separator between arguments | `parse.perform_argument` with message ``perform argument is missing `,` or `)` `` |

Several failures can be reported for the same incomplete operand. An unclosed
conditional still reports `parse.if_missing_end` with its opener context.
Diagnostic spans remain within the input, and lossless tokens are preserved.
Recovery leaves a following sibling branch and top-level declaration available
rather than consuming them as arguments. Nested, complete argument expressions
retain their own delimiters.

When a conditional inside a function has only one closing `end` before the
next function or handler declaration, recovery reserves that `end` for the
enclosing function and reports `parse.if_missing_end` at the start of that
reserved `end`. The next declaration remains separate. This recovery rule
applies with either an omitted or an explicit final `else` and does not depend
on indentation. A call such as `handler()` after a complete conditional is not
a handler declaration and does not cause `parse.if_missing_end`, even when a
local `let` with or without a type annotation precedes the call. The call remains
in the enclosing function under the
[source boundary rules](source-surface.md#conditional-expressions).
The checked
[`conditional recovery example`](../../examples/specification/check/unit-conditionals-recovery/)
verifies the diagnostic IDs and spans before following functions. Parser tests
in `crates/veln-syntax/src/tests/conditional_boundaries.rs` also check recovery
before handler declarations with ordinary or contextual names, the reserved
`end` diagnostic span, the following-call distinction with intervening locals,
and lossless tokens.

A non-unit branch in a conditional without a final `else` reports
`type.mismatch` at the incompatible expression. The primary message names the
expected `()` and actual type. A related entry with kind
`expected_type_origin` points to the enclosing conditional and explains that
omitting the final `else` requires unit-valued branches. A non-`Bool` condition
instead reports `type.mismatch` at that condition with expected type `Bool`.
The checked `examples/specification/check/unit-conditionals/` and
`examples/specification/check/unit-conditionals-human/` examples exercise the
type failures and the rendered omitted-else context.

Malformed handler expressions use focused parse diagnostics:

| Failure | Diagnostic |
| --- | --- |
| Missing `with`, missing handler application, missing application parentheses, or a block form without a newline after `with` | `parse.handle_expression` |
| Empty terminated handler list | `parse.handle_entry_required` |
| Missing entry comma or newline | `parse.handle_entry` |
| Missing comma or closing parenthesis in handler arguments | `parse.handle_argument` |
| Missing terminated-list `end` | `parse.handle_missing_end` |

These diagnostics retain the ordinary parse details for the handler-expression
context, including the expected token or form and the selected recovery. A
missing list `end` does not consume an enclosing function `end`, an enclosing
`if` branch, an enclosing `match` arm, or a following top-level declaration.
An unclosed handler-argument delimiter also leaves both the terminated handler
and enclosing declaration boundaries available to recovery. A diagnostic that
requires a synthetic end-of-expression token stops at that collected expression
boundary; its span does not extend into a following top-level declaration.

A handler declaration with `handles` followed by another identifier that can
start its effect target reports `parse.expected_token` at the first `handles`.
Its message is `expected for`, its `details.expected` value is `["for"]`, and
its recovery strategy is `skip_token`; recovery treats the first `handles` as
the former separator and retains the following member path as the target. A
handler declaration that omits the separator reports the same diagnostic at
the effect target with `insert_token` recovery. That target can itself be the
ordinary identifier `handles` or a qualified path beginning with `handles::`.
Both recoveries retain the optional retained-effect list and the boundary of a
following declaration.

Malformed function declaration binder lists use focused parse diagnostics.
Empty lists, duplicate names, an ordinary binder after an effect binder,
multiple effect binders, a bound or applied binder, another invalid entry, and
a missing separator
report `parse.empty_function_binder_list`,
`parse.duplicate_function_binder`, `parse.type_binder_after_effect`,
`parse.multiple_effect_binders`, `parse.function_binder_bound`,
`parse.function_binder_entry`, or `parse.function_binder_separator`,
respectively. A generic test, variadic
function, or `callsite` function reports `parse.generic_test_declaration`,
`parse.generic_function_variadic`, or `parse.generic_function_callsite` at the
unsupported binder, variadic parameter, or modifier. A second effect binder
reports `parse.multiple_effect_binders` at its redundant `effect` keyword,
including when its name is missing. `parse.function_binder_bound` marks the
rejected `:` or `<`. If the same malformed list also requires
`parse.function_binder_separator`, that diagnostic follows the bound diagnostic
and marks the token where a separator or closing angle was required. The
[function declaration binder rules](source-surface.md#function-declaration-binders)
own delimiter ownership, parameter-boundary selection, and syntax-tree
recovery.
The checked
[`generic function binder recovery`](../../examples/specification/check/generic-function-binder-recovery-json/)
case covers the resulting diagnostic order and primary spans.

Malformed integer literals use `parse.integer_literal` with the complete
numeric candidate, parser context, accepted form, and non-cascading recovery;
related notes may identify the accepted digit set or prefix. A `0b` or `0B`
candidate containing `p` or `P` remains a malformed integer candidate rather
than becoming a Float candidate. A lowercase-prefix candidate reports the
invalid binary digit, while an uppercase-prefix candidate reports the
unsupported prefix. Invalid literal shift counts use
`type.invalid_shift_count` with `operator`, `actual_count`, `minimum_count`, and
`maximum_count`. In ordinary expressions, contracts, and hole predicates, the
span is the count expression. In a schema field `where` predicate or
schema-level `validate` predicate, the span is the containing predicate clause.

A malformed decimal- or hexadecimal-exponent Float candidate reports
`parse.float_literal` at the complete candidate span with `Float literal has
invalid syntax`. An accepted Float spelling whose nonzero value rounds to
infinity or zero uses the same diagnostic id and complete span. Its message
distinguishes a value that is too large for a finite `Float` from a value that
is too small for a nonzero `Float`. Details use `float_literal` as the parser
context and retain the complete Float token as `unexpected`. Invalid syntax
expects a decimal or hexadecimal Float literal. Overflow expects a finite
Float value, and nonzero underflow expects a nonzero Float value. Recovery uses
`none`, drops no tokens, and supplies no repair candidate. The checked
[`float literal range errors`](../../examples/specification/check/float-literal-range-errors/)
case fixes the human messages.
The checked
[`Float exponent literal errors`](../../examples/specification/check/float-exponent-literal-errors/)
case covers decimal and hexadecimal malformed, overflow, and underflow forms.
The checked
[`Float exponent literal error JSON`](../../examples/specification/check/float-exponent-literal-errors-json/)
case fixes the invalid-syntax details for both exponent grammars.
The checked
[`Float literal range error JSON`](../../examples/specification/check/float-literal-range-errors-json/)
case fixes the overflow and underflow details.

An ordinary executable `Int` `/` or `%` with a divisor that evaluates to zero
under the [constant integer admission rule](types.md#constant-integer-divisor-admission)
reports one error of kind `type` at the divisor expression. The details contain
`operator` with the operator spelling and numeric `divisor: 0`. One related
entry has `kind: "operation"` and the span of the complete operation.

| Operator | Diagnostic ID | Primary message | Related message |
| --- | --- | --- | --- |
| `/` | `type.division_by_zero` | `division divisor is zero` | `Division operation is here.` |
| `%` | `type.remainder_by_zero` | `remainder divisor is zero` | `Remainder operation is here.` |

The [`human`](../../examples/specification/check/integer-zero-divisors-human/)
and [`JSON`](../../examples/specification/check/integer-zero-divisors-json/)
checks cover the divisor spans and related context for literal and computed
zeros. A recovered `Int` alone does not produce this diagnostic. For example,
`(true + 1) % (1 - 1)` reports the operand mismatch, not a zero divisor. If an
independent result establishes `Int`, both the divisor and the unrelated
error can be reported. For example, with `type Box` declaring `Box(Int)`,
`let Box(n) = Box(true)` reports a payload `type.mismatch`, and `n / 0`
still reports `type.division_by_zero`. The declaration fixes the payload
type despite the mismatch. If a constructor pattern is invalid, its recovery
bindings do not establish `Int` for the divisor check. This includes errors
in a sibling payload pattern, such as a binder that conflicts with a visible
binding. See [divisor type evidence](types.md#constant-integer-divisor-admission)
for the `let` and `match` distinction after `defer` captures a binding.
For example, if `Pair` carries `Int` and `{n: Int}`, `Pair(n, {n: true}) => n / 0`
reports a pattern type mismatch but does not report `type.division_by_zero`
for `n / 0`. The exclusion also
applies when the operand invokes a callable obtained from an invalid pattern.
A record pattern that names an absent field in a sibling payload reports
`type.field_missing` and does not establish `Int` for the operator, in either
a `let` or a `match`. An absent field outside the selected constructor can
report `type.field_missing` without suppressing the divisor error from a
valid selection. The check in
`examples/specification/check/integer-zero-divisor-constructor-pattern-conformance/`
contrasts those diagnostics with the divisor errors for matching fields.
A type argument supplied only by context likewise does not establish `Int` through
a valid pattern. The
`examples/specification/check/integer-zero-divisor-pattern-selection/`
and `examples/specification/check/integer-zero-divisor-constructor-provenance/`
checks verify both which diagnostics are emitted and their spans.

The same distinction applies to record fields. Without a record annotation,
`{n: 1, n: missing + 1}.n / 0` reports `name.duplicate`, `name.unresolved`,
and `type.division_by_zero`. Reversing the fields still reports the two name
errors but not a zero divisor: the first field supplies only a recovery type.
When two record arms disagree on the type of the selected field, the type
mismatch remains, but the disagreement prevents a zero-divisor diagnostic
for an operation on that field. The
JSON check in `examples/specification/check/integer-zero-divisor-selection-conflicts/`
contrasts this with an unresolved field and a mismatch in an unselected field.
A failed ordinary generic invocation can report an argument error and a
zero-divisor error if its fixed written result establishes `Int`. Selecting
a record field or a `Result` success value can preserve this evidence, even
when all arms fail and the ordinary join has no established result type. A
matching constructor pattern can also select a fixed payload from a failed
call's written ADT result. An `Int` selected through a field, local callable
result, or `?` from that payload can trigger the divisor diagnostic without
admitting the scrutinee or the pattern binding. No constructor pattern is
needed when the failed call itself returns a written record containing a
callable. With `fixed` returning `{f: fn() -> Int}`, `let f = fixed(true, false).f`
followed by `f() / 0` reports the original argument mismatch and a divisor
error at `0`, with `f() / 0` as the related operation. With `f() / 1`, only
the original error remains. When both arms of an `if` end in a failed
call, both argument mismatches remain. Selecting `f` from the joined result
with dot access or a record pattern still reports one divisor error at `0`
with the same related operation. The
[`fixed generic call check`](../../examples/specification/check/integer-zero-divisor-fixed-generic-calls/)
covers these diagnostics and spans. A valid pattern can also select the written
payload after a binding read or through an enclosing constructor, as described
in the [type evidence rules](types.md#constant-integer-divisor-admission).
If the original argument is `x / 0` and the arm evaluates `n / 0` with that
payload evidence, each division reports its own divisor span and related
operation. Replacing only `n / 0` with `n / 1` leaves the argument diagnostic.
The
[`saved payload check`](../../examples/specification/check/integer-zero-divisor-saved-generic-payloads/)
and
[`projected payload check`](../../examples/specification/check/integer-zero-divisor-projected-generic-payloads/)
check each divisor span and its operation note separately, including when
failed result arms agree on a record field or compiler `Ok` payload before a
pattern selects the dividend. If written types conflict at the selected
record field or `Result` success path, the original branch errors remain
but conflicting evidence does not justify an additional zero-divisor error.
For example, if two failed nongeneric calls have written results `{n: Int}`
and `{n: Bool}`, reading `n` from their joined result does not justify a
divisor error at `0` in `value.n / 0`, in either arm order. If the other arm
provides no type for `n`, or disagrees only on a different field, an
independently established `Int` for `n` still gives the divisor error.
Likewise, a written type from a refused constructor argument can justify a
diagnostic after selecting its own payload, but not after selecting a
sibling payload that shares its type parameter. The
[`selection conflict check`](../../examples/specification/check/integer-zero-divisor-selection-conflicts/)
asserts the diagnostic set and divisor spans for both boundaries. The
[`compound payload`](../../examples/specification/check/integer-zero-divisor-compound-payloads/)
and [`callable record alias`](../../examples/specification/check/integer-zero-divisor-callable-record-alias/)
checks cover callable payloads selected through a constructor pattern.
An error-type mismatch at `?` also does not erase independent evidence from
its success type. In contrast, `Err` does not establish `Int` just because
context supplies that success type. Reading an unannotated local or alias
bound to that `Err` does not make the type independent. See
[constant integer divisor admission](types.md#constant-integer-divisor-admission)
for the selected type rules and checked examples. These are static diagnostics,
not runtime failure records.

A type available only for recovery does not establish an additional mismatch
at a dependent call. For example, a comparison using the result of a fixed
call rejected because of a divisor error in its `if` or `match` argument
cannot supply a conflicting `Bool` bound to a generic call. The
check in `examples/specification/check/integer-zero-divisor-probe-recovery/`
reports the original divisor error without that derived mismatch.
Independent mismatches are still reported. The check in
`examples/specification/check/integer-zero-divisor-value-recovery/`
reports a mismatch when an admitted `task::spawn_with` result has type
`Task<Int>` but the caller expects `Int`. Likewise, an omitted private return
from a `match` cannot cause a caller result mismatch if a literal test requires
a scrutinee block with a discarded divisor error. The
[`dependent-call check`](../../examples/specification/check/integer-zero-divisor-dependent-calls/)
reports the divisor error in that case and a result mismatch in the nonzero
control. It also checks that saving a block's result and passing it to a call
does not hide a refused evaluation before the block's tail. A wrong-arity
inferred generic call reports both the arity error and any divisor error
in its supplied arguments. The
[`private publication check`](../../examples/specification/check/integer-zero-divisor-private-recovery-publication/)
contrasts refusal of a required argument, which withholds dependent result
evidence from private inference, with refusal confined to a surplus argument,
which can leave an independent caller result mismatch visible. See
[private inference](types.md#inference-rules) for the publication boundary.

A [module immutable value initializer](types.md#module-immutable-value-initializers)
can report `type.remainder_by_zero` with the same span, details, and related
note for a literal integer zero divisor of `%`. This can accompany
`value.module_initializer_unsupported` or an operand mismatch; it does not
mean the initializer was checked as executable code.

Function and test contract predicates and hole `satisfy` predicates retain
`type.remainder_by_zero` for literal zero divisors, with the same diagnostic
shape. Decimal, binary, hexadecimal, parenthesized, and negated zero literals
qualify. Computed zeros do not trigger that predicate diagnostic; see
[contracts](contracts.md#predicate-usage-and-validation) and
[`satisfy`](holes.md) for their separate arithmetic boundaries. A `%` divisor
of `0.0` reports only its operand `type.mismatch`. Schema validation
predicates reject `%` as unsupported syntax.

An invalid remainder operand preserves the diagnostic for the operand itself.
A missing field in a contract predicate uses `contract.field_missing`; the
same failure in `satisfy` uses `hole.satisfy_field_missing`. A prefixed
non-`Int` operand uses `type.mismatch`. A non-`Int` leaf nested in arithmetic
inside the operand also uses `type.mismatch`, and its primary span selects the
leaf instead of the enclosing arithmetic expression. When the operand appears
inside `%` in a call argument, that specific failure is selected before
checking whether the enclosing call result is a valid Boolean predicate. These
failures do not add a generic contract or `satisfy` type-mismatch or
unsupported-construct diagnostic.

An unresolved public type-alias target reports `name.unresolved` at that alias
declaration. Its details contain `phase: "name"`, the alias `node_id`,
`expected_kind: "type"`, and the written `target`. A function target reports
`name.kind_mismatch` at the alias declaration with the same fields and
`actual_kind: "function"`. These target diagnostics remain present when a
same-named alias declaration resolves successfully. The later declaration
independently reports `name.duplicate`, so source order does not suppress the
invalid declaration's target diagnostic.

Malformed variant-refinement-shaped type text uses
`parse.variant_refinement_type`. The
[malformed variant-refinement forms](source-surface.md#malformed-variant-refinement-forms)
define the rejected source shapes. The primary span selects the incomplete or
misplaced separator, segment, generic delimiter, or type argument. Parser
recovery retains the surrounding declaration and lossless source tree. This
diagnostic does not assert that a structurally valid base or final name resolves
semantically.

For a structurally complete refinement with an ASCII-lowercase final segment,
`parse.variant_refinement_type` remains first. Semantic recovery then reports
`name.invalid_case` on carriers classified for casing analysis. A unique
initial-only constructor repair suppresses lookup and
`type.variant_refinement_unknown` failures caused only by that casing, retains
the constructor identity, and permits independent arity, base, union,
visibility, and assignability diagnostics. A repair with no unique result
retains only independently selected identities and suppresses
constructor-dependent failures. Diagnostics keep written-alternative and
per-alternative check order, including when one parse diagnostic is emitted
during source loading and another is emitted after semantic recovery. Recovery
never validates the annotation. The same rules apply independently to every
union alternative and when the base and final segment both need unique
initial-only repairs. A non-generic lowercase qualified path remains ordinary
named-type text unless base resolution selects its refinement interpretation.
When a uniquely recovered lowercase refinement is a named generic argument,
its complete semantic type can instantiate the enclosing refinement base for
an independent union comparison. The output order is the parse diagnostic,
the final-segment casing diagnostic, and then `type.variant_union_base` on the
later outer alternative. That union diagnostic names the fully instantiated
outer bases in its closed details and relates the earliest outer base. It does
not add `type.invalid_annotation` solely because the recovered inner final was
lowercase. A missing, ambiguous, mixed-base, or otherwise incomplete nested
refinement does not instantiate an enclosing base for this comparison.
The parse diagnostic retains the annotation's declaration context. A recovered
test result uses `parser_context: "test_return"`; an ordinary function result
uses `parser_context: "function_return"`. The checked
[`immediate test-result`](../../examples/specification/check/adt-variant-refinement-test-return-immediate-recovery-json/)
and
[`delayed test-result`](../../examples/specification/check/adt-variant-refinement-test-return-delayed-recovery-json/)
outputs fix that distinction. The checked
combined-casing
[`human`](../../examples/specification/check/adt-variant-refinement-combined-case-recovery-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-combined-case-recovery-json/)
outputs fix parse-first ordering, both casing failures, retained constructor
identity, visibility, related context, and closed detail objects. The checked
[`human`](../../examples/specification/check/adt-variant-refinement-lowercase-final-recovery-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-lowercase-final-recovery-json/)
outputs fix the ordering, final-segment spans, retained identity, suppression,
closed existing detail objects, mixed exact and recovered union alternatives,
and a recovered generic non-ADT base with canonical declaration provenance.
The nested generic argument
[`human`](../../examples/specification/check/adt-variant-refinement-nested-lowercase-recovery-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-nested-lowercase-recovery-json/)
outputs fix the outer-alternative span, expected-base related span, diagnostic
order, suppression, and fully instantiated closed union-base details.
The focused ambiguous-repair
[`human`](../../examples/specification/check/adt-variant-refinement-lowercase-final-ambiguous-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-lowercase-final-ambiguous-json/)
outputs verify that a non-unique constructor repair retains only the base
identity for later union comparison.

An unresolved refinement base, with or without type arguments, uses
`name.unresolved` instead of `type.invalid_annotation`. Its primary span is the
written base path and its ordinary unresolved-name details identify the `type`
namespace. The alternative does not establish or participate in union-base
comparison, and its final segment does not receive constructor casing, lookup,
privacy, or assignability diagnostics. A declaration type parameter is instead
a known zero-arity identity: applying type arguments preserves that identity
and reports the ordinary invalid-annotation arity failure before suppressing
constructor-dependent checks. For a lowercase final, the recoverable parse
diagnostic remains first. The checked unresolved-base
[`human`](../../examples/specification/check/adt-variant-refinement-unresolved-generic-base-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-unresolved-generic-base-json/)
outputs fix the order, half-open spans, suppression, closed detail objects, and
the declaration-type-parameter arity boundary for lowercase and uppercase
finals.

A structurally valid refinement whose base resolves uniquely but cannot expose
a finite ADT variant set reports `type.variant_refinement_base`. The primary
span is the written base path and excludes its type arguments, `::`, and final
variant segment. Its closed details contain only `written_type` and `reason`.
`written_type` preserves the source spelling of the base and recursively
reconstructs its type arguments, including refinements nested in generic,
record, and function positions.

| `reason` | Failed fact | Related context |
| --- | --- | --- |
| `not_adt` | The resolved named type has no finite ADT variants. | A source-backed type uses `base_type_declaration` with the canonical target's `resolved_identity` and declaration span, including when the written base is a public alias or alias chain. A source-less type published by the type-syntax provider uses spanless `base_type_origin` with `resolved_identity` and `provider: "type_syntax"`. |
| `opaque` | The resolved compiler-known type intentionally hides its variants. | A spanless `base_type_origin` contains `resolved_identity` and `provider: "adt"`. |

When a final segment is unknown, resolves to a non-constructor, or names a
constructor owned by another ADT, the checker reports
`type.variant_refinement_unknown` at that final segment. This includes an
unknown name, a name that resolves as a non-constructor, and a constructor
owned by another ADT. Its closed details contain exactly `base_type` and
`variant`. Related entries identify the resolved ADT declaration and each
variant visible from the annotation, in declaration order. The first entry has
`kind: "base_type_declaration"` and contains `message`, `resolved_identity`,
and the declaration `span` when one exists. Each following entry has
`kind: "visible_variant_declaration"` and contains `message`, `variant`, the
same `resolved_identity`, and the variant declaration `span` when one exists.
All variants are visible within their declaring module. An ordinary foreign
module sees only public variants. An exact test companion with the required
explicit target import also sees the target module's private variants. A
source-less ADT uses the same entries without source spans when no declaration
locations exist.

The failed final segment retains the independently resolved base identity for
union-base comparison and declaration quarantine, whether the unknown final is
the first, middle, or last union alternative. Each repeated unknown final
reports at its own segment. Same-base alternatives before or after it do not
add `type.variant_union_base`; a later independently instantiated different
base still does. The failed final does not select a constructor. The checker
therefore suppresses privacy, assignability, and other failures that require a
selected constructor. A nested type argument that remains unresolved or
incomplete suppresses an enclosing unknown-final failure that would require
that argument to instantiate the base. A uniquely casing-recovered base keeps
the independent `name.invalid_case` before this diagnostic. A lowercase final
whose initial-only repair is ambiguous does not add this lookup diagnostic
because no constructor identity was selected.
The checked
[`human`](../../examples/specification/check/adt-variant-refinement-unknown-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-unknown-json/)
cases fix the message, final-segment span, closed details, and related-entry
order. The checked exact-companion
[`human`](../../examples/specification/check/adt-variant-refinement-unknown-companion-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-unknown-companion-json/)
cases fix the target-private variant projection and its related spans.

A variant refinement anywhere in a public function parameter or result, a
public module value annotation, or a payload of a public variant of a public
source ADT reports
`type.variant_refinement_private` when its uniquely resolved terminal ADT is
private or a selected variant is private. The written base can name the ADT
directly or resolve through a finite local or imported type-alias chain. The
check traverses named type arguments, function parameters and results, record
fields, and refinement unions. At a root annotation, a direct private base has a primary span on
the final identifier of the written base type and excludes preceding module
qualifiers. For example, `main::Secret::One` selects `Secret`, not
`main::Secret`. For a private variant of a public base, the primary span selects
the final variant segment. A record-field failure selects the complete written
refinement or refinement union at that field. The closed details contain
exactly `written_type`,
`base_type`, `variant`, `boundary`, and `exposure_path`. `boundary` is
`public_parameter`, `public_result`, `public_module_value`, or
`public_adt_payload`.
`exposure_path` starts with the boundary object. A parameter path contains
`kind: "parameter"` and its `name`; a result path contains `kind: "result"`.
A module-value path contains `kind: "module_value"` and its `name`.
Each traversed field then contributes `kind: "record_field"` and its `name`.
Named arguments and function positions contribute `type_argument` with a
zero-based `index`, `function_parameter` with a zero-based `index`, or
`function_result`. A refinement union contributes `union_alternative` with a
zero-based `index`. An ADT payload path starts with `kind: "adt_payload"` and
its `type`, `variant`, and `field`. Separate structural positions therefore
retain distinct deterministic paths.

For an alias-qualified failure at a root annotation, the primary span selects
the outermost alias identifier. At a record field, the complete refinement or
refinement-union span remains primary. For nested named type arguments and
function positions, the primary span selects the outer written structural type
occurrence. In every position, `written_type` retains the source-written
refinement. Related entries identify each `type_alias_declaration` from
outermost to innermost, then the
`private_type_declaration` or `private_variant_declaration`, and then the
`public_parameter_boundary`, `public_result_boundary`,
`public_module_value_boundary`, or `public_adt_payload_boundary`. A private
declaration entry uses the declaration
span from the selected ADT descriptor, including its generic arity. Another
same-module ADT with the same type and variant names but a different arity does
not supply that span. A union reports distinct inaccessible exposure paths in
written order. It removes paths with the same resolved base, canonical generic
arguments, variant, and alias declaration chain, and retains the first written
path. A direct path and each distinct alias chain remain separate. Canonical
generic arguments recursively use resolved type identities. Canonical identity
is used only when every nested type component resolves. Otherwise,
deduplication uses the complete written alternative, so distinct unresolved
arguments remain distinct while an exact written repeat retains its first
occurrence. The complete written alternative is reconstructed independently
of any bounded path display used for lookup. The declaration entry remains
present when the ADT comes from a reusable or base environment. A public alias
from an imported or reusable environment does not replace the terminal
declaration's visibility, identity, or span; its alias entry precedes the
private terminal entry under the same ordering rule.

A public function alias that directly exposes a private terminal function's
signature uses the same `type.variant_refinement_private` details and structural
traversal. Its primary span is the public alias declaration, and its message
states that the public function alias exposes the private type or variant.
`boundary` and `exposure_path` still identify the target parameter or result.
The first related entry is `function_alias_signature`, at the original signature
occurrence. Any `type_alias_declaration` entries follow, then the private type or
variant declaration, and finally `public_function_alias_boundary`. The signature
note names the target function and its parameter or result without calling the
private declaration public. Alias chains and re-exports inherit that failure;
they do not repeat the causal privacy diagnostic at every edge. The checked
[`human`](../../examples/specification/check/generic-public-alias-publication-human/)
and [`JSON`](../../examples/specification/check/generic-public-alias-publication-json/)
examples corroborate both result and parameter publication failures with a legal
neighboring scheme remaining usable.

A rejected alias also remains unavailable through an unannotated local alias:
references retain their name or call diagnostic without adding
`effect.missing_public` for an invocation through the rejected alias. The
admission-boundary examples above check this through a public alias chain.

If initial-only casing recovery uniquely selects the base ADT and the written
uppercase final segment resolves exactly, `name.invalid_case` precedes the
independent privacy diagnostic. The diagnostic's `written_type` retains the
source spelling. Ambiguous or unresolved base recovery does not produce a
privacy diagnostic. A type path nested in a root alternative's generic
arguments is checked as a distinct structural path rather than as another
direct root.
An exact final name shared by multiple variant declarations in the selected
ADT is also ambiguous for this privacy check. That alternative produces no
privacy diagnostic and does not by itself quarantine the public function; the
duplicate declaration retains its independent `name.duplicate` diagnostic.
Another union alternative with a unique private identity still produces its
privacy diagnostic and quarantines the function.
If the base has invalid generic arity but its ADT and final constructor
identities are unique, the existing arity diagnostic precedes the independent
privacy diagnostic. Union comparison and assignability diagnostics that
require an instantiated base remain suppressed.
An invalid annotation in a sibling named-type argument, function parameter or
result, nested type argument, or sibling alternative of the same root union
also precedes but does not suppress an independently provable privacy
diagnostic. Structural traversal retains this recovery. An effect row
does not stop traversal of a later structural child. An invalid square-bracket type position reports
`type.invalid_annotation` and does not make a record nested inside the brackets
a visibility path. A later direct record field still reports its independently
provable privacy diagnostic with its own `exposure_path`. A named type in a
field that does not form refinement syntax can share a source-text prefix with
a later refinement, but the later refinement keeps its own primary span,
`written_type`, and record-field `exposure_path`. Cyclic or ambiguous aliases
do not manufacture a visibility identity. Distinct written alias paths to one
terminal variant produce distinct diagnostics, while an exact repeated path
retains its first occurrence. Exact test-companion access does not change
public-signature eligibility.

Public-ADT publication quarantine is transitive over every resolved named ADT
dependency in a public payload. This includes ordinary named types, refinement
bases, named type arguments, and dependencies reached through transparent
aliases. If a dependent payload itself refines a quarantined ADT, it reports
`type.variant_refinement_private` at that written refinement. An ordinary named
reference extends the quarantine without producing another privacy diagnostic.
The closure is independent of declaration order, terminates for recursive type
graphs, and leaves an unrelated valid public ADT published. A public function
whose parameter or result contains an ADT in the closure is unpublished without
an additional privacy diagnostic at the ordinary reference. Existing
diagnostics remain in source-span order. The checked
[`human`](../../examples/specification/check/adt-variant-refinement-public-visibility-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-public-visibility-json/)
cases fix the human messages, half-open spans, details, related context, and
ordering. The record-field
[`human`](../../examples/specification/check/adt-variant-refinement-record-visibility-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-record-visibility-json/)
cases fix nested paths, union ordering, alias notes, and accepted structural
boundaries. The structural visibility
[`human`](../../examples/specification/check/adt-variant-refinement-structural-visibility-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-structural-visibility-json/)
cases fix named arguments, function positions, ADT payloads, union path
segments, and outer structural spans. Invalid-arity overlap in function and
named-argument positions is fixed by the focused
[`JSON overlap case`](../../examples/specification/check/adt-variant-refinement-structural-visibility-invalid-arity-overlap/).
Invalid-arity recovery at a direct union root retains each written alternative
index, as fixed by the focused
[`root-union JSON case`](../../examples/specification/check/adt-variant-refinement-invalid-arity-root-union-json/).
The publication-closure
[`human`](../../examples/specification/check/adt-variant-refinement-publication-closure-human/)
case fixes a single causal diagnostic and failed command output. Focused
semantic tests in
`crates/veln-sema/src/tests/variant_refinement_annotations_and_private_results/public_visibility.rs`
and its `publication_and_recovery.rs` support verify that the ordinary payload,
alias, parameter, and result dependencies remain unpublished. The alias-qualified
[`human`](../../examples/specification/check/adt-variant-refinement-alias-visibility-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-alias-visibility-json/)
cases fix alias primary spans, source-written details, and related-note order
for parameter and result roots.
The generic-union visibility
[`human`](../../examples/specification/check/adt-variant-refinement-generic-union-visibility-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-generic-union-visibility-json/)
cases verify complete alternative identity, exact duplicate removal, distinct
unresolved arguments, and nested unresolved arguments.
The long-alternative
[`human`](../../examples/specification/check/adt-variant-refinement-long-visibility-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-long-visibility-json/)
cases verify complete presentation beyond the bounded lookup display.
A failed base retains its resolved identity as semantic analysis state for
suppression and later analysis. This diagnostic recovery does not make the
invalid refinement selectable by language-service protocols. A source-less
failed base likewise retains semantic identity without a manufactured source
target. The failed occurrence does not emit variant, union,
visibility, or assignability diagnostics that require a refinable base.
When a qualified source type and a compiler-known type have the same leaf
name, the source module identity selects the source declaration. The base
diagnostic then uses that source identity and its declaration-related context;
the compiler-known descriptor does not make the qualified source path opaque
or ambiguous.
The checker continues with sibling alternatives and nested type positions. It
retains a name, constructor, or generic-arity diagnostic when that fact is
provable without treating the failed base as refinable. A failed refinement in
one record field, generic argument, or other structural child does not stop
that traversal. A failure in one generic argument does not suppress an
independently complete union-base comparison in a later sibling argument. An
exact or uniquely casing-recovered type application in a separate sibling
position still reports its independently provable generic-arity failure.
Within one refinement union, the earliest independently instantiated base
identity and canonical generic arguments establish the expected base. Each
later independently instantiated base is compared with it in written order. A
different ADT identity or different canonical generic arguments report
`type.variant_union_base` at the complete later alternative. An unknown final
segment does not prevent its independently resolved base from participating in
that comparison. An alternative without a comparable base does not establish
or clear the expected base. In particular, every nested named type must resolve
uniquely before the enclosing base can participate. An unresolved or ambiguous
nested name therefore does not establish the expected base. An in-scope
declaration type parameter is resolved in that declaration context and remains
eligible for comparison.
It remains distinct from a same-spelled nominal type. The type parameter keeps
its source spelling in diagnostic details, while the nominal type uses its
stable qualified identity when that qualification is needed to expose the
conflict. A compiler-known type and a source-declared nominal type with the
same leaf spelling also retain different identities. Diagnostic details keep
the compiler-known spelling concise and qualify the source type to expose the
conflict. Adding or renaming a source declaration whose name does not occur in
the union annotation leaves the expected-base selection and reported conflicts
unchanged. Its closed details contain exactly
`expected_base_type` and `actual_base_type`. The expected type is the earliest
independently instantiated base. The actual type is the base of the conflicting
alternative. These values use concise canonical names
when those names distinguish the bases. When equal concise names would hide a
different nominal identity, the conflicting position uses its stable qualified
identity. Each rendered base retains its complete generic argument list when
the conflicting base constructors have different arities. Nominal-identity
disambiguation recurses through variant refinements, record fields, and
function parameters and results inside an invariant generic argument. Matching
unit positions in that output use the source spelling `()`.
Record arguments compare fields by name rather than written field order, and
nested refinement arguments compare their selected variant sets rather than
written alternative order. These reorderings do not report a union-base
failure. If same-named record fields instead contain conflicting nominal
identities, `expected_base_type` and `actual_base_type` preserve the field order
written in their respective alternatives while qualifying the conflicting
identities.
One
`expected_variant_union_base` related
entry points to that earliest alternative and explains that it established the
union base. Each later conflict reports separately. An alternative that cannot
be instantiated does not participate in the comparison and does not suppress
an independently complete later pair. Its independently provable generic-arity
failure remains before the later union-base failure in written-alternative
order. A mixed-base union makes its annotation invalid. When it occurs in a
function, effect operation, handler, or ADT
constructor signature, every type exposed by that declaration is unknown to
its body and consumers. These boundaries suppress only diagnostics derived
from the rejected signature. Other independently provable declaration
diagnostics also remain.
When a nested type argument remains unresolved or incomplete, the checker still
reports an enclosing base-eligibility failure that can be proved from the
enclosing base identity alone. It suppresses an enclosing annotation or
final-segment failure that would require the incomplete child to form a valid
type.
The checker visits each written type-path occurrence once during recovery.
Repeated traversal of one source span does not duplicate its diagnostic, while
equal path text at distinct spans remains distinct and can report once at each
span.
When separate union alternatives independently produce failures, their
base diagnostics follow the alternatives' written order. Within each
alternative, the checker reports casing before base resolution, generic arity,
base eligibility, final-segment resolution, and visibility. Casing applies to
the complete alternative, including qualified type arguments. A base failure
from an earlier alternative therefore precedes a nested casing failure from a
later alternative, and that casing failure precedes the later alternative's
base failure. Diagnostics from unrelated checker families retain their
established relative order and can remain between the casing and base failures
of one alternative. The checked human and JSON cases below preserve the full
sequence around unrelated public-signature and casing diagnostics as well as
refinement failures.
When one alternative has an unknown final segment and its retained base also
differs from the union base, `type.variant_refinement_unknown` precedes
`type.variant_union_base`. The union-base diagnostic still uses the complete
alternative as its primary span. An unknown final with the established base
does not interrupt comparison of a later alternative. The checked
unknown-refinement human and JSON cases above preserve these recovery outcomes,
the diagnostic order, and both spans.
An independently provable generic-arity failure keeps
`type.invalid_annotation` instead of adding the base diagnostic. This applies
to exact and uniquely casing-recovered source-backed or source-less base types;
the invalid-annotation span covers the complete structural refinement spelling.
Unresolved, ambiguous, private, and wrong-kind bases also retain their existing
diagnostics.
The checker applies this contract to function and test parameters and results,
local annotations, ADT payloads, effect-operation parameters and results,
handler parameters, schema fields, and explicit call type arguments. A failure
in a declaration annotation prevents publication of usable typed state. An
invalid parameter supplies no expected argument types to callers and is unknown
inside its declaration body. An invalid result supplies no return expectation
to its body and no result type to callers. These quarantined types do not cause
derivative assignability diagnostics. The declaration-level rule applies to an
ordinary function, one effect operation, one handler, or one ADT constructor:
if any parameter, result, or payload annotation in that declaration has a base
failure, every parameter, result, or payload type exposed by that declaration is
unknown. Declaration identity and independently provable declaration
diagnostics remain available. A schema with such a field does not expose a
generated helper through the existing schema eligibility boundary. Invalid-name
function-value recovery and function aliases expose this same quarantined
callable signature; they do not restore sibling parameter or result types.
The same quarantine runs before private result inference when the source-backed
base declaration comes from the reusable standard environment. Its related
note retains the standard-library declaration span. An omitted result that
calls the invalid declaration does not inherit that declaration's written
result type. If no independent fact establishes a result, inference keeps it
unknown instead of producing a derivative mismatch in a later consumer.

Lowercase prospective bases without type arguments remain ordinary named-type
source text. Type arguments before the final `::Variant` make the refinement
structure explicit, so a lowercase generic base leaf is preserved for semantic
recovery. If changing only that preserved base leaf to the required case
identifies exactly one type, the checker reports `name.invalid_case`, retains
that identity, and performs the independent eligibility check on carriers
classified for casing analysis.
Explicit expression type arguments remain casing-silent, but their base
eligibility is still checked independently. A source type declaration with no
variants, a source-less non-ADT type, or a compiler-known opaque type therefore
also reports `type.variant_refinement_base`; a refinable ADT continues to
final-segment checking without an eligibility failure. If recovery does not
identify exactly one base, the checker does not manufacture an eligibility
diagnostic or retained identity. When casing and eligibility use the same base
span, the casing diagnostic precedes the eligibility diagnostic.
The checked
[`human`](../../examples/specification/check/adt-variant-refinement-base-diagnostics-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-base-diagnostics-json/)
cases cover source-backed, source-less, and opaque bases in declaration
annotations and explicit call arguments, related provenance, recovered-casing
overlap including a correct-arity generic base, occurrence-scoped downstream
suppression, declaration quarantine, and arity precedence.
The focused
[`filesystem opaque-identity`](../../examples/specification/check/filesystem-io-opaque-identities/)
case independently checks that a compiler-known opaque resource alias reports
`type.variant_refinement_base` with reason `opaque`, while attempted source
construction remains unresolved.
The reusable-base and union-overlap
[`human`](../../examples/specification/check/adt-variant-refinement-base-overlap-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-base-overlap-json/)
cases cover standard-environment declaration provenance, quarantine before
omitted-result inference, and a failed union alternative before, between, and
after two successfully instantiated alternatives.
The focused union-base
[`human`](../../examples/specification/check/adt-variant-union-base-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-union-base-json/)
cases fix later-alternative spans, closed base details, earliest-alternative
context, repeated conflicts, recursively nested nominal-identity display,
invariant generic arguments, declaration-type-parameter and nominal-type name
collisions, compiler-known and source-nominal name collisions, isolation from
unrelated source declaration names, complete base rendering across different
generic arities, and arity recovery before an independent later conflict.
The focused
[`reordered JSON`](../../examples/specification/check/adt-variant-union-base-reordered-json/)
case fixes order-independent record and nested-refinement comparison plus
per-alternative record-field order in conflict details.
The checked nested-recovery
[`human`](../../examples/specification/check/adt-variant-refinement-nested-recovery-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-nested-recovery-json/)
cases cover independent enclosing base failures, nested generic-arity failures,
suppression of failures derived from an unresolved or incomplete child type,
one diagnostic per
written path occurrence, and independent diagnostics for equal paths at
distinct spans.
The qualified source-collision
[`human`](../../examples/specification/check/adt-variant-refinement-qualified-source-collision-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-qualified-source-collision-json/)
cases verify that qualified source declarations win over same-spelled
compiler-known type identities and retain source declaration provenance.
The checked nested-casing
[`human`](../../examples/specification/check/adt-variant-refinement-nested-casing-diagnostics-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-nested-casing-diagnostics-json/)
cases fix the per-alternative precedence when a non-ADT generic base contains a
uniquely recovered invalid-cased qualified type argument.
The checked declaration-quarantine
[`human`](../../examples/specification/check/adt-variant-refinement-declaration-quarantine-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-declaration-quarantine-json/)
cases cover ordinary functions, effect-operation, handler, ADT-constructor, and
schema carriers, including retained independent diagnostics and absent
sibling-derived mismatches. For ordinary functions, invalid parameter or result
annotations quarantine sibling parameter types, return expectations, and named
result bindings used by contracts. Recovered invalid-name function values use
the same quarantined parameters and result. The cases reject derivative
`type.mismatch` and `contract.type_mismatch` diagnostics. The constructor coverage uses direct,
one-hop alias, and transitive-alias views of the same quarantined variant; every
view suppresses the derivative payload mismatch.

A value whose complete ADT variant set is not assignable at a direct local,
argument, branch, arm, result, or generated schema encode boundary reports
`type.variant_mismatch` at that value expression. The primary message states
the actual and expected types. The diagnostic renders the two sides
independently: an unambiguous
explicit alias spelling is preserved only on the side that supplied it, and an
expected alias never relabels an inferred actual type. Conflicting alias
provenance uses the target ADT's canonical display name, including when the
conflicting singleton or union refinements cover the complete ADT domain and
render as its base type. The same rule applies when direct and nested
constructor payload contributions infer one type argument. The checked
[`alias diagnostic case`](../../examples/specification/check/adt-variant-refinement-alias-presentation-diagnostics-json/)
and
[`exact payload diagnostic case`](../../examples/specification/check/adt-variant-refinement-invariant-alias-presentation-diagnostics-human/)
cover these presentation boundaries. Details contain `phase`, `node_id`, `actual_type`, `expected_type`,
declaration-ordered `expected_variants`, `excluded_variants`, and `constraint`.
`excluded_variants` is an object with `form` and `variants`. The `listed` form
contains the declaration-ordered excluded finite set. The
`all_except_expected` form uses an empty `variants` array and states that every
base-ADT variant outside `expected_variants` is excluded, without copying the
complete ADT declaration into each diagnostic. A `variant_exclusion` related
note renders that fact for human output. One `expected_type_origin` related
note identifies the declaration or local annotation that supplied the
expectation. When a compiler-known helper or generated schema encode helper
infers a parameter expectation from the call, the note instead identifies that
helper at the call site. A nested structural incompatibility with no truthful
finite variant exclusion reports ordinary `type.mismatch`. Alias display
differences do not create such an
invariance failure: when invariant arguments have the same resolved type, an
outer finite-set or base-to-refinement exclusion remains
`type.variant_mismatch`, with independent alias spellings in `actual_type` and
`expected_type`. The same classification applies when named arguments are
assignable under the resolved constructor's selected variance. For example, an
actual
`Option<State::Ready>::None` or base `Option<State::Ready>` where
`Option<State>::Some` is expected reports the outer exclusion as
`type.variant_mismatch`. A nested refinement that fails ordinary assignment
instead reports `type.mismatch`; its actual type preserves the inferred nested
refinement. This includes assigning an inferred named aggregate with an
invariant refined type argument to the corresponding type that uses the base
ADT, or supplying `Option<State>::None` where
`Option<State::Ready>::Some` is expected. Record fields and every argument of
compiler-owned immutable `Option<T>`, `Result<T, E>`, `List<T>`, `Vec<T>`, and
`Dict<K, V>` use covariance. A covariant source-ADT parameter has the same
argument direction, while a contravariant parameter reverses it, an invariant
parameter requires resolved structural equality, and an irrelevant parameter
does not compare the argument. Widening an inferred singleton-refined position
through a covariant parameter produces no diagnostic when the outer variant set
is also compatible. A comparison rejected by the selected parameter
classification reports `type.mismatch`. Compiler-owned covariance requires the
resolved compiler-owned identity. A source or imported constructor with the
same displayed name instead uses its own checked classifications, and its
aliases retain those classifications. Distinct nominal owners remain
incompatible. An invariant atomic provider state also rejects a same-spelled
source-owned state and a state type whose record argument omits retained fields
with ordinary `type.mismatch`. The checked
[`atomic state nominal boundary`](../../examples/specification/check/filesystem-io-atomic-state-nominal-boundary/)
case covers those rejections. The checked
[`dependency-source-adt-variance-diagnostics`](../../examples/specification/check/dependency-source-adt-variance-diagnostics/)
case covers the rejection after a direct dependency payload selects an
invariant classification. The [type rules](types.md#source-adt-parameter-classifications)
own dependency classification and refresh behavior. During aggregate
inference, a structurally inadmissible later
contribution reports `type.mismatch` at that contribution. This includes an
unrelated outer identity or a mismatched function arity or variadic shape. The
rejected contribution changes no admitted aggregate join state. A later valid
contribution continues from the last admitted state. When every contribution
has a compatible shape but a required bounded join or meet has no unique
contributed result, inference retains the contributions until the aggregate is
complete. An omitted local then reports `type.local_inference_incomplete`; an
omitted private result reports `type.private_inference_incomplete`. In both
cases the `inferred_type` is `unknown`, rather than a partially resolved
function or named type. A contribution that already produced a diagnostic also
leaves the join state unchanged and does not produce a derivative aggregate
mismatch. A rejected call or constructor expression follows this rule even
when recovery can determine its refined result type from the resolved
declaration. An `if` branch or `match` arm that produces a diagnostic is
likewise excluded from its inferred result join. If that control-flow
expression contributes to an enclosing aggregate, its recovered result type is
excluded from the enclosing join too. The current
[`bounded-inference diagnostic companion`](../../examples/specification/check/bounded-function-inference-diagnostics/)
checks the local and private incomplete-inference forms and the ordinary
incompatibility diagnostics produced by an unusable explicit context. The
current [type inference rules](types.md#inference-rules) define how direct and
nested payload occurrences contribute lower, upper, equality, or irrelevant
constraints. When an equality constraint or a lower-to-upper comparison rejects
a payload, the diagnostic reports the conflicting selected and contributed
types. When the complete concrete payload shape is incompatible, the diagnostic
instead reports the resolved payload shape as expected and the supplied payload
type as actual. This includes a different outer named constructor and a record
that omits required fields. When an explicit expected constructor supplies an
argument that the payload constraints cannot select, the checker validates that
argument against every retained lower, upper, and equality constraint. An
incompatible payload reports `type.mismatch` at that payload. None of a rejected
payload's occurrences update any constructor type argument, accumulated
constraint, or alias presentation, so a later payload is checked against only
the constraints that were complete before the rejected payload. The checked
[`constructor generic constraint diagnostic case`](../../examples/specification/check/constructor-generic-constraint-inference-diagnostics/)
covers this boundary in ordinary and private inference, including atomic
rollback when one payload contributes to several constructor type arguments
and context-free ambiguity for direct named lower bounds without a bounded
join.
When a required bounded join or meet is unavailable, or no effective occurrence
constrains an argument, a context-free constructor reports
`type.inference_ambiguous` instead of a payload mismatch. If an earlier error
leaves the value untyped,
`type.variant_mismatch` is omitted.

Without a concrete expected component or result type, same-constructor
`Option`, `Result`, `List`, `Vec`, or `Dict` contributions recursively join
their covariant arguments. A structurally inadmissible nested contribution
reports ordinary `type.mismatch`. A compatible nested argument whose bounded
join has no unique result instead leaves the enclosing inference unresolved
and produces the applicable incomplete-inference diagnostic at the omitted
binding or private result. The accumulated join state keeps every previously
admitted argument, refinement, and alias presentation unchanged. A later valid
contribution can resolve the retained bounded join.
The checked
[`compiler-owned covariant inference diagnostic`](../../examples/specification/check/compiler-owned-covariant-inference-diagnostics/)
covers that failure and preservation boundary for named constructors. The
[`structural record join diagnostic`](../../examples/specification/check/structural-record-joins-diagnostics/)
covers the same unchanged-state outcome when a corresponding field is
structurally inadmissible. A compatible field whose bounded join has no unique
result instead remains admitted under the incomplete-inference rule above.
Complete records with different field-name sets use the contributed-candidate
rule from the
[type inference specification](types.md#inference-rules); they produce no
diagnostic when that rule selects a unique result. Before candidate selection,
every shared field path must remain compatible. An invariant or irrelevant
named argument mismatch on a shared path reports `type.mismatch` at the later
contribution and leaves the admitted bounds and alias presentation unchanged,
even when the records have different field-name sets. The checked bounded-
inference diagnostic companion above covers this record-width rejection and a
subsequent valid contribution.
When different outer aliases contributed to one compiler-owned join, a later
diagnostic renders the joined type with the compiler-owned canonical name. The
checked
[`compiler-owned alias presentation diagnostic`](../../examples/specification/check/compiler-owned-covariant-alias-presentation/)
covers `actual_type` rendering for both contribution orders.

An ordinary `type.mismatch` caused by a nested assignment keeps the failed
value expression as its primary span and keeps the complete outer types in
`actual_type` and `expected_type`. Its `nested_incompatibility` detail contains
the first failed `path`, the `comparison_direction`, and the
`expected_declaration` span when the expectation came from a source
declaration or annotation. `expected_declaration` is `null` when no source
declaration constraint contributes and the expectation was inferred from an
expression or aggregate, or when a generated schema operation supplied the
expected type. A source constructor's concrete
payload type keeps the payload declaration span in context-free and
outer-context projections; the constructor call or outer annotation remains
the separate expected-type origin. This does not suppress an
`expected_type_origin` related note: that note can still identify the
inference or operation boundary that supplied the expectation. Each path
element is one of the following tagged objects:

- `named_argument` or `function_input`, with a zero-based `index`;
- `record_field`, with a `name`;
- `variadic_element`, `function_result`, or `effect_set`.

The direction is `expected_accepts_actual` for ordinary covariant comparison,
`actual_accepts_expected` after a function-input, variadic-input, or
contravariant-parameter reversal, and `exact_match` for an invariant argument.
Each nested contravariant position reverses the current direction, so two
reversals restore `expected_accepts_actual`. For named types with the same
resolved identity, an incompatible argument is selected before an outer
base-to-refinement or finite-refinement exclusion. That argument failure emits
the ordinary `type.mismatch` with its nested path; only compatible arguments
leave the outer exclusion eligible for `type.variant_mismatch`.
A `nested_type_incompatibility` related note renders the same path and
direction. When `expected_declaration` identifies a source declaration, the
related note carries that declaration span; otherwise, it has no span. A
separate `expected_type_origin` note identifies the annotation, inference
boundary, or generated operation that supplied the expected type and carries
that origin's span. Named arguments are inspected in
declaration-parameter order. Record fields are inspected in field-name order.
Functions inspect fixed inputs, the variadic element, the result, and the
effect set in that order. Resolved identities and checked variance determine
these facts, so alias spelling and inference traversal do not change the path
or direction. The checked
[`human`](../../examples/specification/check/variance-nested-incompatibility-human/)
and
[`JSON`](../../examples/specification/check/variance-nested-incompatibility-json/)
companions cover every path kind, reversed input comparison, expected
declaration context, direct refinement exclusion, and the generated schema
encode boundary. The whole-analysis
[`human`](../../examples/specification/check/generic-function-variance-whole-analysis-human/)
and
[`JSON`](../../examples/specification/check/generic-function-variance-whole-analysis-json/)
companions check that named-argument, function-input, and effect-set failures
are retained when the analysis publishes no checked program or partial package
signature. The nested-path companion covers the variadic-element and function-
result members of the same closed incompatibility set.

Generated schema encode boundaries additionally inspect corresponding fields
of anonymous records and corresponding arguments of `Option`, `List`, `Vec`,
`Dict`, and `Result`. When the boundary supplies the expected record type, a
list or vector literal checks each item with that schema expectation, a
dictionary literal checks each value with it, and `Some`, `Ok`, or `Err` checks
its payload with it. If every other inspected position is assignable, a base
ADT or excluded constructor at one of those nested refined positions reports
`type.variant_mismatch`; `actual_type`, `expected_type`, and the exclusion facts
describe that innermost ADT comparison. A missing record field, unrelated type,
unsupported container shape, or another non-variant mismatch makes the whole
comparison an ordinary `type.mismatch`. This recursive diagnostic selection is
specific to generated schema encode boundaries and follows a generated encode
helper through an immutable local binding. An ordinary function value with the
same visible type uses ordinary structural assignment and reports
`type.mismatch` for a nested incompatibility.
The [type assignment rules](types.md#compatibility-and-limits) own the record,
function-input, result, and effect directions. Their rejected directions and
outer rendered types are checked by the
[`complete structural assignment diagnostic case`](../../examples/specification/check/complete-type-structural-assignability-diagnostics/).
The same rules own call-bound effect-row constraints. A rejected constraint or
argument reports the ordinary `type.mismatch` for the failed compatibility
fact. The rejected call does not emit `effect.missing_public` from a tentative
row substitution, including when its rejected result is used later. An
accepted call still contributes its instantiated row to the public-boundary
diagnostic when another argument is an ordinary call, `perform` expression, or
pipeline. A pipeline into the row-polymorphic call is checked as its first
argument. An incompatible value propagated with `?`, an invalid operator
operand, or an invalid `if` condition or branch rejects the call without
publishing that tentative row. The
[`effect-row rejection case`](../../examples/specification/check/effect-row-call-rejection/)
checks those JSON outcomes for direct and nested payload failures,
local-binding and constructor-payload rejection, escaping-result recovery, and
an accepted ordinary-call argument. The
[`argument-consistency case`](../../examples/specification/check/effect-row-call-argument-consistency/)
requires accepted prefix, `perform`, and pipeline arguments to retain their row
effects through direct and private-helper boundaries. Rejected prefix, binary,
`?`, and `if` arguments emit type diagnostics without leaking tentative row
effects. The
[`constructor-record case`](../../examples/specification/check/effect-row-call-constructor-record-payload/)
requires `type.mismatch` without `effect.missing_public` from the rejected
row-bearing sibling, while its accepted control retains the concrete row. The
[`schema-argument case`](../../examples/specification/check/effect-row-call-schema-arguments/)
requires accepted `decode`, `encode`, and `validate` arguments to retain the row
diagnostics inferred through private helpers.

Ordered handler lists apply the
[handler effect rule](effects.md#effect-labels) before the public-boundary
diagnostic is produced. An outer entry that discharges an effect retained by an
inner handler produces no missing-public diagnostic. Reversing the entries or
retaining the effect in an outer entry argument reports `effect.missing_public`
for that retained effect, both in a public body and through a call to an
inferred private helper. In each failure, `details.inferred_effects` contains
the retained effect. The checked
[`multiple-handler-retained-effect-order`](../../examples/specification/check/multiple-handler-retained-effect-order/)
case fixes these outcomes.

Format-neutral generated decode helpers retain refinements in their parameter
and successful `Result` types, but they use ordinary structural record
compatibility. Supplying a base ADT or an excluded constructor at a refined
nested position reports `type.mismatch`, as does assigning a base-typed decode
result to a refined result. These failures do not contain the
`expected_variants` or `excluded_variants` details of `type.variant_mismatch`.
The checked
[`format-neutral decode JSON case`](../../examples/specification/check/adt-variant-refinement-format-neutral-schema-decode-json/)
covers all three boundaries.

A refinement-bearing `format binary` field requires a decoder that can either
construct an admitted variant or inspect and validate the decoded ADT tag. The
generated binary decoder has neither capability for a resolved finite ADT, so
analysis reports `schema.variant_refinement_decode_unsupported`. The primary
span is the innermost unsupported refinement. For a union, that span covers the
complete union. The diagnostic does not replace an independently applicable
invalid base or unknown-variant diagnostic.

The diagnostic details object is closed and contains only `target_type`,
`base_type`, `expected_variants`, and `decoder`. `target_type` renders the
selected refinement, `base_type` renders its written ADT base,
`expected_variants` preserves annotation order, and `decoder` names the
generated decoder selected for the schema. One `decoder_provenance` related
entry identifies the selected decoder, its `generated_binary_schema`
provenance, and the `format binary` clause that selected it. The checked
[`human capability case`](../../examples/specification/check/adt-variant-refinement-decode-capability-human/)
and
[`JSON capability case`](../../examples/specification/check/adt-variant-refinement-decode-capability-json/)
cover singleton, union, nested selection, the closed details, and provenance.

A valid constructor arm for a stable match scrutinee refines the matched place
to the constructor singleton while checking the arm. A stable scrutinee is an
immutable binding written as a bare name or with redundant parentheses, or a
record-field path whose base ultimately resolves to an immutable parameter,
local binding, or available qualified module immutable value. Every step in a
stable field path is an ordinary record-field access. A qualified,
multi-segment reference to an available module immutable value is also stable.
Direct and explicit-import-alias paths share one place when they select the
same package-aware declaration. A binding and its transparent local aliases
share one place. A local initialized only from a qualified module immutable
value shares that declaration's place, and the relation remains transitive. A
field path also shares its place with repeated access through transparent
aliases of the same resolved root. A different declaration, owner package,
root, or field sequence does not share that refinement.

A transparent-alias group uses the feasible domain established by all valid
facts for its one immutable value. A wider annotation on one member does not
enlarge that domain. Valid constructor arms consume one residual variant.
Binding and `_` catch-alls give every participating reference the complete
residual set. A binding catch-all identifies the complete matched value, so a
nested match through that binding refines the original place and its aliases.
Passing any participating binding or field path to a parameter that requires
its arm refinement emits no `type.variant_mismatch`. A repeated qualified
reference, an ordinary record-field path rooted at that reference, or a rooted
local for the selected module-value declaration has the same arm refinement.
Direct and import-alias-qualified field paths share that refinement only when
they select the same package-aware declaration and field sequence. Equal path
spellings selected from different owner packages remain independent. Matching
any shared form refines the others. Leaving an arm restores the prior type of
the binding, field path, or module-value declaration.

A valid same-ADT constructor excluded by the original refined domain reports
`type.match_impossible_variant` at the constructor's final name segment. Its
closed details contain only `scrutinee_type` and `arm_variant`.
`scrutinee_type` renders the stable place's effective feasible domain,
including an enclosing arm refinement, rather than a selected member's wider
declared type. Related entries identify the scrutinee occurrence and selected
ADT declaration. The checked widened-alias classifications are
[`adt-variant-refinement-match-alias-domain-diagnostics-human`](../../examples/specification/check/adt-variant-refinement-match-alias-domain-diagnostics-human/)
and
[`adt-variant-refinement-match-alias-domain-diagnostics-json`](../../examples/specification/check/adt-variant-refinement-match-alias-domain-diagnostics-json/).
The qualified module-value
[`human`](../../examples/specification/check/adt-variant-refinement-qualified-module-value-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-qualified-module-value-json/)
cases cover direct and import-alias identity sharing, bidirectional transitive
local aliases, module-rooted nested field paths, widening, nested restoration,
impossible and redundant arm classification, and computed-expression
boundaries. The module-field package-identity
[`human`](../../examples/specification/check/adt-variant-refinement-module-field-package-identity-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-module-field-package-identity-json/)
cases cover independent diagnostics for equal module, value, and field
spellings selected from different owner packages.

A valid constructor or catch-all with no residual variant reports
`type.match_redundant_arm` at the complete arm pattern. Its closed details are
`scrutinee_type`, rendered `arm_pattern`, nullable `arm_variant`, and `reason`.
The reason is `preceding_catch_all` when any earlier valid catch-all exists,
including a catch-all that was itself redundant after constructor coverage.
The first valid catch-all takes precedence for every later redundant
constructor or catch-all. The reason is `duplicate_variant` when an earlier
constructor first covered the same variant and no valid catch-all intervened.
The reason is `complete_prior_coverage` only for a catch-all reached after
constructors completed the domain and before any earlier valid catch-all.
Ordered `preceding_arm` related entries select the first valid catch-all, first
duplicate arm, or domain-completing arms. The
checked human and JSON cases are
[`adt-variant-refinement-match-diagnostics-human`](../../examples/specification/check/adt-variant-refinement-match-diagnostics-human/)
and
[`adt-variant-refinement-match-diagnostics-json`](../../examples/specification/check/adt-variant-refinement-match-diagnostics-json/).

For stable bindings, record-field paths, or qualified module values with a
refined match domain, arm validation precedes both classifications. An
invalid-cased, unresolved, inaccessible, wrong-ADT, wrong-generic-payload,
wrong-arity, or malformed arm retains its intrinsic diagnostic, contributes no
coverage, and emits neither derived classification. A pattern incompatible
with a substituted generic payload reports the ordinary `type.mismatch` at
that payload pattern. An unresolved constructor path reports `name.unresolved`
at its final name segment with `namespace: "constructor"`; the diagnostic
symbol retains the complete written path. If the rejected arm was the only arm
for a remaining variant, the match also reports the ordinary
`type.match_non_exhaustive` diagnostic.
The invalid-casing recovery used by the ordinary exhaustiveness path when the
stable-place refined-coverage path is inactive can suppress its sole
derivative missing-case diagnostic; it does not validate the rejected arm.

On the stable-place refined-coverage path, the intrinsic wrong-arity
diagnostic is `type.constructor_pattern_arity` at the complete constructor
pattern. Its closed details contain only
`constructor`, `expected_payload_count`, and `actual_payload_count`, and it has
no related entries. The primary message states the expected and actual payload
counts. Supplied payload patterns and the arm body are still checked, but the
arm cannot satisfy exhaustiveness. The same rule applies when a nested
constructor does not resolve against its
expected payload ADT or has the wrong arity, and when a nested record pattern
names a missing or duplicate field. A literal or unit payload pattern whose
type differs from the expected constructor payload emits `type.mismatch` at
that payload pattern. Its details use
`expected_type_source: "constructor_payload"`,
`actual_type_source: "literal_pattern"`, and
`constraint: "constructor_payload_pattern"`. The invalid pattern also cannot
refine the scrutinee unless every payload binding is admitted to the arm scope.
When a stable binding, record-field path, or qualified module value has a
base-ADT domain, constructor and catch-all arms still refine the same stable
place. Bindings and field paths also refine their existing aliases. Arm
validation and diagnostics retain the ordinary constructor path, payload-arity,
duplicate-arm, and exhaustiveness behavior. Such a match does not gain
`type.match_impossible_variant`,
`type.match_redundant_arm`, `name.unresolved`, or
`type.constructor_pattern_arity` from refined-domain diagnostics. Refined
coverage is inactive for a computed refined scrutinee, including a field access
rooted at a call, operator, or constructed value. It retains the ordinary match
diagnostics and does not refine bindings that contributed to the computed
value.
Invalid value-name casing, a duplicate payload binding,
parameter, or visible local, and a `callsite` binding that would shadow the
built-in call-site location keep their intrinsic casing, resolution, field,
arity, type, `name.duplicate`, or `name.callsite_shadow` diagnostic. An
impossible or redundant arm still checks its payload bindings, body, and
inherited expected result. Impossible arms retain the original scrutinee type;
redundant constructors use their original-domain singleton; redundant binding
catch-alls use the original scrutinee type. An incompatible use retains the
ordinary `type.variant_mismatch` behavior. The [type inference
rules](types.md#inference-rules) define the refinement scope and unsupported
scrutinee forms. The checked precedence and recovery cases are
[`adt-variant-refinement-match-precedence-human`](../../examples/specification/check/adt-variant-refinement-match-precedence-human/)
and
[`adt-variant-refinement-match-precedence-json`](../../examples/specification/check/adt-variant-refinement-match-precedence-json/).

An unannotated `if` or `match` whose result refinements can join under the
[type inference rules](types.md#inference-rules) emits no diagnostic. After a
finite refinement join has started, a resolved branch or arm result that cannot
join retains the ordinary `type.mismatch` contract against the base ADT rather
than introducing a control-flow-specific diagnostic. A failed contribution
with the same compiler-owned root leaves the admitted finite join unchanged. A
later compatible result continues from that state. A different root, or a
source-ADT contribution whose outer shape or exact argument constraint is
incompatible, abandons the finite join and recovers to the base ADT; later
compatible refinements do not resume it. A diagnostically failed source-ADT
result uses the same recovery after exclusion from the admitted join. This
source-ADT recovery can apply when the rejected type is complete and has the
same root. It does not apply to a compatible-shape, same-root contribution
whose recursive bounded join or meet is not yet unique. Inference retains such
contributions so a later candidate can resolve them. If the control-flow
aggregate ends unresolved, the result is `unknown` and the omitted local or
private result reports its applicable incomplete-inference diagnostic. When
the first typed result cannot start a finite refinement join, later results
retain the existing first-result expectation, mismatch, and recovery behavior.

Source identifier casing uses `name.invalid_case` with `phase`, `origin`,
`occurrence`, `name`, `name_class`, `required_initial`, and
`observed_initial`. Qualified written paths add zero-based `segment_index`.
If a qualified constructor pattern has an invalid-cased module or type segment,
that pattern does not establish constructor coverage through final-segment
recovery. The match retains an independently provable
`type.match_non_exhaustive` diagnostic. The checked
[`human`](../../examples/specification/check/identifier-casing-qualified-use-paths-human/)
and
[`JSON`](../../examples/specification/check/identifier-casing-qualified-use-paths-json/)
cases cover invalid module, type, and constructor segments.
Source-derived module paths use `origin: "source_path"`,
`occurrence: "path_segment"`, `source_path`, `source_kind`, `segment`, and
`segment_index`; `source_kind` is `regular`, `export`, `companion`,
`doctest`, or `generated`. Selected regular and companion sources may report
casing diagnostics alongside parse errors. A lowercase initial followed by an
invalid module-identifier character uses
`module.invalid_source_path`.
When a selected documentation source cannot form a canonical virtual doctest
path, the same diagnostic reports the original documentation source. That
origin produces no generated doctest diagnostic path. Analysis continues for
the other selected sources, and `veln check --json` reports each rejected
origin once alongside their diagnostics. The record has kind `module`, the
original source span, and details containing
`phase: "module"`, `field: "module_identity"`, `source_path`, and the rejected
`segment`.
Recovery diagnostics do not create cascaded unresolved-name records.

An invalid explicit import alias uses `origin: source`, `occurrence:
declaration`, `name_class: module`, and `required_initial: ascii_lowercase`.
Its primary span is the alias token. An invalid import-target segment instead
uses `occurrence: path_segment`, includes its zero-based `segment_index`, and
spans that target token. A reserved `prelude` alias also uses the alias token.
A duplicate qualifier involving an explicit alias uses the later
explicit-alias token or later implicit-leaf token, according to which import is
reported; first-binding context appears as a related note. A duplicate target
import reports the later import's written target path even when package loading
has normalized different source spellings to the same package and module
identity. The first import's target path appears as related context. Equal
written paths in distinct package origins do not produce this duplicate-target
diagnostic. If initial-only casing correction gives an invalid target the same
module identity as another import target, the later import reports that same
duplicate-target shape and the earlier target remains its related context.
This ordering follows source order even when the invalid spelling is later;
the independent `name.invalid_case` record is retained.
Parser diagnostics precede casing diagnostics for one import; reserved and
duplicate facts follow casing, while target-resolution facts stay independent.
When duplicate targets or colliding qualifiers quarantine every import for a
qualified module-value path, the duplicate diagnostics remain and the read
reports `name.unresolved`. It does not report `name.ambiguous`, because a
quarantined import is not a lookup candidate. The checked
[`human`](../../examples/specification/check/module-value-quarantined-qualified-human/)
and
[`JSON`](../../examples/specification/check/module-value-quarantined-qualified-json/)
cases fix this boundary for an implicit qualifier and an explicit alias.
When eligible imports from distinct package origins have the same exact
written path, a qualified module-value read instead reports `name.ambiguous`.
The checker selects no target module before member lookup, so member presence,
visibility, or declaration availability cannot change the diagnostic to
`name.unresolved` or select one declaration. The result is independent of
import order. The checked
[`human`](../../examples/specification/check/module-value-ambiguous-exact-member-human/)
and
[`JSON`](../../examples/specification/check/module-value-ambiguous-exact-member-json/)
cases cover public, private, and unavailable members in both orders.
If the quarantined exact path equals the importing module's own spelling, the
same duplicate and unresolved diagnostics apply. The checker does not resolve
the qualified read to the same-module value, and it does not add
`name.ambiguous` or `type.mismatch`. The checked
[`human`](../../examples/specification/check/module-value-quarantined-exact-same-module-human/)
and
[`JSON`](../../examples/specification/check/module-value-quarantined-exact-same-module-json/)
cases cover both import orders.
When correcting an invalid target
segment or alias uniquely selects one public export in the import's target
package, the casing diagnostic remains and the recovered member does not add
`name.unresolved`. The importing source's owner package selects the import;
an equal module and declaration spelling owned by another package cannot
satisfy the recovery. This applies when the member path uses either the invalid
explicit alias or the quarantined import's full written target path. For a
public ADT or constructor,
independently provable `core.constructor_arity_mismatch` and
`type.match_non_exhaustive` records remain visible. Combined module sources
retain stable source and token order. The checked target-casing
[`human`](../../examples/specification/check/explicit-import-alias-target-casing-human/)
and
[`JSON`](../../examples/specification/check/explicit-import-alias-target-casing-json/)
cases fix the target token span, casing fields, and unresolved-member
suppression. The checked
[`explicit-import-alias-combined-order-human`](../../examples/specification/check/explicit-import-alias-combined-order-human/)
and
[`explicit-import-alias-combined-order-json`](../../examples/specification/check/explicit-import-alias-combined-order-json/)
cases fix the complete observable order in text and JSON output.
The checked
[`explicit-import-alias-independent-carrier-failures-human`](../../examples/specification/check/explicit-import-alias-independent-carrier-failures-human/)
and
[`explicit-import-alias-independent-carrier-failures-json`](../../examples/specification/check/explicit-import-alias-independent-carrier-failures-json/)
cases fix the independent constructor and match records.

Companion diagnostics expose `details.companion_path` and
`details.target_path` where applicable. Private companion effect and handler
wrong-target failures use `effect.private_companion_target` or
`handler.private_companion_target`; their details include companion and target
module fields plus `reason: "companion_target_mismatch"`. Effect failures
expose `companion_path`, `companion_target_module`, and `effect_module`; handler
failures expose `companion_path`, `companion_target_module`, and
`handler_module`. Public declarations use `module.companion_public_declaration`.
Exporting a test companion uses
`manifest.invalid_export` with `field: "lib.exports"`,
`reason: "test_companion"`, `source_path`, and `companion_path`.

Source-less compiler lookup failures are spanless
`toolchain.invalid_symbol_case` diagnostics with kind `toolchain` and details
`provider`, `name`, `name_class`, and `required_initial`. Invalid or duplicate
lookup keys and standard-symbol namespace mismatches use the same shape. They
remain toolchain failures rather than source `name.invalid_case`; human
messages identify invalid or duplicate lookup keys when applicable.

Schema diagnostics cover parse rejection, primitive kind checks, field
references, validation predicates, dispatch payload eligibility, explicit
schema operation path resolution, and generated helper availability. Mapping
clauses are rejected by the parser and therefore have no current schema
mapping diagnostic. If `format binary` appears after a schema validation
clause, that clause reports `parse.schema_validation_before_format`; a
format-neutral schema without a format clause may use the same validation
position.

An unknown or forward field-predicate reference uses
`schema.field_predicate_reference`; an unknown schema-level predicate reference
uses `schema.validation_reference`. Their details identify `schema`,
`reference`, and `reason`. A decoded reference whose type is neither `Int` nor
`Bool` uses `reason: "incompatible_field_reference"` and adds its rendered type
as `actual`. Predicate operator mismatches use `type.mismatch` at the containing
predicate clause. Equality requires matching `Int` or `Bool` operands; integer
operators reject `Bool` operands.

Static failures for `validate Schema from value at offset` use
`schema.validate_expression`. The details include `phase: "body_analysis"`,
`node_id`, `schema_path`, `operation: "runtime_validate"`, and a stable
`reason` such as `unresolved_schema`, `wrong_kind`, `ambiguous_target`, or
`private_schema`; a resolved wrong-kind diagnostic also supplies
`resolved_kind`. The primary span covers the written schema path without the
`validate` keyword or either operand. `unresolved_schema` also reports an
ineligible reachable composition graph, including any binary schema or a
recursive source ADT that returns to an
active declaration with different instantiated arguments. A missing path in
`validate from value at offset` instead uses
`parse.schema_validate_expression` with `schema path` as its expected input.
The checked
[`schema-runtime-validation-targets-human`](../../examples/specification/check/schema-runtime-validation-targets-human/)
and
[`schema-runtime-validation-targets-json`](../../examples/specification/check/schema-runtime-validation-targets-json/)
cases fix the target spans, messages, stable reasons, and JSON fields. The
rejected
[`schema-runtime-validation-missing-path`](source-surface-fixtures/rejected/schema-runtime-validation-missing-path.veln)
fixture fixes the missing-path parse boundary. Runtime constructor rejection
uses `schema.variant_refinement_mismatch`, and a negative offset uses
`schema.validation_offset_invalid`. Their byte-diagnostic projection preserves
the exact `ByteOffset`, `reason`, and decoded JSON Pointer `field_path`. The
root segment has kind `schema` and the terminal declaration name; following
segments have kind `field`, including each containing composed-schema or
anonymous-record field, decimal list or vector index, and decoded dictionary
key before the rejected position. Source-ADT traversal adds the actual
constructor name followed by the declared payload name or zero-based
positional payload index as `field` segments. Direct and mutual recursion adds
those segments for every visited value occurrence, including repeated uses of
the same validation shape. The checked
[`schema-runtime-recursive-source-adt-validation`](../../examples/specification/run/schema-runtime-recursive-source-adt-validation/)
case fixes the resulting deep recursive path. The retained JSON Pointer display
escapes `~` as `~0` and `/` as `~1`. The checked
[`schema-runtime-refinement-validation-containers`](../../examples/specification/run/schema-runtime-refinement-validation-containers/)
case fixes collection indices, deterministic dictionary ordering, and escaped
dictionary keys. The checked
[`schema-runtime-refinement-validation-container-json`](../../examples/specification/run/schema-runtime-refinement-validation-container-json/)
and
[`schema-runtime-refinement-validation-container-human`](../../examples/specification/run/schema-runtime-refinement-validation-container-human/)
cases fix their structured and human diagnostic projections. Human rendering
identifies the failed fact at the offset and places the path and mismatch or
offset reason in notes.
Runtime predicate rejection uses `schema.validation_failed` at the supplied
offset. Its decoded JSON Pointer selects the containing field for a field
predicate and the current schema root for a schema-level predicate. A
predicate evaluation failure uses the same identifier, offset, and path and
adds the language-level evaluation failure to the reason instead of exposing a
host exception. The checked
[`schema-runtime-refinement-predicate-order`](../../examples/specification/run/schema-runtime-refinement-predicate-order/)
case fixes predicate precedence, paths, and reasons.
The checked
[`schema-runtime-source-adt-validation-json`](../../examples/specification/run/schema-runtime-source-adt-validation-json/)
and
[`schema-runtime-source-adt-validation-human`](../../examples/specification/run/schema-runtime-source-adt-validation-human/)
cases fix positional and named source-ADT payload projection.

Type inference diagnostics include:

- `type.local_inference_incomplete`: `slot_kind: "local_binding"`,
  `binding`, and the current `inferred_type`, including `unknown` when present.
- `type.private_inference_incomplete`: `boundary: "private_function"`,
  `slot_kind: "private_parameter"` with `parameter`, or
  `slot_kind: "private_return"`, plus `missing_fact` and `inferred_type`.
- `type.generic_signature_missing`: a private function with an ordinary type
  binder omitted a parameter or return annotation. Parameter failures use the
  parameter span and `expected_type_source: "declared_parameter"`. Return
  failures use the function span and `expected_type_source: "declared_return"`.
- `type.inference_ambiguous`: `slot_kind` is `constructor_type`,
  `empty_collection`, or `match_scrutinee`. Constructor ambiguity adds
  `constructor`, `inferred_type`, and `constraint: "constructor_type_context"`;
  empty collection ambiguity adds `collection`, `inferred_type`, and
  `constraint: "empty_collection_type_context"`; match scrutinee ambiguity
  adds `candidates` and `constraint: "match_constructor_pattern_domain"`.

The checked
[`generic-function-semantic-gap-human`](../../examples/specification/check/generic-function-semantic-gap-human/)
and
[`generic-function-semantic-gap-json`](../../examples/specification/check/generic-function-semantic-gap-json/)
cases fix the missing generic-signature projections and the related alias
source selected when multiple bare aliases expose one terminal type identity.
They also fix binder precedence over the schema namespace, ADT payload scope,
unresolved binder and unknown qualifiers, and compiler-owned descriptor shadow
classification described above.

Deferred-computation restriction diagnostics apply to both `defer Expr` and
block `defer`. Both use kind `type`, `phase: "type_check"`,
`boundary: "deferred_block"`, and one of these stable identifier and reason
pairs; the boundary value does not distinguish the source forms:

| Identifier | Reason | Failed fact |
| --- | --- | --- |
| `defer.propagation` | `result_propagation` | Postfix `?` occurs inside the deferred computation. |
| `defer.non_unit` | `non_unit_result` | The deferred operand or block result is not `()`. |
| `defer.nested` | `nested_defer` | A deferred computation contains another `defer`, including inside a nested expression block. |

Each record has one `related` entry with `kind: "repair_hint"`, a repair
message, and the containing deferred computation's span. For a short form,
that span covers the operand; for a block form, it covers the block body. The
primary span remains the specific propagation `?` token, non-unit operand or
block result, or nested `defer` keyword that failed. Human output retains the
`deferred block` terminology for both forms and renders the repair hint as a
related note rather than adding it to the primary message. Checked human
output is under
[`paired-defer-restrictions-human`](../../examples/specification/check/paired-defer-restrictions-human/).

Call-site execution-gate diagnostics use kind `type` and
`phase: "core_lowering"`:

| Identifier | Stable details | Failed fact |
| --- | --- | --- |
| `core.callsite_entry_unsupported` | `entry`, `boundary: "run_entry"` | The selected run entry declares the `callsite` modifier, but no Veln call expression can supply its hidden location. |
| `core.callsite_contract_call_unsupported` | `node_id`, `reason: "callsite_contract_call_unsupported"`, `callee` | A runtime contract on an ordinary function calls a call-site-aware function without enclosing hidden context to forward. |

The entry and contract-call records include a related
`runtime_support` note that states the unavailable runtime boundary. These
diagnostics stop `veln run` before backend launch. Direct and indirect calls in
ordinary function bodies, forwarding through call-site-aware wrappers, passing
call-site-aware callbacks to runtime-backed consumers, and direct built-in
references or call-site-aware direct calls in runtime contracts on
call-site-aware functions do not produce these diagnostics. The
ordinary-function contract diagnostic represents a deliberate boundary: its
enclosing function has no hidden call-site context to forward.

A schema declaration used as an ordinary local annotation type reports
`type.schema_reference` with `schema` and `use_kind: "local_annotation"`.
Exact-width and lowercase schema primitives in the same position report
`schema.exact_width_primitive` or `schema.lowercase_primitive` with `primitive`
and `reason: "local_annotation"`. These producer rules apply inside nested
`begin` and `defer` bodies and inside a `begin` used as a handler operation
clause.

Handler effect diagnostics use `phase: "effect"`, `boundary`, `handler`,
`handled_effect`, nullable `operation`, and `reason`. Operation-clause
diagnostics use `boundary: "handler_operation_clause"` and do not emit a
`provider`. Unknown handled effects use
`reason: "unknown_handled_effect"` and related notes containing candidate
`effect` and `operations` declarations.

Advisory hole diagnostic fields, candidate eligibility, type-match ranking,
and `satisfy` behavior are specified by [holes.md](holes.md). Candidate
application-policy fields are specified by
[repair-candidates.md](repair-candidates.md).
[Run JSON](run-json.md#runtime-failures) distinguishes the general runtime
failure for binding-sourced division by zero from located arithmetic traces.

## Limits

The envelope reports the diagnostics produced for the selected analysis set;
it does not include diagnostics from unselected sources or unloaded
dependencies. A static diagnostic envelope has no captured program stdout or
stderr fields. Human rendering and JSON serialization consume the same ordered
diagnostic records. JSON preserves their structured fields. Human `veln check`
renders the corresponding primary messages and related notes on stdout.
Other commands may send the human rendering to stderr; see their command
specifications for the output streams. Diagnostic details are extensible by
family, so consumers must tolerate omitted and newly added detail keys.

The envelope implementation is `crates/veln-diagnostics/src/envelope.rs`;
family producers and focused CLI assertions provide the executable contract.
