---
role: specification
authority: normative
specification-coverage: usage=#representative-usage; behavior=#inference-rules; limits=#compatibility-and-limits
update-when: Veln type annotations, inference, assignment compatibility, operator typing or scalar operator behavior, type-checker behavior, or the type-feature implementation boundary changes.
---

# Types

## Representative usage

This source pattern combines a generic constructor, a record annotation,
and a function effect row:

```veln
fn describe(items: Vec<String>) -> Result<{count: Int}, String>
	Ok({count: prelude_builtin::vec_len(items)})
end
```

The expected return type determines the `Ok` constructor type. A nullary generic
constructor without concrete context remains ambiguous.

This file specifies implemented type annotations, inference, assignment
compatibility, operator typing, and scalar operator behavior.

## Usage and annotations

Implemented type annotations:

- primitives: `Bool`, `Int`, `Float`, `String`, and `()`
- built-in and descriptor-backed type constructors: `Option<T>`,
  `Result<T, E>`, `List<T>`, `Vec<T>`, and `Dict<K, V>`
- standard prelude byte and codec vocabulary names: `Byte`, `ByteChunk`,
  `ByteView`, `ByteOffset`, `ByteCount`, `StreamInput`,
  `AcceptOutcome`, `StreamReadOutcome`, `DecodeStep<T>`,
  `DecodeReadiness`, `DecodeError`, `EncodeStep<TState>`, and `EncodeError`
- opaque network, filesystem-provider, filesystem-token, and byte-capability
  resource names, including public standard-package aliases that resolve to
  those resource types
- the standard structural wall-clock name `WallTime`
- records: `{name: Type, ...}`
- function types: `fn(T) -> U`, `fn(T, U) -> V`, or `fn(T, ...U) -> V`
  with optional `effects [name, ...]`
- other named type paths with optional type arguments, unless they are one of
  the arity-checked built-ins above
- a source-defined or compiler-known finite ADT singleton such as
  `State::Ready` or `Option<Int>::Some`, and a same-ADT finite set such as
  `State::Ready | State::Closed`

Angle brackets are the source spelling for type constructor arguments. Legacy
parenthesized type constructor arguments in type positions are invalid type
annotations.

`Option<T>` and `Result<T, E>` are compiler-owned built-in ADTs. `List<T>` and
source-declared ADTs use descriptor entries for constructor payload typing,
qualified and unqualified constructor names, postfix `?` result propagation for
`Result`, and finite-domain exhaustiveness. Source ADTs may be generic and
recursive through variant payloads. Constructor payload types instantiate the
declared type parameters from surrounding context and payload expressions.
Refinement annotations in source-declared payloads resolve against the owning
module like function annotations. An exact singleton payload is accepted, but
the direct-widening rule does not recurse into a payload type.
The [constructor rules `synth_constructor`, `check_constructor_payloads` and
`cons_head_context`](typing/README.md#contextual-builtin-constructors) check
builtin payload assignment and the retained variant. The analogous
[local rules `synth_source_constructor` and `check_source_constructor`](typing/README.md#contextual-local-constructors)
use the resolved source declaration. The [selected alias comparison using
`synth_source_constructor` and `check_source_constructor`](typing/README.md#inferred-payload-constructors)
uses the registered terminal source declaration for scalar payloads and
compares closed nominal payloads at the selected exposure. It does not
replace the selected result identity.
For a complete expectation of the same selected compiler-provided nominal
type, the [contextual constructor checks using `synth_source_constructor`
and `check_source_constructor`](typing/README.md#contextual-compiler-provided-nominal-constructors)
compare the singleton and payloads with the selected generic declaration.
Nullary generic constructors require surrounding type context; when no
assignment, return, call, match, or other expected type determines the omitted
parameter, inference reports an ambiguous constructor type. The
[rules `synth_constructor` and `synth_source_constructor`](typing/README.md#selected-nullary-constructors)
uses the declaration and complete argument context to derive the singleton
and empty effect row. A partial
expected ADT type does not discard bounds already obtained from a payload:
for example, a head of type `Int` completes the `Nil` tail in
`list_reverse(Cons(1, Nil))`. Concrete expected components continue to constrain
the payload. This partial-context composition is also checked with a
source-declared recursive ADT in
`crates/veln-sema/src/tests/prelude_list_schemes.rs`.

Completed constructor, aggregate and control-flow expression types are retained
from the checker for Core lowering. This includes alias-qualified empty constructors,
nested payload constraints and aggregate members whose payload context comes
from another member. Lowering consumes those checked types rather than deriving
a different instance from the first payload, element or branch. A joined
`Result` retains its completed success and error types before postfix `?`
lowering, including an earlier `Ok(None)` branch completed by a later
`Ok(Some(...))` branch. Rejected enclosing
invocations publish none of these tentative facts. The construction and
aggregate regressions in
`crates/veln-sema/src/pipeline/core_completion_tests.rs` check this boundary.

For `==` and `!=`, an independently known operand type can supply ordinary
payload context to the other operand when that operand is a nullary constructor
of the same nominal ADT. For example, comparing an `Option<String>` value with
`None`, in either order, completes that constructor as `Option<String>`; comparing
`Some(1)` with `None` supplies `Int`, not a requirement that both variants be
`Some`. Constructor lookup preserves the declaration owner, and this rule does
not use one operand as an expected type for arbitrary expressions. The
checker retains the completed constructor context for Core lowering, and a
rejected enclosing call does not publish it. Two unconstrained empty constructors
do not supply one another a default payload type and produce no executable IR.
The compiler regressions in
`crates/veln-sema/src/pipeline/core_completion_tests.rs` check retained literal
Core types, both operand orders, source ADTs, ambiguity and rollback.

The standard prelude byte vocabulary uses `Byte` for one byte value,
`ByteChunk` for an immutable owned byte sequence, `ByteView` for a bounded
immutable view into byte data, `ByteCount` for byte lengths and consumed or
produced counts, `ByteOffset` for absolute byte offsets, `StreamInput` for
incremental input events, `AcceptOutcome` for adapter-owned listener accept
decisions, `StreamReadOutcome` for adapter-owned stream read decisions,
`StreamWriteOutcome` for adapter-owned stream write decisions, and
`DecodeStep<T>` and `EncodeStep<TState>` for ordinary source-visible codec
boundary values. `StreamInput` is a public ADT with `Chunk(bytes: ByteChunk)`
and `End` variants. A zero-length `ByteChunk` inside `Chunk` remains a chunk
arrival and is not equivalent to `End`. `AcceptOutcome` is a public ADT with
`Stream(stream: NetStream)`, `End`, `DeadlineExpired`, and
`Cancelled` variants.
`StreamReadOutcome` is a public ADT with `Chunk(bytes: ByteChunk)`,
`End`, `DeadlineExpired`, and `Cancelled` variants.
`StreamWriteOutcome` is a public ADT with `Completed`,
`DeadlineExpired`, and `Cancelled` variants.
`EncodeStep<TState>` is a public ADT with `Encoded`, `Partial`, and `Invalid`
variants; its output payloads use `List<ByteChunk>` and its `Partial` variant
carries the encoder state as `TState`. Prelude helpers also construct and
append outgoing `List<ByteChunk>` values without adding a separate output-only
byte type. `DecodeError` and `EncodeError` are public structured error ADTs for
matching and inspection by ordinary source.
The constructor layout of the other byte vocabulary types is not a public
source contract; programs construct and inspect those values through the
prelude helpers in
[prelude-helpers.md#helper-signatures](prelude-helpers.md#helper-signatures).

In a function or test return annotation, a returned function type may carry its
own effect list before the enclosing declaration's effect list. For example,
`-> fn(String) -> () effects [stdio]` returns a callback that may
perform `stdio` while the factory declaration itself is pure.

A function type parameter may be variadic by writing `...T` as the final
parameter type. The marker is not an ordinary type constructor and is rejected
outside function declaration parameter syntax and function type parameter
syntax. Inside a function body, a variadic declaration parameter is bound as
`List<T>`. The [value rule `synth_reference`](typing/README.md#function-value-selection) checks that the callable retains `...T`.

Record type field lists may include a trailing comma, as in
`{name: String, count: Int,}`.

One record type annotation cannot declare the same field name twice. A
duplicate field in a record type annotation is an invalid type annotation.

The standard `WallTime` and `prelude::WallTime` annotations denote the
structural record `{unix_seconds: Int, nanosecond: Int}`. Public type aliases
that target either spelling preserve that record shape in function, local,
effect-operation, and handler annotations. Values of that type are assignable
to anonymous records requiring the same fields, and compatible record literals
are assignable to it. The type checker does not normalize or range-check those
literals; only the `time::wall_time` boundary provides normalized readings. A
source-declared ADT named `WallTime`, and an alias that targets that ADT,
remain nominal and do not acquire the standard record fields.

`NetListener`, `NetStream`, `IoOwner`, `IoResource`, `FsFilesystem`,
`FsMutableFilesystem`, `IoReader`, `IoWriter`, `IoSeeker`, `IoReaderAt`,
`IoWriterAt`, `IoCloser`, `IoSyncer`, and `FsTruncater` are opaque nominal
resource types. They have no source constructors or variants. Public standard
package aliases expose the filesystem types through `fs`, `io`, and
`io_provider`; the aliases preserve each distinct underlying identity. An
alias chain does not make a handle constructible or expose a representation.
The exported static surface and runtime limit are specified by
[Standard-library filesystem and byte IO](standard-library-filesystem-io.md).

Public functions must annotate every parameter and the return type. A function
with an ordinary type binder must also annotate every parameter and its return
type, regardless of visibility. A missing private generic slot reports
`type.generic_signature_missing` at the parameter or function declaration.
An effect-row binder alone does not impose this rule.

A private function without an ordinary type binder may omit a parameter or
return annotation only when local inference produces a concrete type for the
omitted fact. If the checker still has `unknown`, it reports
`type.private_inference_incomplete`. The JSON details identify whether the
missing slot is a private parameter or private return, name private parameters,
report the missing fact, and include the current inferred type. A function's
effect requirements follow the [effect rules](effects.md#effect-labels): a
public function must name every non-empty inferred effect, while a private
function may infer its effect set. A pure public declaration omits the clause.
Explicit empty `effects []` declaration clauses are rejected.

The [rule `factory_reference`](typing/README.md#private-callable-results)
checks finite chains of directly returned monomorphic declarations.
An omitted private result must resolve to a finite ordinary type. A function
can return another function as a value, and a finite chain of such results
retains each callable's parameter, result, and effect types. In contrast, a
factory that returns a callback whose body returns the original function can
require a result type containing itself. Different nested callable effects do
not resolve that ordinary type equation. The
[callable-result cycle boundary](effects.md#effect-labels) leaves these private
results unresolved and reports `type.private_inference_incomplete`; it does not
infer recursive types or select a result solely from a rejected consumer.
A written result annotation or an independent tail can supply a finite type
and expose an ordinary incompatibility instead. Finite callable-result chains
remain eligible for private parameter and result inference.

The optional result binding in `-> name: Type` names the return value for
postconditions, but the type annotation remains `Type`.

An ordinary function type binder introduces one rigid type parameter owned by
that declaration. The parameter is identified by its declaration and ordinal,
not by its spelling. Its name resolves in the declaration's parameter and
return annotations, local body annotations, and executable contracts. The same
spelling in another function denotes a different rigid parameter. A transparent
function alias retains the underlying declaration's parameter identities; it
does not make a caller's same-spelled rigid parameter compatible with them.
Outside the owning declaration, that spelling is an unresolved type name unless
another visible type declaration defines it. A binder with the same spelling
in an inaccessible declaration or another analyzed source does not make the
name visible and does not suppress the unresolved-name failure.

The checker validates a generic declaration once with those rigid parameters.
Returning a value of `T` as `T` succeeds. A concrete-only operation such as
integer addition on `T`, or returning a concrete `Int` as `T`, fails at the
definition. Concrete callers do not specialize the declaration or make the
operation valid. Rejected body results and concrete-only operands in bodies
or executable contracts retain their type mismatch and relate the compared
rigid parameter to its owning binder. The
[diagnostic contract](diagnostics-json.md#diagnostic-families) defines the
primary locations and ordered provenance notes.

A type parameter is an ordinary type: `T::Leaf` is an
unresolved type path, and `T<Int>` fails because a parameter accepts no type
arguments. These checks also apply when the parameter occurs as an argument of
a variant-refinement base such as `Option<T>::Some`. The checked semantic and
diagnostic evidence is in
[`generic_function_semantic_binders.rs`](../../crates/veln-sema/src/tests/generic_function_semantic_binders.rs),
[`generic_function_semantic_diagnostics.rs`](../../crates/veln-sema/src/tests/generic_function_semantic_diagnostics.rs),
[`generic-function-semantic-binders-human`](../../examples/specification/check/generic-function-semantic-binders-human/),
and
[`generic-function-semantic-binders-json`](../../examples/specification/check/generic-function-semantic-binders-json/).
The corrected nested-refinement, schema-namespace precedence, ADT payload
scope, qualifier-first lookup, compiler-owned descriptor classification,
consistent-alias, and complete-signature boundaries are checked by
[`generic-function-semantic-gap-human`](../../examples/specification/check/generic-function-semantic-gap-human/)
and
[`generic-function-semantic-gap-json`](../../examples/specification/check/generic-function-semantic-gap-json/).

Every other named type in a function annotation resolves from the function's
owning package and module. A qualified annotation selects its import before it
selects the final type. The selected module must expose a type or type alias of
the written arity that is visible from the owning declaration. An exact test
companion may use an explicitly imported private type from its target module;
other imported private types remain inaccessible. A missing or inaccessible
final type reports `name.unresolved`; the presence of the import alone does not
make that type annotation valid. The diagnostic points at the unresolved final
type when the qualifier resolves, and at the unresolved qualifier otherwise.

Functions in the embedded standard package use the same resolution and
visibility facts as application functions. Until those APIs declare retained
binders, the compiler recognizes the existing collection-helper and
`io_provider` state-helper parameter names only in their specific standard
package functions. A function with ordinary binders uses its declared binder
set instead of these compatibility names. An undeclared compatibility name in
that function remains unresolved. The compatibility names do not become
visible in another standard package function.

A function type binder is rejected when it would shadow a visible type. The
[name-resolution rules](name-resolution.md#namespaces-and-use-roles) define
which compiler-owned, source, and imported types participate in that selection,
including ownership, ambiguity, classification, and deterministic scaling
boundaries. The
[diagnostic contract](diagnostics-json.md#diagnostic-families) defines the
observable failure record and related source context.

Test declarations must use an empty parameter list and annotate the return type
as `()` or `Result<(), E>`. Their effect clause must cover directly inferred
effects; pure tests omit the clause and explicit empty lists are rejected.
Test declarations are not callable function values.

For an ordinary fixed call through a public function alias, the
[`target_public_alias` and `synth_direct_effects` certificates](typing/README.md#resolved-targets)
check the published call target separately from the terminal declaration's
signature. Renaming the public target does not change the call's parameter
obligations.

## Explicit generic direct calls

The [target rules `target_direct`, `target_local`, `target_imported`, `target_public_alias` and `target_application`](typing/README.md#resolved-targets)
distinguish a selected direct call target from a function value. For an
unannotated single-name binding that retains a scheme, the certificate uses
`target_direct` or `target_imported` to compare a declaration-spelled
initializer, and `target_local` or `target_public_alias` to compare a
selected source alias, without treating the initializer as a monomorphic value.

See the [ordered substitution rules `instance_first`, `instance_later`, `instance_record` and `instance_callback`](typing/README.md#committed-generic-instances) for the checked subset.

A fixed-arity function with ordinary binders and complete parameter and result
annotations accepts a direct `name<Type, ...>(arguments)` call to a selected
source-loaded declaration. This includes public functions in another module
or dependency package selected through an existing import. Qualified names, complete
written import paths, and module import aliases select the owning declaration,
not a different host operation with the same spelling. Ordinary import exposure
and visibility rules still apply. Explicit type arguments grant no extra access
to private functions or unimported modules and do not bypass a lexical value
binding.
Supply one ordinary type argument per binder in declaration order:

```veln
fn identity<T>(value: T) -> T
	value
end

fn both() -> {number: Int, text: String}
	let number = identity<Int>(42)
	let text = identity<String>("hello")
	{number: number, text: text}
end
```

For a public `identity` in module `library::api`, an importing module can write
`use library::api as selected` and call either
`selected::identity<Int>(42)` or `library::api::identity<String>("hello")`.
Both paths select the same declaration and its ordered binders. For a source
dependency, use `use library::api as selected from "example/library"` with
the existing dependency manifest and `[lib].exports` boundary. The same
explicit calls then instantiate that dependency-owned declaration, not a
consumer-owned namesake. An unannotated single-name local alias such as
`let f = selected::identity` retains that declaration's scheme under the
[local alias rules](#local-generic-function-scheme-aliases).

Each call independently substitutes those types throughout parameter and result
structure, including records, nested ADT arguments, variant refinements, and
monomorphic function types. A result-only binder can therefore be supplied by
`empty<Int>()` for a declaration returning `Vec<T>`. Type arguments resolve in
the caller's package, module, and rigid binder scope, with the existing type
visibility and nominal-identity rules. The declaration's signature and binder
identities remain unchanged by successful or failed calls. A rejected call also
preserves the existing incomplete type facts of enclosing monomorphic locals;
a later valid use can complete them with another type. Independent argument
diagnostics remain observable. A successful call commits compatible local
completion. This preservation also applies to transparent local aliases of the
same incomplete local. Completion through an alias introduced inside an
argument block affects shared outer-local facts even after that block ends.
A successful nested call does not make its completion permanent if the enclosing explicit call is rejected. A
successful enclosing call retains compatible completion of outer locals,
without exposing the argument block's bindings outside their lexical scope.

With `identity` as defined above, the rejected call below does not fix `xs`
to `Vec<Int>`. The later call completes `xs` as `Vec<String>` despite the
nested successful instance through `alias`:

```veln
fn first<T>(first: T, second: T) -> T
	first
end

fn recovery() -> ()
	let xs = []
	let bad = first<Vec<Int>>(begin
		let alias = xs
		identity<Vec<Int>>(alias)
	end, ["bad"])
	let good = first<Vec<String>>(xs, ["good"])
	let fixed: Vec<String> = xs
	()
end
```

The `"bad"` element produces an `Int`/`String` mismatch. Neither the later call
nor the `fixed` annotation produces a mismatch. Rejection because of the
surrounding result type, an incorrect value-argument count, or an unresolved
explicit type argument also preserves incomplete local facts. An unresolved
argument rejects the call even when its binder does not occur in a parameter
or result type.

Value arguments must be assignable to the substituted parameter types, and the
result must be assignable to its surrounding expected type. The checker can
compare an [argument refusal using `instance_first` and `instance_later`](typing/README.md#explicit-argument-refusal-without-an-instance)
without a committed instance when an independent argument refutes the fixed
parameter. Explicit arguments
are fixed: an incompatible value or result context does not widen or replace
them. Wrong type-argument counts, unresolved type names, and type arguments on
monomorphic functions are errors. Generic definitions are still checked once
with rigid parameters; a concrete call does not specialize an invalid body.
The substituted result participates in ordinary operator typing even without
an expected result annotation: `identity<Float>(1.5) + identity<Float>(2.5)`
selects `Float` arithmetic. A concrete explicit result also participates in the
existing private monomorphic signature inference: `helper(identity<Float>(1.5))`
can constrain an omitted private parameter, and a private wrapper returning
`identity<Int>(42)` can infer `Int`. This does not allow a caller's rigid
parameter to escape into a monomorphic helper signature. Calls in different
packages remain independent even when package-relative source names and call positions coincide. A dependency's
instance cannot change the inferred private parameter or result types of an
unrelated consumer call.

Within a recursive declaration group, explicit ordinary arguments must be the
caller's unchanged rigid parameters in declaration order. The group includes
dependencies through executable contracts as well as function bodies, including
known function-value arguments and monomorphic aliases of declarations.
Grouping does not change a contract callback's declaration identity:
`invoke(cycle::bounce)` and `invoke(((cycle::bounce)))` create the same
dependency when the qualifier resolves to the same declaration. Explicit import
aliases preserve that identity. Function parameters and `ensure` result
bindings shadow same-spelled declarations in their contract scope. String
literal contents and record field names are not function references.
Statically selected handler operations also form execution dependencies,
including when a helper performs the operation. Unselected operations and
lexically shadowed function names do not create those dependencies.
Self-recursion and mutual recursion cannot replace `T` by `Vec<T>` or a
concrete type. An acyclic generic helper can receive a caller's rigid type,
including inside a composite type. Concrete effects remain required, and
argument expressions retain their existing left-to-right, single-evaluation
behavior through the
[JVM boundary](execution.md#explicit-generic-call-execution).

For declarations without an effect-row binder, omitted arguments use the
inference and local completion rules below.
[Transparent local scheme aliases](#local-generic-function-scheme-aliases) support
both call forms for those ordinary-only schemes. Cross-package support requires
the dependency declaration source to be loaded; consuming only compiled artifacts
is not supported by this facility. Partial type lists, standalone
`identity<Int>` values, and higher-rank callbacks remain unsupported.
Existing compiler-known typed calls and effect-row-only functions retain their
separate rules.

### Explicit types with an inferred effect row

The [call-row rules `call_row` and `result_row`](typing/README.md#effect-rows) check a bounded
instance with a fixed ordinary argument, lower bounds and an upper bound.
The [callback rules `callback_empty`, `callback_last` and `callback_more`](typing/README.md#closed-callback-rows)
check the empty solution when the declaration supplies no bound and per-callback
lower bounds in closed instances.

A source-loaded fixed-arity declaration may bind ordinary types and one effect
row in the same signature. Supply the complete ordinary type list and omit the
row argument:

```veln
fn apply<T, U, effect E>(f: fn(T) -> U effects [...E], x: T) -> U effects [...E]
	f(x)
end

fn text(x: Int) -> String
	int_to_string(x)
end

pub fn answer() -> String
	apply<Int, String>(text, 42)
end
```

`T` and `U` are fixed to `Int` and `String` in declaration order. Only `E` is
inferred. The checker validates every callback against the complete type and
row substitution. A pure callback selects an empty row; a `stdio` callback
selects `stdio`; a callback with an enclosing rigid row retains that tail.
The existing row solver takes the least lower bound and checks every upper
bound. A call-bound row with no lower bound becomes empty, including a row
that occurs only in the result. Rows inside a written ordinary type argument
remain rigid; they do not become the callee's row, even with the same spelling.

Function-type effects nested in an ordinary type argument obey the caller's
[effect-label and row-scope rules](effects.md#effect-labels). Unknown or
inaccessible labels and unbound rows reject the written argument at its effect
entry, even when a pure value could otherwise widen to that function type.
Direct declarations, public schemes, and transparent local schemes use the
same validation and rejection rules. The [ordered substitution rules `instance_first` and `instance_later`](typing/README.md#committed-generic-instances)
compare the substitution against the closed written annotation.

Each call has an independent instance. The accepted parameter types, result
and callback rows, and owning declaration survive checked core and typed IR
lowering. The same-module, visible cross-module, and source-dependency import
rules above apply, including module import aliases and full written paths.
Definitions still require complete signatures and rigid checking. Type-changing
recursive calls remain invalid.

A wrong type or value argument count, incompatible value or callback, row upper
bound conflict, unresolved explicit type, or incompatible result context rejects
the call. Rejection publishes neither its tentative result nor its row or
checked-call instance. It also rolls back tentative completion of monomorphic
locals, including through argument-block aliases and nested accepted calls.
Independent argument diagnostics and legitimate argument-evaluation effects
remain observable. The rejected callee contributes no invocation effects; a
later valid instance can complete the same local with another type.

The same preservation rule applies to recursive callback dependencies.
[Recursive rejection evidence](effects.md#effect-labels) can retain a callback
comparison failure without publishing the rejected invocation's effects or
tentative private-type constraints. Independent written types, accepted calls,
and argument evaluation remain evidence; a recovered signature shape alone
does not certify the rejected body or an accepted checked instance.

This rule also applies to monomorphic callbacks inside records, lists, and
nested combinations of those aggregates, whether the aggregate is constructed
at the call or transported through a local or field. The aggregate does not
turn the callback into a higher-rank scheme. A valid wider callback bound still
admits the invocation and commits its argument-local completion. The
aggregate-cycle [`JSON`](../../examples/specification/check/generic-joint-public-aggregate-cycles-json/)
and [`human`](../../examples/specification/check/generic-joint-public-aggregate-cycles-human/)
examples observe rejection, independent effects, later valid instances, and
accepted controls. The
[`aggregate-value semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/aggregate_cyclic_values.rs)
also check transport through locals and fields in either declaration order.

A recovery type does not make a rejected argument valid. A `match` argument
must check each arm against the substituted parameter type; an incompatible
arm rejects the call even if the match retains that expected type for recovery.
Existing scoped [pattern refinements](#inference-rules) still apply when
checking the arms. A rejected pattern, including an incompatible constructor
payload pattern, also rejects the argument. This applies even when the
scrutinee is not a stable place and each arm result has the required type.
A nested call rejected for omitted ordinary arguments, a wrong explicit count,
or an unresolved explicit type cannot supply an accepted argument merely
because its declaration has a fixed result type. Wrapping it
in a block does not change that rule. A rejected initializer or non-tail
statement also rejects the argument block, even when its final expression has
the required type. In particular, an annotated initializer cannot select a
monomorphic value from a joint scheme, even if neither binder appears in its
callable shape. An unannotated transparent scheme alias remains valid and
inert. These argument failures prevent acceptance of an enclosing monomorphic,
explicit generic, or ordinary-inferred generic call. Rejection includes failed
ordinary-only monotype selection, an unavailable record field, invalid `?`
propagation, a non-Unit deferred result, an unresolved value or callee in an
initializer, an unsupported call form, and a rejected `let` decomposition pattern. Deferred statements
also retain rejection from their bodies, even when the deferred result is Unit.
Literal patterns, including literals nested in records or constructors, are
unsupported in `let` statements. Existing impossible, redundant, and
non-exhaustive match errors also reject the argument. Coverage
checking does not require a stable scrutinee. Pattern admission follows the
body checker's existing recovery rules: a top-level `match` literal pattern
that does not establish a refinement does not by itself remove invocation
effects. Constructor payload patterns must still match their payload types. These
argument failures do not prevent a later independent valid instance or local
completion. The
[effect rules](effects.md#effect-labels) distinguish these rejected invocations
from independently evaluated arguments.

Argument admission includes lexical context and scope completion, not just a
compatible result type. It uses the existing
[local binding identities](name-resolution.md#value-calls-and-shadowing), including
constructor payload bindings and legal replacement of a captured binding.
Static checks still apply when an initializer's value is discarded; a wildcard
does not turn an invalid annotation or ambiguous constructor into an accepted
statement. Correct operand types alone do not admit a
[constant zero `Int` divisor](#constant-integer-divisor-admission) or a literal
shift count outside `0..=63`. The
[`refuse_argument_statement` and `refuse_argument_prefix` checks](typing/README.md#refusal-in-an-argument-block)
compare propagation of operator refusals, exact unresolved or ambiguous lookups,
and wrong compiler-owned annotation arity from a non-tail argument line.
Result propagation must also satisfy the enclosing `Result` return's error type, when present; recovering the
success type does not admit incompatible error propagation.
The [deferred-computation restrictions](#inference-rules)
apply through nested blocks and branches. A normal Unit result does not permit
nested registration or result propagation from a deferred computation. A new
monomorphic local must complete before its declaring block ends; later uses
inside that block can complete `[]` or `None`, but a normal block tail cannot
hide a local that remains unresolved. Uses in nested blocks and independent
sibling call arguments can supply that completion while the declaring block
is still open. A successful enclosing call retains the compatible completion;
a rejected enclosing call discards it. Merely leaving a nested block does not
require still-pending locals from an enclosing scope to complete. Retained
function schemes do not require monomorphic completion either. Duplicate
record fields also reject an argument even when their value types agree.
Each field retains its legitimate evaluation effects. In all these cases,
rejection preserves the same transaction boundary described above, including
later completion of an outer local with a different type.

Admission uses the same operator and propagation rules as body checking.
A fixed `Int` instance such as `renamed<Int>(1)` can be used with another
`Int` operand, but a `Float` peer does not change the call's type. A `begin`
block returning the fixed instance behaves the same way; its other statements
retain their own contexts. An omitted ordinary call such as `identity(1) + 1.0`
gets the operator's `Float` result context when selecting its instance. If that context
fixes a bare result binder to `Float`, the `Int` argument is incompatible. A
numeric recovery result does not admit that invocation or an enclosing call.
See the [`op_arithmetic_context_refusal` and `op_ordering_context_refusal`
checks](typing/README.md#operator-results) for independently fixed `Float`
peers.
An independently known `Float` result shape still supplies operator context to
the other operand even when its producing invocation is rejected. The other
operand must satisfy that context before its invocation effects can contribute.
A complete explicit ordinary list fixes the shape even when the value-argument
count is wrong. A wrong ordinary type-argument count or unresolved explicit type
does not establish a fixed numeric shape. A transparent scheme created inside
an operand block retains the valid explicit list's substitution; its declaration
binder is not an unselected numeric type. Block-prefix statements supply their
normal source-order local completion to the tail's shape. This includes nested
numeric operators: an expected `Float` parameter or a neighboring `Float`
literal still constrains an omitted ordinary call inside the prefix. For
example, `fix<Float>(xs, head([]) + 1.0)` can complete `xs` before a later
`head(xs)` supplies the enclosing operator's shape; `fix<Float>(xs, -head([]))`
also uses the parameter context without a literal. A comparison's fixed
`Float` operand, such as a monomorphic call returning `Float`, supplies the
same operand context even when the comparison itself expects `Bool`.
An independently known numeric result keeps that role through unary
negation, nested arithmetic, blocks, and conditional or match results. For
example, both `head([]) < -1.0` and `-1.0 > head([])` supply `Float` context
to `head` when `head<T>(xs: Vec<T>) -> T`. Replacing `head([])` with
`identity(1)` rejects the `Int` argument under that same context; enclosing
the fixed peer in a block or conditional does not remove the constraint.
Discovering that result shape alone neither accepts an invocation nor
completes a local outside the expression being checked.
Conversely, a prefix
containing `identity(1) + 1.0` rejects that selected `Float` call argument and
supplies no tentative completion to subsequent statements. The contextual-prefix
[`JSON`](../../examples/specification/check/generic-joint-public-contextual-prefix-json/)
and [`human`](../../examples/specification/check/generic-joint-public-contextual-prefix-human/)
examples check both directions, explicit and monomorphic controls, retained
argument effects, and later completion with another type. The structured-peer
[`JSON`](../../examples/specification/check/generic-joint-public-structured-peers-json/)
and [`human`](../../examples/specification/check/generic-joint-public-structured-peers-human/)
examples check the same context and rollback rules through enclosing expressions.
A legal replacement
of a binding already captured by `defer` does not reject that prefix or erase
its numeric context. The
[source-order capture rules](name-resolution.md#value-calls-and-shadowing)
also apply when the capture is written in a preceding operand. Retaining that
lexical capture does not publish tentative monotype completion from numeric
shape discovery. The captured-prefix
[`JSON`](../../examples/specification/check/generic-joint-public-numeric-defer-json/)
and [`human`](../../examples/specification/check/generic-joint-public-numeric-defer-human/)
examples observe a rejected sibling instance and successful later completion
with another type, alongside an accepted explicit-instance control. Active match
refinements of immutable fields and module values apply to those prefix calls,
including reads through transparent aliases. They do not narrow the root's
written type or remain available after the arm ends. A rejected prefix call,
including a monomorphic declaration or local callable, supplies no tentative
completion to later statements. A value-arity error still rejects the enclosing
argument even when checked lowering reports that error later.

An initializer's result annotation can also reject a prefix call after its
parameter and effect-row constraints succeed. That rejection discards the
call's tentative argument-local completion before later statements supply a
numeric shape. For example, after `let bad: String = kept<Float>(xs)` rejects
its `Vec<Float>` result, a later `let fixed: Vec<Int> = xs` can complete the
previously empty vector as `Vec<Int>`. A subsequent `head(xs)` then supplies
`Int`, not `Float`, context to a sibling omitted ordinary call. The rejected
call's own fixed result shape remains independent of this rollback; it does
not make rejected completion available to later uses. Independent argument
evaluation and accepted sibling invocation effects remain required, while the
rejected invocation contributes none. The result-prefix
[`JSON`](../../examples/specification/check/generic-joint-public-rejected-results-json/)
and [`human`](../../examples/specification/check/generic-joint-public-rejected-results-human/)
examples corroborate these rules in both operand orders and with the expressions
in separate statements. Shape discovery alone does not commit completion or
admit a call. A rejected enclosing invocation still rolls completion back,
without erasing earlier accepted facts.

Numeric shape discovery uses the enclosing function's rigid binder scope and
[recursive-group restrictions](#explicit-generic-direct-calls), including through
public and transparent local scheme aliases. For a recursive declaration with
binder `T`, a rejected `local<Float>(xs)` cannot complete `let xs = []` as
`Vec<Float>`. A later `let fixed: Vec<Int> = xs` can still complete that local,
so a following `head(xs)` supplies an `Int` operand shape. Calling the same
recursive declaration with its unchanged rigid argument, as in
`local<T>(values)`, remains valid. The alias spelling and operand order do not
change these outcomes. The recursive-prefix
[`JSON`](../../examples/specification/check/generic-joint-public-numeric-recursive-json/)
and [`human`](../../examples/specification/check/generic-joint-public-numeric-recursive-human/)
examples corroborate rejection without leaked completion and the unchanged-rigid
control.

The numeric-shape
[`JSON`](../../examples/specification/check/generic-joint-public-numeric-shapes-json/)
and [`human`](../../examples/specification/check/generic-joint-public-numeric-shapes-human/)
examples check these boundaries, including a propagated `Float` peer and later
completion with another element type. The scoped-prefix
[`JSON`](../../examples/specification/check/generic-joint-public-scoped-prefixes-json/)
and [`human`](../../examples/specification/check/generic-joint-public-scoped-prefixes-human/)
examples also check field-alias refinements and rejected monomorphic prefixes,
with independent argument effects and accepted explicit controls. The
numeric-operand
[`JSON`](../../examples/specification/check/generic-joint-public-numeric-operand-calls-json/)
and [`human`](../../examples/specification/check/generic-joint-public-numeric-operand-calls-human/)
examples distinguish these accepted fixed instances from contextual argument
rejection, including preserved argument effects and later local completion.
A base, singleton, or complete-union `Result` operand retains its success type through
`?`, including a refined success payload. Inline constructors receive the
surrounding success context and the enclosing propagation error context.
Conversely, parsing an annotation does not certify its semantic validity:
invalid refinements and schema-only width types still reject the argument even
when an earlier phase has already reported the diagnostic. A deferred
computation's restrictions apply to a call nested inside it, as well as to a
`defer` inside an argument. Leaving that deferred scope restores the ordinary
propagation context; a separately declared callback has its own function scope.
The context-admission
[`JSON`](../../examples/specification/check/generic-joint-public-admission-contexts-json/)
and [`human`](../../examples/specification/check/generic-joint-public-admission-contexts-human/)
examples check accepted invocation effects and rejected-call state preservation.

This joint facility requires a complete explicit ordinary list on a declaration
call, a [public scheme alias or re-export](#public-generic-function-scheme-aliases),
or a [transparent local scheme alias](#local-generic-function-scheme-aliases).
It does not add omitted-argument joint inference, joint pending locals, joint
monotype function-value selection, or artifact-only consumption. Those limits also apply
when the declared effect binder is unused. An omitted ordinary list reports
`type.explicit_type_arguments` at the callee, rather than treating an unused
binder as permission for a monomorphic call. This rejection preserves the same
local state as other rejected joint calls: tentative completion from nested
argument calls is discarded, and a later valid explicit call can complete the
local with a different type. Independent argument diagnostics and evaluation
effects remain observable. The checked omitted-call
[`human`](../../examples/specification/check/generic-joint-public-omitted-effects-human/)
and [`JSON`](../../examples/specification/check/generic-joint-public-omitted-effects-json/)
examples corroborate this boundary and the separation of rejected invocation
effects from argument-evaluation effects. The
[`semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint.rs)
also check omitted-call recovery through declarations, public aliases, and
transparent local aliases, including nested argument completion.

Module-data arguments use the existing owner-aware value lookup. A qualified
immutable module value, its stable fields, and its direct transparent local
aliases retain arm-local read refinements. These facts do not escape the arm
or make an unavailable module value usable. The admission-recovery
[`JSON`](../../examples/specification/check/generic-joint-public-admission-recovery-json/)
and [`human`](../../examples/specification/check/generic-joint-public-admission-recovery-human/)
examples observe accepted module-data and literal-pattern calls, rejected
argument blocks and match coverage, and independent effects and later local
completion. The
[`semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/admission_regressions.rs)
also distinguish each rejection from its accepted control and check scoped
identity, package ownership, and unavailable module data.
The producer-admission
[`JSON`](../../examples/specification/check/generic-joint-public-admission-producers-json/)
and [`human`](../../examples/specification/check/generic-joint-public-admission-producers-human/)
examples corroborate static refusal and later independent completion. The
binding-admission
[`JSON`](../../examples/specification/check/generic-joint-public-admission-bindings-json/)
and [`human`](../../examples/specification/check/generic-joint-public-admission-bindings-human/)
examples corroborate retained invocation effects when lexical binding is valid.

The checked [`joint-call source`](../../examples/specification/check/generic-explicit-joint-calls/),
[`human diagnostics`](../../examples/specification/check/generic-explicit-joint-calls-human/),
[`JSON diagnostics`](../../examples/specification/check/generic-explicit-joint-calls-json/),
and [`execution`](../../examples/specification/run/generic-explicit-joint-calls/)
support these rules. Focused [`semantic tests`](../../crates/veln-sema/src/tests/generic_explicit_direct_calls/joint.rs)
also check rigid row preservation, failure recovery, and lowering.

The checked [`success`](../../examples/specification/check/generic-explicit-direct-calls/),
[`human failures`](../../examples/specification/check/generic-explicit-direct-calls-human/),
[`JSON failures`](../../examples/specification/check/generic-explicit-direct-calls-json/),
and [`JVM execution`](../../examples/specification/run/generic-explicit-direct-calls/)
corroborate this boundary. Substitution, failure recovery, declaration identity,
and recursion are also checked in
[`generic_explicit_direct_calls.rs`](../../crates/veln-sema/src/tests/generic_explicit_direct_calls.rs).
Cross-module ownership and substitution are corroborated by the checked
[`import success`](../../examples/specification/check/generic-cross-module-explicit-calls/),
[`human failures`](../../examples/specification/check/generic-cross-module-explicit-calls-human/),
[`JSON failures`](../../examples/specification/check/generic-cross-module-explicit-calls-json/),
and [`JVM execution`](../../examples/specification/run/generic-cross-module-explicit-calls/).
The focused
[`cross-module semantic tests`](../../crates/veln-sema/src/tests/generic_explicit_direct_calls/cross_module.rs)
also check signature queries, checked core and IR targets, caller-owned types,
package boundaries, and recursive groups. Source dependency ownership, nominal
identity, independent instances, and failure recovery are also checked by the
[`cross-package semantic tests`](../../crates/veln-sema/src/tests/generic_explicit_direct_calls/cross_package.rs),
with real manifests in the
[`cross-package execution`](../../examples/specification/run/generic-cross-package-explicit-calls/),
[`human failures`](../../examples/specification/check/generic-cross-package-explicit-calls-human/),
and [`JSON failures`](../../examples/specification/check/generic-cross-package-explicit-calls-json/).
The [`source-owner semantic tests`](../../crates/veln-sema/src/tests/generic_explicit_direct_calls/cross_package_source_identity.rs)
and checked [`source-owner inference`](../../examples/specification/check/generic-cross-package-source-identity-types/)
corroborate independent private result inference for equal package-relative
source names and call positions, including source-order and position changes
in the semantic tests.

The checked [`boundary success`](../../examples/specification/check/generic-explicit-boundaries/),
[`human failures`](../../examples/specification/check/generic-explicit-boundaries-human/),
[`JSON failures`](../../examples/specification/check/generic-explicit-boundaries-json/), and
[`JVM boundary execution`](../../examples/specification/run/generic-explicit-boundaries/)
cover the connection to existing monomorphic inference, concrete effects,
recursive dependencies, and same-owner qualified calls. The checked
[`nested recovery success`](../../examples/specification/check/generic-explicit-recovery-and-contract-groups/),
[`human failures`](../../examples/specification/check/generic-explicit-recovery-and-contract-groups-human/), and
[`JSON failures`](../../examples/specification/check/generic-explicit-recovery-and-contract-groups-json/)
cover argument-block aliases, nested completion, and grouped qualified contract
callbacks with and without a recursive cycle.

## Generic declarations as monomorphic function values

The [function value rules `synth_reference`, `select_reference` and `compatible_reference`](typing/README.md#function-value-selection) check the selected callable and its assignment to the expected type.

A reference to a source-loaded fixed-arity function declaration with ordinary
type binders and no effect-row binder, or to its public or transparent local
scheme alias, can select one instance when a complete
monomorphic function type is expected. This includes an annotated single-name
local initializer and a callback argument:

```veln
fn identity<T>(value: T) -> T
	value
end

fn invoke(f: fn(Int) -> Int, value: Int) -> Int
	f(value)
end

fn selected() -> {number: Int, text: String}
	let ints: fn(Int) -> Int = identity
	let texts: fn(String) -> String = (identity)
	{number: invoke(identity, ints(42)), text: texts("hello")}
end
```

Parentheses are transparent. Existing visibility and import resolution select
one declaration owner, including source-loaded dependency declarations,
qualified paths, and import aliases. Each reference independently chooses its
ordinary type arguments; reversing selection or invocation order does not
change another reference or the declaration's reusable signature. The expected
monotype may contain rigid parameters belonging to an enclosing declaration.

A generic callee can also supply a complete callback parameter type. For
example, `f: fn(Int) -> Int` in an `invoke<T>` declaration can select `identity`
while another value argument determines `T`. Both explicit and inferred
ordinary calls support this selection. The selected callback and the callee
retain their own concrete effects under the [effect rules](effects.md#effect-labels);
selecting a pure callback does not make an effectful callee pure.

An unselected generic callback does not supply its declaration-owned binders
as type bounds for an enclosing call. Only its fixed, binder-free parts can
contribute before selection; independent record fields, sibling arguments, or
the available expected result can determine the missing context. For example,
with `invoke<T>(f: fn(T) -> T) -> Vec<T>`, `invoke(identity)` has no information
that determines `T` and is rejected. Writing
`let xs: Vec<Int> = invoke(identity)` instead supplies the complete callback
context `fn(Int) -> Int`. In contrast, `let xs = invoke(identity)` followed by
`let fixed: Vec<Int> = xs` remains invalid: an unresolved callback selection
cannot become a pending call-result initializer. These rules apply equally to
direct declaration references and local scheme aliases, including callbacks
inside lists and records. An already selected monomorphic callback can supply
its known type without another selection. Rigid parameters from the enclosing
declaration remain valid monomorphic context; they are not the unselected
callback's binders.

A complete call parameter type also supplies the expected result of an
argument's `begin` block or `if` branches. For `consume(value: Vec<Int>)`,
passing a block ending in `invoke(identity)` supplies the same `Vec<Int>` context
as `consume(invoke(identity))` and selects the callback at `fn(Int) -> Int`.
The block or branch carries a monomorphic result, not a scheme. Bindings
introduced inside it remain local; contextual selection does not change lexical
shadowing or let a binding escape its scope. Pipelines supply these contexts in
call-argument order: the piped expression receives the first parameter's type,
and written arguments receive the remaining parameter types. Thus a block
ending in `invoke(identity)` can select the callback both in
`begin ... end |> consume()` and as a written argument after a piped value.
This does not execute the selected callback or generalize the block result.

Selection uses the existing bounded constraints and function-input polarity,
including nested records, ADTs, and function types. Every ordinary binder must
be determined, and the entire substituted function type must be assignable to
the expected type. Incompatible structure, concrete effects, or unresolved
binders reject the reference. No binder receives a default type. A failed
selection does not alter another local's inference or a later valid selection.
The declaration is still checked once with rigid binders, and a selection in a
recursive group must preserve the caller's unchanged rigid instance. Type
compatibility alone does not admit a type-changing recursive selection or call.
When such a rejected expression occurs in an argument block, the enclosing
call publishes neither invocation effects nor tentative local completion;
independent argument effects and a later valid instance remain. The recursive
admission [`JSON`](../../examples/specification/check/generic-joint-public-recursive-admission-json/)
and [`human`](../../examples/specification/check/generic-joint-public-recursive-admission-human/)
examples corroborate recursion rejection, discarded Int completion, and later
String completion with only the legitimate evaluation and invocation effects.
A recursive target rejected before parameter checking instead checks its
arguments independently, without inventing consumer parameter context. This
also applies when an explicit ordinary type name is unresolved: failure to form
a complete instance does not bypass the recursive-group restriction or allow
parameter context from the rejected target. An independently valid nested call
retains its own invocation effects, as the same examples also show.

The result is an ordinary monomorphic function value, not a stored scheme.
An alias of `ints` above still accepts only `Int`, and aliasing a monomorphic
callback parameter does not quantify it. Creating the value does not execute
the declaration body or perform its invocation effects. Calling it uses the
selected declaration's concrete effects; an effectful declaration cannot fill
a pure callback type.

This selection boundary requires a complete expected function type. A remaining
effect-row tail, including an enclosing rigid tail, does not provide that
complete selection context. A binder-free shape may still contribute to sibling
inference, but it is not a selected function value. If an annotated initializer
cannot select the reference, a valid block tail does not admit the enclosing
call: tentative local completion and invocation effects are discarded. An
independent argument's evaluation effects and a later valid instance remain.
Selecting a complete monotype first, such as `let f: fn(Int) -> Int = identity`,
allows that value to be passed to a row-polymorphic callback parameter without
selecting the scheme again. The function-selection
[`JSON`](../../examples/specification/check/generic-joint-public-function-selection-json/)
and [`human`](../../examples/specification/check/generic-joint-public-function-selection-human/)
examples contrast rigid-row refusal, concrete incompatibility, and complete
selection, including the different effects and later local types.
An unannotated transparent local binding instead follows the
[scheme alias rules](#local-generic-function-scheme-aliases). Selection does not add
higher-rank callback types, standalone `identity<Int>` values, new
quantification through factories or aggregates, or joint ordinary-type and
effect-row instantiation. Incomplete expected types gain no new pending-local
completion rule. Artifact-only consumers remain unsupported.

The checked [`compiler example`](../../examples/specification/check/generic-monotype-function-values/),
[`human diagnostics`](../../examples/specification/check/generic-monotype-function-values-human/),
and [`JSON diagnostics`](../../examples/specification/check/generic-monotype-function-values-json/)
corroborate selection and rejection. The
[`semantic tests`](../../crates/veln-sema/src/tests/generic_monotype_function_values.rs)
check independent instances, owner and nominal identity, rigid contexts,
state preservation, and retained checked core/IR types. The
[execution contract](execution.md#generic-monotype-function-value-execution)
defines the indirect shared-body boundary.
The checked
[`callback ambiguity human`](../../examples/specification/check/generic-scheme-callback-ambiguity-human/)
and [`JSON`](../../examples/specification/check/generic-scheme-callback-ambiguity-json/)
examples corroborate rejection without independent context and acceptance with
an initializer annotation. The
[`callback constraint tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/callback_constraints.rs)
check independent result and sibling contexts, fixed callable structure,
enclosing rigid types, monomorphic callbacks, and unchanged local inference
after rejection. The argument-region
[`human`](../../examples/specification/check/generic-callback-region-effects-human/)
and [`JSON`](../../examples/specification/check/generic-callback-region-effects-json/)
examples corroborate complete parameter contexts through blocks and branches.
The nested-call
[`human`](../../examples/specification/check/generic-callback-nested-effects-human/)
and [`JSON`](../../examples/specification/check/generic-callback-nested-effects-json/)
examples corroborate rejection despite a fixed result shape and acceptance
with explicit type arguments.

The argument-context [`human`](../../examples/specification/check/generic-argument-context-effects-human/)
and [`JSON`](../../examples/specification/check/generic-argument-context-effects-json/)
examples corroborate pipeline parameter contexts, independently inferred lists,
and nested branch rejection. The
[`scoped inference tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/fallback_acceptance.rs)
also check rejection through non-tail initializers, later independent scheme
uses, and block-local monotype completion.

## Local generic function scheme aliases

Use an unannotated single-name `let` to retain a source-loaded generic
function's scheme for reuse at different ordinary types. The initializer must
be a name path selecting a supported declaration, a public function alias of
that declaration, or another transparent local scheme alias. Parentheses around
the name are transparent:

```veln
fn identity<T>(value: T) -> T
	value
end

fn both() -> {number: Int, text: String}
	let f = (identity)
	let g = ((f))
	let number = f(42)
	let text = g<String>("hello")
	{number: number, text: text}
end
```

Each call instantiates the original declaration's ordered binders independently.
Reversing the calls does not change their types. For ordinary-only schemes,
both a complete explicit type argument list and omitted-argument inference use
the existing bounded constraints. Import paths, module import aliases, and source-loaded dependency
packages retain the selected owner and nominal identities. Visibility and
lexical value precedence remain unchanged. An alias does not introduce new
binders or make same-spelled parameters from different declarations identical.
Recursive-group calls and monotype selections must preserve the caller's
unchanged rigid instance.

The executable [`target_local` comparison](typing/README.md#resolved-targets)
checks selected alias invocations against the retained original declaration.
For an ordinary-only alias with omitted type arguments, the
[`fixed_call_argument_prefix`, `fixed_call_missing_argument` and `fixed_call_extra_argument` checks](typing/README.md#resolved-targets)
compare a value-arity refusal even when no instance is committed.

A declaration with ordinary binders and one effect-row binder also retains
both binder lists through a transparent local alias. With `apply` from the
[explicit joint-call example](#explicit-types-with-an-inferred-effect-row):

```veln
fn aliased() -> String
	let f = apply
	let g = ((f))
	g<Int, String>(text, 42)
end
```

Joint alias calls require every ordinary type argument in declaration order.
Only the effect row is inferred, with the same empty-row, concrete-effect,
rigid-tail, and upper-bound rules as a declaration call. Rows inside explicit
ordinary arguments retain their caller-owned identity. Each use has an
independent instance; neither the original declaration nor any alias freezes
at its first call. A rejected call publishes no type/row instance, callee
invocation effects, or tentative local completion. Independent argument errors
and legitimate argument-evaluation effects remain observable. Joint alias
creation is inert even when the declaration has concrete invocation effects.
Omitted ordinary arguments, pending joint call-result completion, and monotype
selection from a joint scheme remain unsupported,
including when the declared row binder is unused.

The checked [`joint alias compiler example`](../../examples/specification/check/generic-joint-local-explicit-aliases/),
[`human diagnostics`](../../examples/specification/check/generic-joint-local-explicit-aliases-human/),
and [`JSON diagnostics`](../../examples/specification/check/generic-joint-local-explicit-aliases-json/)
corroborate this boundary. Focused
[`semantic tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/joint.rs)
check independent row/type instances, imported owners, checked lowering, and
failure recovery.

### Ordinary-only selection and pending results

For a scheme without an effect-row binder, a complete expected monomorphic
function type selects only that use of the scheme, including an annotated
function local, a callback argument, or a handler construction parameter. A handler's declared parameters also supply
result contexts to calls nested in its construction arguments, including block
results; the handled body's result type does not replace those parameter types.
Constructor patterns can also supply the scrutinee's monotype context. For
example, a `Present(42)` arm can select `Maybe<Int>` for a generic scrutinee
call, including a call returned by `begin`. A schema `encode` operation uses
the resolved schema's declared input record to select calls in its input
members. The schema operation's result type is not that input context. These
contexts also reach calls nested in constructor payloads: a pattern
`With(Present(42))` can constrain a call inside `With(...)`, and a schema field
of type `List<Int>` can constrain the tail call in `Cons(1, call(id))`.
The resolved constructor owner and instantiated payload types determine the
nested context. Returning a payload from `begin` preserves that context.
A monomorphic variadic consumer supplies its element type to every supplied
variadic argument, just as a fixed parameter supplies its type to one argument.
For example, `consume(values: ...Vec<Int>)` can select `T = Int` for
`noisy<T>(callback: fn(T) -> T) -> Vec<T>` in `consume(noisy(identity))`.
Calling through a monomorphic alias of the consumer has the same behavior.
This does not permit ordinary type binders on variadic declarations. These
contexts select ordinary instances; they do not generalize the input values.
For example, after `let f = identity`, `let ints: fn(Int) -> Int = f` selects an
`Int` callable while `f("hello")` remains valid. An alias of `ints`, a field
containing that selected value, or an alias of a monomorphic callback parameter
remains monomorphic. It cannot accept fresh type arguments.

A pending **call result** is also monomorphic. With `empty<T>() -> Vec<T>`,
`let make = empty` followed by `let xs = make()` retains a function scheme in `make` and
one pending monotype in `xs`. A later `Vec<Int>` context can complete `xs`, but
cannot make that same result usable as `Vec<String>`. A separate `make()` can
complete independently. The result-occurrence restriction and retained-bound
validation of [pending locals](#inferred-generic-direct-calls) still apply.
A failed explicit or inferred alias call publishes no tentative instance or
local completion; a later valid use can choose a different type.

Creating an alias does not execute the body or require its invocation effects.
Calling it requires the declaration's concrete effects. Checked core and typed
IR retain each accepted instance's types and owner through the
[shared JVM boundary](execution.md#local-scheme-alias-execution).

Local scheme preservation is limited to fixed-arity source-loaded declarations
with ordinary binders, optionally followed by one effect-row binder. Public
aliases retain the same ordinary and optional row binders as described below.
Preservation does not consume compiled artifacts, infer omitted joint ordinary
arguments, add higher-rank callables, or accept standalone `identity<Int>` values. Destructuring, factory calls, blocks, branches, records, fields, and
collections do not create new quantified bindings. An ordinary-only scheme
alias used as a value in those expressions needs a complete monotype context at that use;
an unannotated aggregate cannot wait for its first call to choose a type.
Existing complete aggregate contexts can still select monomorphic members.
Within a generic call, independent sibling arguments or the available expected
result can complete such a context before selecting a member. For example,
passing `[id]` to `Vec<fn(T) -> T>` beside a `T` argument `42` selects `id` at
`fn(Int) -> Int`, in either argument order. This is selection for that call,
not generalization of the list or its members. The accepted call retains the
callee's concrete [invocation effects](effects.md#effect-labels).

The checked [`compiler example`](../../examples/specification/check/generic-local-scheme-aliases/),
[`human diagnostics`](../../examples/specification/check/generic-local-scheme-aliases-human/),
and [`JSON diagnostics`](../../examples/specification/check/generic-local-scheme-aliases-json/)
corroborate these boundaries. The
[`semantic tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases.rs)
check independent instances, owner-preserving lowering, pending results,
monotype selection, visibility, recursion, and rejection-state preservation.

## Public generic function scheme aliases

Use `pub fn renamed = identity` to export the reusable scheme of a source-loaded
fixed-arity function with ordinary type binders and an optional effect-row binder:

```veln
fn identity<T>(value: T) -> T
	value
end

pub fn renamed = identity
pub fn exported = renamed

fn both() -> {number: Int, text: String}
	let fixed: fn(Int) -> Int = exported
	{number: fixed(42), text: renamed<String>("hello")}
end
```

A public alias chain retains the terminal declaration's ordered binders and
nominal identities, including the identity of its optional row binder. It does
not create a new generic declaration. For ordinary-only schemes, each explicit
or inferred call independently uses the [ordinary call rules](#inferred-generic-direct-calls).
The [`target_public_alias` comparison](typing/README.md#resolved-targets)
checks the selected published spelling separately from the terminal signature.
For ordinary-only schemes, a complete expected function monotype selects only
that reference; it does not fix subsequent uses of the alias. A transparent local alias can retain the
public alias's scheme under the [local rules](#local-generic-function-scheme-aliases).
Ordinary-only pending call results use those same monomorphic completion rules. Neither a
successful nor a rejected use changes the reusable scheme. Rejected instances
publish no tentative local completion.

Ordinary imports expose the public alias as a bare name. Qualified paths,
module import aliases, and source-loaded dependency package exports retain the
same declaration owner, even when another module or package declares a
same-spelled function or type. An alias can publish a private function from its
own module only when the terminal signature satisfies the existing public-type
visibility rules. This includes private refinements nested in parameter or result
types and dependencies on quarantined public ADTs. The source declaration remains
private and usable locally; creating a public alias does not quarantine its local
signature. A rejected alias is absent from callable facts, including through
chains, imports, source-loaded package exports, and function-value selection.
A rejected public alias cannot become a callable scheme through an unannotated
local alias, nor add its terminal's invocation effects to a private wrapper.
A legal neighboring export remains available. An alias cannot access a private
function through another module's import or republish a quarantined public
signature. Alias cycles do not create schemes.
Existing visibility checks and rigid-instance restrictions in recursive groups
continue to apply through every alias. Creating an alias is inert, as is
selecting an ordinary-only function value. Invocation requires the declaration's
concrete effects.

This facility preserves known schemes, not generalization of evaluated values.
A selected monomorphic alias or callback parameter cannot acquire fresh binders.
Factories, blocks, branches, and aggregates still require a complete monotype
context at an ordinary-only generic function reference. Artifact-only consumers
remain unsupported.

For a joint ordinary-type/effect-row scheme, supply every ordinary argument
and infer only the row under the [explicit joint-call rules](#explicit-types-with-an-inferred-effect-row):

```veln
pub fn renamed = apply
pub fn exported = renamed

fn answer() -> String
	exported<Int, String>(text, 42)
end
```

Here `apply` and `text` are the declarations in the explicit joint-call example.
The public chain and any transparent local alias retain both binder lists
from `apply`. Each call selects its own ordinary types and row, in either use
order. Pure callbacks select empty; concrete effects and enclosing rigid tails
remain required. Unused or result-only row binders follow the same empty-row
rule. Alias creation does not invoke the body or require its effects.
A count, type, result-context, or row upper-bound failure publishes no tentative
type/row instance, callee invocation effects, or monomorphic local completion.
Independent argument errors and evaluation effects remain observable, and a
later valid call can select a different instance. The argument-admission
[`JSON`](../../examples/specification/check/generic-joint-public-argument-admission-json/)
and [`human`](../../examples/specification/check/generic-joint-public-argument-admission-human/)
examples corroborate rejection through mismatched match arms, nested calls,
and block statements, alongside accepted invocation controls. Omitted ordinary arguments,
joint pending locals, and joint monotype function-value selection remain
unsupported, even when the row binder is unused.

The checked [`joint public compiler example`](../../examples/specification/check/generic-joint-public-explicit-aliases/),
[`human diagnostics`](../../examples/specification/check/generic-joint-public-explicit-aliases-human/),
and [`JSON diagnostics`](../../examples/specification/check/generic-joint-public-explicit-aliases-json/)
support these rules. The omitted-call [`JSON`](../../examples/specification/check/generic-joint-public-omitted-effects-json/)
and [`human`](../../examples/specification/check/generic-joint-public-omitted-effects-human/)
examples check that private wrappers retain argument evaluation effects but not
rejected callee effects, including through source-loaded package exports.
The [`joint package publication example`](../../examples/specification/check/generic-joint-public-alias-package-publication/)
checks that loading only an exported facade does not revive a rejected joint
scheme from an unpublishable private terminal.

The checked [`compiler example`](../../examples/specification/check/generic-public-scheme-aliases/)
corroborates imports, independent calls, and monotype and pending-result contexts.
The [`human`](../../examples/specification/check/generic-public-scheme-aliases-human/)
and [`JSON`](../../examples/specification/check/generic-public-scheme-aliases-json/)
examples corroborate failed counts and types with original declaration context.
The [`semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases.rs)
check owner identity, rejection-state preservation, visibility, and recursion.
The publication [`human`](../../examples/specification/check/generic-public-alias-publication-human/)
and [`JSON`](../../examples/specification/check/generic-public-alias-publication-json/)
examples corroborate the rejected private-to-public boundary and its signature
and private-declaration context. The
[`package example`](../../examples/specification/check/generic-public-alias-package-publication/)
checks rejection while consuming only the dependency's exported facade.
The [execution rules](execution.md#public-scheme-alias-execution) define linkage
through one shared body.

## Inferred generic direct calls

See the [ordered substitution rules `instance_first`, `instance_later`, `instance_record` and `instance_callback`](typing/README.md#committed-generic-instances) for the checked subset.

The same source-loaded declarations and direct-name resolution boundary as
[explicit calls](#explicit-generic-direct-calls) accept omitted ordinary type
arguments when value arguments and the expression's available expected result
uniquely determine every binder. Each call has an independent instance; neither
successful nor failed calls change the declaration's rigid signature.

```veln
fn identity<T>(value: T) -> T
	value
end

fn empty<T>() -> Vec<T>
	[]
end

fn both() -> ()
	let number = identity(42)
	let text = identity("hello")
	let items: Vec<Int> = empty()
	()
end
```

An independently inferred monomorphic local supplies the same argument type as
its initializer. For example, `let n = 42` followed by `identity(n)` selects
`T = Int` without an argument or result annotation. Saving that value through a
monomorphic alias or extracting it with a record pattern preserves its type.
A match arm likewise uses the scrutinee's instantiated payload types:
`Some(n)` matched against `Some(42)` supplies `n: Int`, including inside an
arm-local `begin` block. Payload types retain their resolved ADT owner, even
when another module declares an ADT with the same name. Pattern bindings do not
escape to neighboring arms or following code. These rules transport monotypes;
they do not create function schemes or generalize unresolved types. Accepted
calls retain their concrete [invocation effects](effects.md#effect-labels)
through these bindings, for both direct declarations and local scheme aliases.

Arguments contribute through matching records, ADT arguments, and monomorphic
callback types. Record fields and function results preserve polarity; function
inputs reverse it; named arguments compose it with checked ADT variance.
Positive occurrences supply lower bounds, negative occurrences supply upper
bounds, invariant positions require equality, and irrelevant positions supply
no bound. Rigid enclosing parameters compare by declaration identity.
The complete set of independently available contributions constrains one
instance, including contributions that arrive after an initially unresolved
prefix. Reordering independent contributions does not change the selected type.
A diagnostic recovery type that depends on a refused constant integer divisor
does not supply a bound for completing other arguments. For example, in a call to
`take<T>(first: T, second: T, rest: Vec<T>)`, a second argument of type `Bool`
can supply the element type for `[]` even if the first argument is
`1 / (1 / 0)`. This context checks the remaining arguments; it does not admit
the call or commit an instance. Independent fields of a record argument can
contribute even if using the whole record would require a refused field. For
example, a parameter `{seed: T, bad: T}` can obtain a `Bool` bound from
`{seed: true, bad: x / 0}` when `x` is `Int`. The recovery type of `bad`
does not contribute or conflict with that bound. If the parameter instead
has type `{seed: Bool, bad: T}`, this record supplies no bound for `T`. If a
different parameter does not match its argument, bounds that do not depend on
that mismatch can still provide context for checking other arguments. This
context can flow from a later argument;
a local completion in that later argument cannot retroactively admit an earlier
use of the local. See [argument effects during refusal](effects.md#refused-effect-arguments).
The recovery case in
`examples/specification/check/integer-zero-divisor-probe-recovery/`
observes the inner divisor error without an extra argument type mismatch.

A comparison that requires a refused operand evaluation does not contribute
`Bool` as a bound. This includes an operand block with a well-typed tail
and a divisor error in an earlier statement. If `bad(n)` has a refused
result and `n` is `Int`, then in
`take(bad(n) == bad(n), n, [])` only `n` supplies a bound for `T`. The
argument `[]` can be checked as `Vec<Int>`, but the invocation is still
rejected. A clean selected field or block tail can itself supply a bound
when an unselected field or earlier statement reports a divisor error.
That error still rejects the invocation. An independent `if` branch or
`match` arm can likewise supply a type for checking an argument without
admitting its evaluation. This does not apply to a test that selects a
branch or arm. If an `if` guard or a `match` pattern test requires a refused
evaluation, the branch or arm cannot establish the result. For example, a
literal pattern cannot select a result from a scrutinee block with a refused
statement, even if the block tail independently has the required type. A
pattern that tests an independent field can still select that field's type
when a different field is refused, provided no required statement before
that selection was refused. For example, if `fixed` has signature
`fn(Int) -> Int`, one branch of an argument can supply `Int` even when another
branch depends on `bad(n)`. The call to `fixed` is still rejected, so comparing
its result with `n` does not supply a `Bool` bound to `take`. In that call to
`take`, an independent `Int` argument can still provide `Vec<Int>` context
for `[]`, but no instance is committed. The check in
`examples/specification/check/integer-zero-divisor-probe-recovery/`
observes the divisor error without a derived type mismatch. The semantic tests
in `crates/veln-sema/src/tests/integer_divisor_recovery.rs` also check the
contextual vector type and the absence of a committed instance.

| Available information for a binder | Selection and validation |
| --- | --- |
| Explicit type argument | Fix that type; inferred widening cannot replace it. |
| Complete expected result projecting one consistent type through a bare result binder, matching record fields, or matching named arguments with checked variance | Fix the projected type and validate all bounds. This permits explicit base-type widening. Conflicting repeated projections reject the call. |
| Equality bounds, without a projected type | Require one equal type and validate all directional bounds. |
| Lower bounds, without a fixed type | Select their complete bounded join and validate every upper bound. |
| Upper bounds only | Select their complete bounded meet. |
| No effective bound or no unique supported result | Report immediate ambiguity, except for the pending-local initializer boundary below; no default or universal top type is chosen. |

Other expected-result structures supply directional constraints on
`instantiated result <: expected result`; they do not invert arbitrary subtype
relations. Complete argument and result shapes must also be compatible. An
unrelated outer ADT cannot supply a nested bound. Invariant conflicts and
unrelated `Int`/`String` bounds reject the call even though other contributions
might resolve another binder.

For an ADT `State` with exactly `Ready` and `Closed`, `identity(Ready)` retains
`State::Ready` without context, while an explicit expected `State` selects
`State`. Two input occurrences receiving `Ready` and `Closed` select `State`
in either order. A `Ready` lower bound with a callback-input upper bound
`State` retains `State::Ready`; a `State` lower bound with upper bound
`State::Ready` fails. Upper bounds `State` and `State::Ready` alone select the
latter. Record contributions `{x: Int}` and `{x: Int, y: String}` select the
contributed `{x: Int}` shape in either order, not invented fields or a new top
type. Two function-input reversals produce a positive binder occurrence.

An argument needing context may wait for independent value or result facts
inside the same call. For example, a `Vec<T>` argument `empty()` can resolve
from another `T` argument `42` in either argument order. Independently known
sibling result fields can contribute before the remaining fields complete.
For example, a result `{value: State, items: Vec<U>}` contributes `State` to
an enclosing call even while `U` still needs another argument's context. This
permits a lower-bound join to widen an earlier `State::Closed` contribution;
a fixed, written `State::Closed` result context still rejects `State`.
The same rule applies when a binder receives an incomplete structure as a
whole. Lower bounds `{value: State::Closed, items: Vec<Int>}` and
`{value: State, items: Vec<U>}` retain both known `value` contributions while
`U` waits for an independent `Int` argument. Completing `U` selects
`{value: State, items: Vec<Int>}`; the earlier singleton is not a fixed context.

A known parameter can complete a lexical monotype for a later argument's inner
scope. After `let xs = []`, a call to
`choose<T>(fixed: Vec<Int>, value: T) -> T` with a first argument `xs` makes
`xs: Vec<Int>` available inside a later `begin` argument, including its
unannotated non-tail initializers. A later argument matching `Some(xs)` likewise
binds `Some(n)` with `n: Vec<Int>`. A transparent monomorphic alias of `xs`
uses the same completion; pattern and block locals remain scoped. This works
for direct declaration calls and transparent local scheme alias calls.
Explicit ordinary-type calls such as `choose<Vec<Int>>(xs, begin ... end)`
and monomorphic functions with known `Vec<Int>` parameters supply the same
completion, through both direct calls and local function aliases. An inner
call in a non-tail initializer uses the completed lexical monotype even when
the outer callee is pure.

A call with only an effect-row binder also supplies its solved result type
while sibling arguments complete monomorphic locals. For example, let
`invoke<effect E>(cb: fn() -> Int effects [...E]) -> Int effects [...E]`
receive a callback with effects `[random]`. After `let xs = []`,
`noisy(xs, invoke(callback))` selects `T = Int` for
`noisy<T>(xs: Vec<Int>, value: T) -> T`, just as it does with an explicit
`Vec<Int>` annotation on `xs`. With `let id = identity`, the separate ordinary
instance `id(callback)` supplies the same complete `fn() -> Int effects [random]`
argument to `invoke`. Supplying that complete type explicitly to `id` has the
same result. This composition also works without an outer call or incomplete
sibling local. If the inner call returns a callback containing `...E`, that
returned type contains the solved `[random]` effects before it constrains the
outer instance or is stored in a local. An enclosing declaration's rigid row
remains rigid through the ordinary instance; transporting its callback does not
turn that row into an empty effect set or relax an incompatible upper bound.
Direct declarations and local callable aliases
follow the same rule, for inferred, explicit ordinary-type, and monomorphic
outer calls. An incompatible row constraint or non-row argument rejects the
call without publishing a partial result or tentative local completion. A later
independent context can still complete the local and its monomorphic aliases.
These are separate call instances, not joint ordinary-type/effect-row
instantiation of one declaration. The
[`row-argument semantic tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/row_arguments.rs)
check result substitution, owner and type preservation, and rejection recovery.
The [effect rules](effects.md#effect-labels) own the corresponding invocation
requirements.

A valid `perform` argument contributes the operation's declared result type,
not a type inferred from the enclosing parameter. For example, after
`let xs = []`, `noisy(xs, perform Supply::supply())` selects `T = Int` for
`noisy<T>(xs: Vec<Int>, n: T) -> T` when `Supply::supply() -> Int`.
Annotating `xs` as `Vec<Int>` does not change the instance. A performed value
inside an argument block or list supplies the same result-type evidence.
Operation lookup retains the selected effect's owner, imports, and visibility;
a same-named effect in the caller does not replace an imported declaration.
The operation's arguments must match its declared count and parameter types.
An invalid operation call cannot supply an accepted enclosing call instance or
commit tentative local completion. The
[`perform-argument semantic tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/perform_arguments.rs)
check these rules for inferred, explicit, and monomorphic calls, including
local aliases and rejection recovery. The [effect rules](effects.md#effect-labels)
own the corresponding invocation and argument-evaluation requirements.

Operation parameters also supply their declared types as argument contexts.
For example, suppose `Consume::take(value: Vec<Int>) -> ()` and
`noisy<T>(callback: fn(T) -> T, value: Vec<T>) -> Vec<T>` are declared.
With `let id = identity` and `let call = noisy`, the expression
`perform Consume::take(call(id, []))` selects `T = Int` and selects `id` at
`fn(Int) -> Int`. A `begin` block returning the call receives the same result
context. Direct declarations, explicit ordinary-type calls, and already
monomorphic callbacks use the same parameter context. A known operation
parameter can also complete a shared local monotype for a later argument's
block, including a non-tail initializer. This is monotype completion and
per-use scheme selection, not generalization or joint type/effect inference.

These contexts come from the resolved operation, so imported owners and
visibility still control selection. Rejected argument counts, incompatible
arguments, or unresolved callback selections publish no tentative local
completion or accepted generic instances from those arguments. A later
independent context can complete the local and its transparent aliases at
another type. The
[`operation-context semantic tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/perform_contexts.rs)
check selection, shared completion, imported operation identity, rejection
recovery, and retained instance types through checked core and typed IR.
The [effect rules](effects.md#effect-labels) own argument invocation effects
and the distinction between those effects and the performed nominal effect.

Admitted schema expressions contribute their declared result types while
sibling arguments complete monomorphic locals. For a binary `Packet` schema
with `length: UInt8`, `noisy(xs, encode Packet from {length: 1})` selects
`T = Result<ByteChunk, EncodeError>` for
`noisy<T>(xs: Vec<Int>, value: T) -> T` after `let xs = []`.
`decode` and format-neutral `validate` likewise supply their declared results,
including inside argument blocks, lists, and records. The enclosing parameter
context does not invent a schema result or bypass checking of the schema's
input and offset types. Schema resolution preserves owner, import, visibility,
and companion access. An invalid input or a rejected enclosing call publishes
no accepted enclosing instance or tentative local completion. These rules
apply to inferred, explicit ordinary-type, and monomorphic calls, through both
direct declarations and local aliases. The
[`schema-argument semantic tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/schema_arguments.rs)
check instance types, declaration ownership, access boundaries, and rejection
recovery. The [effect rules](effects.md#effect-labels) own the corresponding
invocation requirements, which do not depend on a sibling local's annotation.

Completion transports the existing monotype, not a new quantifier. If argument
checking rejects the enclosing call, including an incompatible callback
selection, it publishes neither tentative local completion nor checked call
instances from those arguments. The prior incomplete monotype and its
transparent aliases remain available for a later independent context, which
can complete them at another type. This rejection rule applies to inferred,
explicit ordinary-type, and monomorphic calls. The
[`region semantic tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/same_call_regions.rs)
check accepted instance owners and types together with their
[invocation effects](effects.md#effect-labels) and rejection-state preservation.

Invariant equality contributions also complete holes in matching structures.
For invariant `Cell<T>`, an argument of type `Cell<Vec<U>>` can wait for a
sibling `Cell<Vec<Int>>`; together they determine `T = Vec<Int>` and `U = Int`
in either order. Complementary holes in equal record structures complete in
the same way. This is equality completion, not widening: conflicting concrete
fields or named arguments still reject the call.

A partial expected list element supplies its known parts for checking and
monotype function-value selection. It does not replace the actual element
results: accepted elements determine the concrete joined type, including
callback fields absent from that expectation. This applies to lists returned
from blocks and nested in branch-valued records, and while another argument
completes an incomplete local. A complete expected monotype still selects
function values, and an empty list still uses its element context. Dictionary
keys and values follow the same separation of context and actual evidence.

A partially inferred list element retains independently known record fields.
An unresolved `items: Vec<T>` field does not erase a known sibling `label` type;
those labels can determine the binders needed by other arguments' `items`
fields within the same call. Propagating a `Result` with `?` also retains its
independently known value type under an incomplete parameter context.
A typed parameter or local contributes the same lower bound as a constructor
expression. For `choose<T>(a: T, b: {value: T}) -> T`, a parameter
`closed: State::Closed` and a propagated `{value: State}` select `T = State`
in either argument order. An earlier readable singleton does not turn into a
fixed context for the propagated argument. Likewise, a `{x: Int, y: String}`
parameter and a propagated `Vec<{x: Int}>` argument to
`records<T>(a: T, b: Vec<T>) -> T` select `{x: Int}`, not the wider record shape.

This completion also works across nested calls within one expression. For
`step<T, U>(value: {items: Vec<T>, marker: Vec<U>}, hint: U) -> Vec<T>` and
`hint() -> Result<Int, String>`, the following binding has type `Vec<Int>` in
a function with a compatible `Result` return type:

```veln
let value = step({items: step({items: empty<Int>(), marker: empty()}, hint()?), marker: empty()}, hint()?)
```

The concrete leaf determines each `items` type, while each propagated hint
determines the corresponding `marker` element type. Neither the record field
order nor the initially incomplete marker prevents the nested instances from
completing. All instances still finish in this expression, not in a later
statement.

A nested call's independently known result shape can constrain the enclosing
instance without proving that the nested call is valid. For example, with
`unresolved<T>(f: fn(T) -> T, n: Int) -> Int`, the written `Int` result does not
select `identity` in `unresolved(identity, 42)`. Passing that expression to
another generic call still fails at the callback reference. Neither call
publishes an accepted instance or contributes its callee effects; independent
argument effects remain. Writing `unresolved<Int>(identity, 42)` completes the
selection and lets the enclosing call proceed. This boundary applies equally
to direct declarations and local scheme aliases and preserves later independent
uses after rejection. Wrapping the rejected call in a `begin` block or an `if`
branch does not change this outcome. A block with a rejected initializer also
cannot authorize the enclosing call merely by ending in an independently typed
value such as `42`. Annotating that initializer's fixed `Int` result does not
supply the missing callback type. Unrelated scheme uses and pending monomorphic
locals remain independently completable after rejection. The
[effect rules](effects.md#effect-labels) define the corresponding invocation
requirements.

Existing monomorphic local completion inside an argument block finishes before
the enclosing call is accepted. For example, a block that completes a local
`None` as `Option<Int>` and ends in `42` gives `identity` an `Int` result.
Assigning that result to `String` fails at the later use. Resolving the local's
ambiguity does not hide independent errors in the block or turn the call's
result into an unknown type.

A non-tail initializer in that block can itself use an earlier incomplete
monomorphic local. For `first<T>(left: T, right: T) -> T`, this completes `xs`
and gives `result` the type `Vec<Int>`:

```veln
let xs = []
let result = first(identity([42]), begin
	let fixed: Vec<Int> = xs
	[42]
end)
```

Direct references to `identity` and transparent local scheme aliases have the
same outcome. The left argument can also be a block that reads `xs` through
`let _ = xs` before returning `identity([42])`. The sibling annotation still
completes `xs`, and `result` remains `Vec<Int>`. Reading the incomplete local
and inferring the independent call within one argument does not generalize
that local or specialize the function scheme.

These completion rules also apply when nested argument blocks capture the
incomplete local or one of its transparent monomorphic aliases. A fixed sibling
parameter can complete the alias group before a nested call selects its generic
callback. The accepted callback then uses that completed monotype.

Completing the captured local does not make an independently unresolved call
valid, even when that call shares an argument block with a read of the local.
For example, a call with a fixed `Vec<Int>` result and an unselected generic
callback remains ambiguous. Its known result shape remains separate from
acceptance. Rejection of the enclosing call discards tentative `Vec<Int>`
completion, so a later valid `Vec<String>` context can still complete `xs`.
This restores the whole transparent alias group, including completion performed
inside a nested argument block. Completing a captured collection does not select
a callback whose ordinary binder is unrelated to that collection's element type.
Later uses of the function scheme also remain independent. The
[effect rules](effects.md#effect-labels) distinguish rejected callee effects
from effects of independently evaluated arguments. The
[`same-call semantic tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/same_call_completion.rs)
check accepted instance types, rejection, effect retention, and later independent
uses through direct declarations and local scheme aliases.

The completed expression also participates in existing private monomorphic
signature inference. A private wrapper returning a completed call infers that
call's result type, including when an argument was initially unresolved.
A completed monomorphic function value retains its full parameter, result,
and effect types, whether supplied as a name, returned by a monomorphic local
factory call, or selected by a branch or block. Calling that factory retains
the full returned callable type; it does not invoke the returned callback.
A private wrapper returning that value infers a callable result, not the result
of invoking the transported function. Qualified names select the imported owner;
lexical value bindings still shadow unqualified declarations.
An incomplete element context does not suppress independently known list
members: a private wrapper returning `values([Ready, Closed])`, for
`values<T>(items: Vec<T>) -> Vec<T>`, infers `Vec<State>` in either element order.
A list can also determine a bare binder: for `preserve<T>(value: T) -> T`,
`preserve([42])` and a call through its local scheme alias infer `Vec<Int>`
without a written result context. Compatible record or ADT elements use the
existing structural list joins. An empty list supplies no element type:
`preserve([])` needs an independent context such as a `Vec<Int>` result
annotation or explicit type arguments. Accepted inferred and explicit calls
retain the same concrete callee effects; list inference does not make a call
pure.
The same completed result supplies numeric operand typing without a written
result annotation. For `unbox<T>(value: {x: T}) -> T`, the expression
`unbox({x: 1.5}) + unbox({x: 2.5})` selects `Float` arithmetic.
Negation and block results preserve this information as well:
`identity(-1.5) + identity(-2.5)` selects `Float`, as do calls whose arguments
are blocks ending in independently inferred `Float` expressions. Such a block
may bind a local, destructure a record, or bind a monomorphic local alias and
return it as its final expression. Preceding statements unrelated to that result
do not change its numeric type. A complete `if` or `match` result supplies the
same information, including through pattern-bound values. The local's type
reaches the enclosing generic instance and numeric operation, while the binding
remains scoped to its block or match arm.
Existing pipeline expressions supply the same completed call result as ordinary
calls: for `forward(x: Float) -> Float`,
`identity(1.5 |> forward()) + identity(2.5 |> forward())` selects `Float`.
The piped value supplies the target call's first argument. Operands also retain
their numeric type through `?` propagation: for
`fallible() -> Result<Float, String>`,
`identity(fallible()?) + identity(fallible()?)` selects `Float` arithmetic in a
function returning `Result<Float, String>`. These rules do not give an
unconstrained generic call a default type, and a written `Int` result context
still rejects a completed `Float` result.

An unannotated single-name local initializer can retain one pending instance
of a source-loaded direct generic call without an effect-row binder. For
`fn empty<T>() -> Vec<T>`, this permits:

```veln
let xs = empty()
let alias = xs
let fixed: Vec<Int> = alias
```

The later concrete context completes that call as `empty<Int>()`. Both `xs`
and its transparent monomorphic alias then have `Vec<Int>`; using either as
`Vec<String>` fails. A separate `empty()` initializer can complete independently.
This stores no scheme on the binding and introduces no quantifier. Qualified
calls and calls selected through imports of other source-loaded modules or
dependency packages use the same rule and retain the selected declaration owner.

Every unresolved ordinary parameter must occur in the result type. The
initializer's arguments must pass checking without independent errors,
unresolved nested calls, or unselected generic callbacks, including callbacks
inside lists and records. A missing callback monotype is an immediate selection
failure, not a result-only hole that later uses of the local can complete.
Standalone `empty()`, `unused<T>() -> ()` without
supplied type arguments, and nested generic calls that cannot resolve within
the enclosing expression still report `type.generic_ambiguity` at the call.
There is no default type. The exception does not defer an arbitrary enclosing
expression. A pending call result is never the function scheme retained by a
[transparent local function alias](#local-generic-function-scheme-aliases).

A pending initializer retains all argument bounds and argument shapes. A later
concrete context from the [local inference rules](#inference-rules) must satisfy
all retained bounds, the complete substituted argument types, and the result
context before completing the instance. Already known monomorphic portions
remain fixed. A rejected completion publishes no tentative call or alias type;
a later valid context can still complete the binding. Rejection of an enclosing
explicit or inferred generic instance also rolls back a speculative completion.
Completion never repeats runtime argument evaluation or body execution. Concrete
declaration and argument-evaluation effects remain required from initialization;
a returned monomorphic callback keeps its invocation effects.

An unfinished pending binding reports `type.local_inference_incomplete` at the
binding name, with related locations for the initializing call and each
unresolved binder. No unresolved call instance is exposed outside the checked
function. This applies at nested local-scope boundaries as well as function exit.

The checked [`pending-local execution example`](../../examples/specification/run/generic-pending-local-completion/)
and its [`human`](../../examples/specification/check/generic-pending-local-completion-human/)
and [`JSON`](../../examples/specification/check/generic-pending-local-completion-json/)
diagnostic companions corroborate completion, monomorphism, retained-bound
recovery, and the immediate versus local-incomplete boundary.

Rejected calls preserve enclosing monomorphic locals, including incomplete
collection types and transparent local aliases. Independent argument errors
remain observable, and a later valid call can infer a different type. An
accepted instance retains its ordinary type arguments, substituted parameters
and result through checked core and typed IR, with the selected declaration
owner and nominal identities. Explicit direct calls, inferred calls, completed
pending initializers and monomorphic function selections cross the same
completed-type publication boundary. Diagnostic recovery and unsolved
call-local variables are not accepted substitutions. Lowering consumes the
retained instance rather than independently selecting its ordinary types again.
This representation check does not replace argument compatibility, effect,
owner or recursion admission; a ground but incompatible instance still rejects.
The accepted-fact tests in `crates/veln-sema/src/tests/accepted_type_facts.rs`
check independent ordinary-argument expectations and rejected-call isolation.
Inferred recursion must use the caller's unchanged rigid parameters in
[recursive declaration order](#explicit-generic-direct-calls); inference cannot
admit type-changing recursion. Concrete declaration effects, argument effects,
and transported callback invocation effects remain required.

The same inference rules apply through
[transparent local scheme aliases](#local-generic-function-scheme-aliases).
They do not combine ordinary type and effect-row inference or consume a scheme
only from compiled artifacts. A declaration can separately be selected as a
[monomorphic function value](#generic-declarations-as-monomorphic-function-values).
It adds no syntax and does not extend the separate textual contract-predicate
call checker.

The checked [`success case`](../../examples/specification/check/generic-inferred-direct-calls/),
[`human diagnostics`](../../examples/specification/check/generic-inferred-direct-calls-human/),
[`JSON diagnostics`](../../examples/specification/check/generic-inferred-direct-calls-json/),
[`shared-body execution`](../../examples/specification/run/generic-inferred-direct-calls/),
and [`source-dependency execution`](../../examples/specification/run/generic-cross-package-inferred-calls/)
corroborate this compiler and backend boundary. The
[`semantic tests`](../../crates/veln-sema/src/tests/generic_inferred_direct_calls.rs)
also assert selected singleton types, polarity, rejection, state preservation,
import-selected owners, typed IR, and bounded contribution work. The
[`deferred-consumer tests`](../../crates/veln-sema/src/tests/generic_inferred_direct_calls/deferred_consumers.rs)
corroborate late sibling bounds, private return inference, callback effects,
and rejection recovery. They also compare analysis work for resolved and
ambiguous nested calls at several adjacent depths. The
[`numeric-context tests`](../../crates/veln-sema/src/tests/generic_inferred_direct_calls/numeric_context.rs)
corroborate completed `Float` operands, numeric completion of omitted
monomorphic locals, and rejection of unresolved generic operands. The checked
[`reader-boundary execution`](../../examples/specification/run/generic-inferred-reader-boundaries/)
corroborates completed callable results and compares inferred, explicit, and
annotated numeric operands through branches, destructured block locals, and
pipelines. It also observes lexical factory results and once-only pipeline
argument evaluation.

The [`composite completion examples`](../../examples/specification/check/generic-inferred-composite-completion/)
and their [`human`](../../examples/specification/check/generic-inferred-composite-completion-human/)
and [`JSON`](../../examples/specification/check/generic-inferred-composite-completion-json/)
companions corroborate invariant and list completion and preserved block-result
types. The [`composite semantic tests`](../../crates/veln-sema/src/tests/generic_inferred_direct_calls/composite_completion.rs)
compare nested instance types through core and typed IR, rejection recovery,
and analysis work at adjacent depths for resolved, ambiguous, and explicit
calls with independently progressing fields inside a composite argument. This
includes nested calls whose independent hint uses `?`, even when a read-only
argument probe cannot determine its type. The
[`shared instance-query tests`](../../crates/veln-sema/src/call_resolution/generic/inference_tests.rs)
check that unavailable-probe boundary separately from source-expression support.
The [`provisional-bound tests`](../../crates/veln-sema/src/tests/generic_inferred_direct_calls/composite_completion/provisional_bounds.rs)
corroborate singleton and record-width joins with unprobed contributions, fixed
context rejection, rollback, private results, and bounded nested analysis work.
The checked [`human`](../../examples/specification/check/generic-inferred-provisional-bounds-human/)
and [`JSON`](../../examples/specification/check/generic-inferred-provisional-bounds-json/)
examples retain fixed-context failure spans and related provenance, without
new failures on later aliases or independent instances.

### Nested inference work

Nested ordinary-call inference has deterministic work guards for direct
references and transparent local scheme aliases. The workload nests the
`step` record-and-hint composition above, with an independent `?`-propagated
hint at every level. The recursive `items` expression appears either as a
block's tail or in a non-tail initializer whose local is then returned.
A third form makes that initializer use an earlier incomplete collection local;
a sibling argument supplies a `Vec<Int>` annotation that completes the local.
A fourth form adds a read of the incomplete local to the same argument as
that independent recursive subtree. The read either discards the value through
`let _` or completes an annotated named binding. The sibling annotation remains
present in both variants. A local reference in an argument must not multiply
queries of that argument's independent recursive subtree. Pre-annotated
collection locals provide controls for the third and fourth forms.

A fifth form extends the wildcard-read variant: the deepest recursive block
also reads every enclosing collection local through `let _` before returning
`[42]`. The recursive subtree therefore captures the incomplete locals rather
than remaining independent of them. Its pre-annotated control uses the same
reads with each collection local declared as `Vec<Int>`. Capturing incomplete
locals must not multiply inference work merely because enclosing calls revisit
the same expression before those locals complete.

| Recursive expression | Measured depths | Maximum adjacent query ratio | Query limit at largest depth |
| --- | --- | --- | --- |
| Block tail | 6, 8, 10, 12 | 2.5 | Fewer than 10,000 |
| Non-tail initializer | 4, 6, 8, 10 | 3 | Fewer than 12,000 |
| Initializer with sibling local completion, or its pre-annotated control | 4, 5, 6, 7, 8 | 2.5 | Fewer than 14,000 |
| Same-argument local read and independent recursive expression, or its pre-annotated control | 4, 5, 6, 7, 8 | 2.5 | Fewer than 14,000 |
| Recursive leaf reading every enclosing collection local, or its pre-annotated control | 4, 5, 6, 7, 8 | 2.5 | Fewer than 6,000 |

Each input must finish analysis without diagnostics. The metric counts entries
to the shared ordinary-instance inference query, including collection and
contextual retry passes, across semantic analysis. It does not count source
statements or use elapsed time as a pass condition. The adjacent ratios and
largest-depth limits jointly detect repeated expansion of nested arguments
when another argument completes a local, including subtrees that
capture those locals. For the recursive-leaf form, the pending-local query count
at each measured depth must also be at most twice its pre-annotated control
count, comparing direct references and local scheme aliases separately.
These bounds apply to the named workloads, not to arbitrary programs or
wall-clock latency. The
[`nested completion tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/nested_inference.rs)
check all forms for both declaration references and local scheme aliases and
report parsing, lowering, and analysis times for investigation.

## Inference rules

The [literal and local read rules such as `synth_int` and `synth_local`](typing/README.md#local-expression-certificates)
check scalar results and fixed composite binding types independently of the
surrounding expectation. The [`callsite_location` rule](typing/README.md#local-expression-certificates)
supplies the structural type for the resolved [call-site local](call-site-declarations.md#declaration-behavior).

Local inference is monomorphic and flow-sensitive within one function body.
Expected types flow into holes and subexpressions from:

- declared return types for tail expressions
- local `let` annotations
- function call parameters
- [prelude helper parameters (`synth_fixed_helper`, `helper_string_split_once`, `helper_string_parse_int`, `helper_byte_integer_read`, `helper_byte_integer_write`, `synth_query`, `scheme_list_nil`, `scheme_result_map`)](typing/README.md#contextual-prelude-helpers) and return context
- record fields
- vec elements
- dictionary keys and values
- callable function declarations used as values
- `Ok`, `Err`, `Some`, `None`, `Nil`, `Cons`, source-declared constructors,
  their type-qualified and import-alias-qualified forms, and postfix `?`
- `match` arm results, `if` branch results, and constructor payload bindings
- record pattern field bindings in `match` arms and `let` statements

A concrete result from an accepted explicit generic call can determine an
omitted private return type and an unannotated caller local. Neither position
requires an expected type from another use. A valid callback annotation inside
the argument does not prevent that inference. Its effect labels use the
[nominal identity rules](effects.md#effect-labels), including imported and
source-loaded dependency owners.

```veln
pub effect Ask
	value() -> Int
end
fn ask() -> Int
	perform Ask::value()
end
fn consume<T, effect E>(value: T) -> T effects [stdio]
	value
end
pub fn sink = consume

fn wrapper()
	sink<Int>(begin
		let cb: fn() -> Int effects [Ask] = ask
		cb()
	end)
end
pub fn caller() -> () effects [Ask, stdio]
	let value = wrapper()
	()
end
```

The [publication rules `publish_matching`, `publish_incomplete` and `publish_independent`](typing/README.md#callback-dependent-publication)
check the two callback annotations and independent caller context.
Here `wrapper` returns `Int`, and `value` has type `Int` even though it is unused.
The private wrapper still requires both `Ask` from invoking `cb` and `stdio`
from invoking `consume`. A transparent local alias of `sink` follows the same
rules. These are concrete monomorphic facts, not omitted-argument joint
inference or generalization of the wrapper. Incompatible or inaccessible
annotations still reject the argument under the
[explicit joint-call rules](#explicit-types-with-an-inferred-effect-row); a
rejected invocation cannot supply a tentative result or local completion.
This rule does not depend on whether the callback declares its effects or
infers them from its body, or on declaration order. If a callback annotation
permits `Other` but its initializer requires `Ask`, the rejected call cannot
infer `Int` for the wrapper, complete an unused caller local with `Int`, or
supply that type to another private function's omitted parameter. Independent
caller expectations can still constrain an omitted private slot; they do not
make the rejected body valid. The private-publication
[`JSON`](../../examples/specification/check/generic-joint-public-private-effect-publication-json/)
and [`human`](../../examples/specification/check/generic-joint-public-private-effect-publication-human/)
examples retain the callback mismatch and incomplete inference without a
caller mismatch derived from the rejected result.
The [private evidence rules `flow_constraint`, `flow_member` and `flow_select`](typing/README.md#private-scalar-evidence) check selected scalar constraints.
[`private_explicit_scalar`](typing/README.md#committed-explicit-scalar-producers)
checks evidence from written scalar generic applications.
The [`uncommitted_result` and `rejected_only` rules](typing/README.md#uncommitted-scalar-producers) check the scalar identity case.
A recovery result from an unresolved explicit type argument cannot determine
an omitted private parameter, even when the unresolved binder is unused in the
signature. For example, a rejected `renamed<Int, Missing>(42)` passed to
`relay(value)` does not fix `value` to `Int`; an independent `relay("valid")`
can determine `String` in either call order. A local alias of that refused
producer can still report an incomplete local monotype: the unrelated valid
callee parameter is not completion evidence for the refused value. Transporting the rejected result
through an unannotated local or private wrapper does not make it an accepted
constraint. The [`wrapper_unresolved`, `wrapper_context` and `flow_caller` rules](typing/README.md#closed-private-wrappers)
check what an independent caller can determine through closed private wrappers.
Known parameter structure still checks independent argument errors
in the rejected producer. Earlier accepted aggregate members remain available
for ordinary recovery; they are not substitutions from that rejected call.

A local alias, record field projection, or destructuring and `match` binding
that carries the rejected result cannot turn its recovery type into a private
signature constraint. This restriction follows the selected value, not every
value in the containing expression. For example,
`{good: "independent", bad: renamed<Int, Missing>(42)}.good` can still determine
an omitted private result or the parameter in `relay(record.good)` as `String`;
selecting `.bad` cannot determine `Int`. Direct projection and a selected local
such as `let selected = record.good; relay(selected)` supply the same
independent constraint. This does not admit the rejected field or an enclosing
joint invocation that evaluates it. The original unresolved-type diagnostic
remains even when a clean selection supplies type evidence.

The [`joint_unresolved` and `joint_witness` rules](typing/README.md#selected-joint-wrappers)
check which callers can constrain a wrapper returning a selected joint value.
The selected value must itself be supported, not merely have a recoverable type.
For example, when `renamed` is a joint type/row scheme,
`{good: "independent", bad: renamed}.good` can constrain a private parameter as
`String`, but selecting `.bad` cannot supply a monomorphic callable constraint.
[Joint monotype selection remains unsupported](#public-generic-function-scheme-aliases),
even if the declaration's ordinary binders are unused in its signature. Moving
that field through a local, a destructuring or `match` binding, or an omitted
private return does not select an instance. Invoking that transported value
cannot contribute its recovery result to private signature inference either.

The [`reject_alternatives` rule](typing/README.md#uncommitted-scalar-producers) checks all-rejected scalar branches.
[`clean_alternatives`](typing/README.md#independent-private-arguments) checks equal independent scalar witnesses.
Wrapping a selected value in `begin`, an `if` branch, or a `match` result does
not erase this distinction. Joins use independently supported branch values;
an expected recovery type alone cannot certify an all-rejected result. A clean
selected field of a saved record remains a constraint whether selected by dot
or by a pattern, even when an unselected sibling was rejected. The selection
still depends on any guard or block prefix required to obtain that field.
Passing the entire record also requires the rejected sibling. The check in
`examples/specification/check/integer-zero-divisor-field-selection/` shows that
selecting a clean field preserves the invocation's effects.
A rejected selected value remains ineligible for an omitted private
parameter or return, while an independent `relay("valid")` can still supply
`String` in either call order. Whole-body rejection still prevents an enclosing
invocation or tentative local completion from being admitted; it does not erase
an unrelated clean tail's private type contribution. The selected-transport
[`JSON`](../../examples/specification/check/generic-joint-public-selected-transport-json/)
and [`human`](../../examples/specification/check/generic-joint-public-selected-transport-human/)
examples observe the original rejection without a derived `String` mismatch.
The [`selected-field semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/selected_field_constraints.rs)
also inspect producer and relay signatures with no independent caller, mixed
branches, patterns, and later independent local completion.

If any `if` or `else if` condition depends on a rejected value, no part of
the conditional's result can constrain an omitted private parameter or
return type. A `match` cannot supply result evidence if an arm test needed
for selection depends on a rejected value. For example, matching `{bad: 0}`
inspects `.bad`, so a rejected `.bad` prevents even the fallback result from
supplying evidence. This also applies to a nested field or constructor payload
tested by a later arm. A top-level wildcard or binding arm ends the selection
tests; a pattern after that catch-all cannot make the result depend on a
rejected value. Wildcards and bindings within a pattern do not test their
fields or payloads. Reading a bound value retains its refusal, but selecting
an independent field or payload can still supply private type evidence.
A field named by a pattern but absent from a known record reports a missing
field; it does not select a value or inherit refusal from a present sibling.
This does not clear a refusal of the whole scrutinee. A wholly rejected
scrutinee does not supply a record or constructor to inspect. A catch-all can
supply an independent result type without testing the scrutinee, but using
that result as a call argument still requires scrutinee evaluation.

A divisor refusal in a block prefix prevents a value test of the block's
result, including a test of any field in a record tail. Saving the result in
a local preserves that prerequisite. Neither a type annotation nor a
destructuring binding makes later tests or calls using the saved result
independent of its evaluation.

If `x` is `Int`, a field initializer of `match x / 0` with a wildcard arm
returning `x` can supply the field's type. The arm does not admit evaluation of
the scrutinee. Testing that field against `0` or passing it to a call still
requires its initializer. A refusal confined to one field initializer does
not prevent selection of an independent sibling. Across a branch join,
prerequisites remain attached to the paths that require them. A refusal before
a branch selects its entire result applies to every field of that result.
One branch's independent type does not clear another branch's prerequisite.
A clean field can still supply private result evidence without clearing the
original diagnostics. The check in
`examples/specification/check/integer-zero-divisor-field-selection/`
observes both divisor errors without a derived mismatch at the public caller.

A rejected construction argument also prevents a handler application from
supplying result evidence. For `decode`, `encode`, and `validate`, a rejected
ordinary operand (including an offset where present) prevents the helper's
result from supplying that evidence. For example, `encode Packet from`
followed by a block that evaluates `x / 0` and then returns `{value: x}` has
an independent record type at its operand tail. The refused statement still
prevents `encode` from supplying a result type to an omitted private return.
The same rule applies when an operand has a refused branch and an independent
branch that supplies a type. In
`examples/specification/check/integer-zero-divisor-schema-operands/`,
replacing the divisor with `1` makes the wrapper's inferred result available
for comparison with its caller's written return type.
[Result propagation](#result-propagation), an annotation, or a subsequent
comparison does not restore the refused value.

An omitted private return that depends on a
[constant zero `Int` divisor](#constant-integer-divisor-admission) cannot be
inferred from the rejected operation or completed by a caller's expected
result type. For example, suppose `bad(x)` returns `x / (1 - 1)` and `relay`
returns its input. If `n` has type `Int`, `relay(bad(n))` can determine the
type of `bad`'s parameter, but it admits neither call and supplies no type
constraint for `relay`'s parameter. Calling the producer through a local
alias or saving the call's result in an annotated binding does not restore
that result as evidence for `relay`. Refusal follows the binding that a use
resolves to. A clean shadowing binding supplies its own type, but after its
scope ends a use of the original binding still carries the refusal.
A rejected read in a non-tail statement or in one branch of an argument
prevents the invocation from being admitted. An independent tail or branch
can still supply type evidence; it cannot certify the argument's evaluation.
See the [effect rules](effects.md#effect-labels) for which effects remain
when an argument is refused.
An independent `relay(true)` can determine `Bool` in either call order.

If reading a local callable requires a refused divisor evaluation in its
initializer, the call is rejected. The written callable type can still guide
checking, but the invocation cannot complete another binding or contribute
its invocation effects. For example, after `let xs = []`, suppose `f` is
annotated `fn(Vec<Int>) -> Int` and initialized by `make(x / 0)` with `x: Int`.
The rejected `f(xs)` leaves `xs` available for an independent call that
completes it as `Vec<Bool>`.

A vector or dictionary requires evaluation of every element, key, and value.
An independent block tail in one of these positions can guide component
checking but cannot make the collection supply an omitted return type if
an earlier statement in that block contains a refused divisor. The same
tail can supply the return type when the block itself is returned. In both
cases the divisor error still stands.

A wrong value argument count prevents an inferred ordinary generic call
from committing an instance or completing locals. A divisor refusal in a
supplied required argument also prevents an enclosing invocation from
supplying an omitted private return type. For example, given `id<T>(n: T) -> T`
and `fixed(n: Int) -> Int`, `fixed(id(x / 0, x))` cannot supply an omitted
return. In `fixed(id(x, x / 0))` the refusal is confined to a surplus argument
and does not withdraw the enclosing call's independent written result for
inference. Both forms still report the arity and divisor errors. The
[`private publication check`](../../examples/specification/check/integer-zero-divisor-private-recovery-publication/)
contrasts these caller diagnostics and checks the local callable and
collection boundaries above.

An unresolved named call, including `unknown<Int>(x / 0)`, has no
parameter context. Neither does a generic call whose omitted type arguments
are not supported, such as an ordinary call to a joint type-and-row scheme.
The checker still checks the supplied arguments and carries their divisor
refusals to the enclosing use. It does not admit the invocation or publish
tentative local completions from those arguments. In a handler construction,
the refusal follows the [required-input rule](effects.md#ordered-handler-applications).

Constructor payloads can provide types to one another during checking, but
that context cannot complete a local outside the construction if any payload
is refused. For example, after `let xs = []`, a constructor parameter of
type `Vec<Int>` can provisionally complete `xs`. If a later payload reads a
binding whose initializer was refused because of a zero divisor, that
completion does not escape the construction. This holds even if the read is
followed by a clean tail and adds no new diagnostic. A later independent use
can then complete `xs` as `Vec<Bool>`. Independently typed payloads still provide
selected-value evidence for pattern bindings. The check in
`examples/specification/check/integer-zero-divisor-required-inputs/` observes
the independent use without a derived vector type mismatch.

The same restriction holds through multiple private calls, regardless of
where the callee is declared. A wrapper returning `bad(x) + 1` cannot infer
an omitted `Int` return from the operator when its operand is a refused
result. A branch returning `Some(bad(x) + 1)` likewise cannot supply an
item type to a `None` on the other branch. If the wrapper instead calls
`bad(x)` in a statement and returns an independent `1`, the tail can still
supply `Int` for inference. It does not clear the error in `bad`. The semantic
regressions in
`crates/veln-sema/src/tests/integer_divisor_recovery/dependent_calls.rs`
check both outcomes, with a nonzero divisor as a control.

A recursive group cannot reuse a refused divisor result to establish its own
omitted returns. For example, if one branch returns `bad(x) + 1`, where
`bad(x)` returns `x / 0`, and the other calls the same function recursively,
neither branch supplies an omitted return type. Passing the recursive result
to another function with a written signature does not make that result
available. A branch that supplies `x: Int` independently can still establish
`Int` without clearing the divisor error. A written return type also remains
available for type comparisons at callers.

An argument that is still waiting for a recursive result is not a refused
value. Its type can participate in a provisional return for rechecking.
That type can come from an independent expression or from compatible context.
For example, `let pending = f()` followed by `choose(1, pending)` can
establish an `Int` candidate when `choose<T>` takes two `T` arguments and
returns `T`. The first argument determines `T`; the second is checked against
`Int` on rechecking. Passing the bare recursive call as in `choose(1, f())`
does not seed the return: the sibling solves `T` but does not establish the
pending argument's type. A generic call also cannot supply a candidate while
any type argument remains unsolved, even if the callee's written result is
concrete. A known incompatible argument prevents admission.

A contextually typed `None` or `Box(None)` can participate in a recursive
join when the fixed parameter supplies its type. The context does not prove
that the argument or constructor payload can be evaluated.

Do not publish a generic instance, invocation effects, or caller constraints
that depend on a required evaluation refused because of a zero divisor.
This includes a refusal discovered when checking a provisional return. For
example, suppose a local `seed` joins `1` with a recursive call and the body
returns `seed` after a `defer`. If the deferred body needs a refused result,
the provisional `Int` cannot escape as an inferred return. This holds for an
inline refusal and for a call in the deferred body, including when call sites
supply an omitted parameter of the callee. It also holds when the deferred
statement and the dependent result are inside a `begin` block. The
prerequisite follows that result through a binding, a selected record field
or constructor payload, or a result arm of an `if` or `match`. A written
payload type does not establish that its initializer can be evaluated.
For example, if `Pair` has two `Int` payloads and `pending` depends on
such a refused evaluation, `let Pair(n, _) = Pair(pending, 2)` cannot
supply an omitted return type from `n`. Selecting the second payload with
`let Pair(_, n) = Pair(pending, 2)` can still supply `Int` for inference.
The same distinction applies to sibling fields and to an independent arm
result that ignores the scrutinee. None of these selections clears the
original divisor error. A deferred body with a compatible unit result can
preserve the candidate while waiting for a recursive result. If the dividend
of `f(true) / 0` in that body still waits for `f`'s return type, the zero alone
neither establishes an `Int` result nor proves a refusal. While a divisor
check needed by a provisional return remains unresolved, the candidate can
seed body rechecking, but neither it nor a return that depends on it supplies
call-site constraints. Other arguments can still infer omitted parameter types
independently. For example, in a deferred `source(1.0) / 0`, the argument
`1.0` can establish the omitted parameter of `fn source(n)`, whose tail is
`n`, without using the provisional return of the enclosing function.
If the deferred body instead evaluates `source(f(true)) / 0`, the
provisional return can supply a tentative type for `source`'s omitted
parameter during rechecking. The tentative type can also pass through a
chain of locals and private calls. For example, if a deferred body binds
`let next = source(f(true))` and then uses `finish(next)` as the dividend,
rechecking can tentatively infer the omitted parameter of `finish`, whose
tail is that parameter. The candidate and types that depend solely on it
can constrain ordinary callers only after the recheck settles the return.
If the candidate is withdrawn, the dependent parameters
and returns remain unresolved throughout the chain. The check still applies
when the dependent division is evaluated in a list element, even if the
list's value is discarded. Independent types, such as a wrapper's `Float`
tail after a discarded recursive call, can still constrain callers.

Advancing an independent chain during rechecking does not reorder competing
constraints on the same omitted parameter. For example, two calls to `pick`
can wait on different private results. If the `Bool` argument settles the
parameter before the `Float` argument is available, `pick` keeps the `Bool`
parameter and the call with the `Float` argument reports a mismatch.

With a `Float` candidate, `source(f(true)) / 0` can settle the return as
`Float`. The `Int` divisor reports a type mismatch, not a zero-divisor
refusal. With an `Int` candidate, rechecking can discover a refusal and
withdraw the candidate. If `source`'s parameter and return depended solely
on that candidate, they remain unresolved. The rejected candidate alone
cannot justify a zero-divisor diagnostic in the final check. A written `Int`
parameter with `source` returning that parameter still supplies independent
`Int` evidence for that diagnostic. The
[`recursive dividend check`](../../examples/specification/check/integer-zero-divisor-recursive-dividend-json/)
verifies the `Float` mismatch and the consuming caller's effect. The
[recursive dividend semantic tests](#references) contrast the tentative and
written `Int` parameters and check that an independent wrapper can still
constrain its caller. An unrelated ordinary
statement with a divisor error does not remove a type supplied by a
non-provisional, independent tail.

The checks in `examples/specification/check/private-recursive-guard-inference/`
and `examples/specification/check/private-recursive-composite-inference/`
exercise accepted recursive inference without a return expectation at the
caller. The regressions in
`crates/veln-sema/src/tests/integer_divisor_recovery/dependent_calls/composite_seeds.rs`
contrast the saved pending read with the bare recursive call and the unsolved
type argument. The diagnostics check in
`examples/specification/check/integer-zero-divisor-private-return-scoping-human/`
and the semantic regressions in
`crates/veln-sema/src/tests/integer_divisor_recovery/dependent_calls/candidate_publication.rs`
check that a refused prerequisite does not publish a dependent result or
invocation, without suppressing constraints or effects from independent calls.

A selected independent branch or field can still supply type evidence; it does
not make the refused evaluation admissible. An ordinary recursive argument
mismatch does not by itself withdraw an independently established result. For example,
if `f` returns `{pending: identity<Int>(f()), seed: true}.seed`, the recursive
argument to `identity<Int>` is incompatible with `Bool`. The call is
rejected, but a caller expecting `Int` still sees the inferred `Bool` result
and reports a mismatch. The caller diagnostics in
`examples/specification/check/integer-zero-divisor-private-return-scoping-human/`
contrast that case with a return that depends on a refused divisor.

A private result that depends on a
[refused effect invocation](effects.md#refused-effect-arguments) cannot be
inferred from the recovered type of a handler application or `perform`.

A compiler-known call such as `task::spawn_with(entry, x / 0)` does not
establish `Task<Int>` as an omitted return, with or without explicit type
arguments. A written type argument supplies context, not admission for the
rejected operand. With a compatible `entry` and `x / 1` instead, the
invocation supplies `Task<Int>`; a caller expecting `Int` then reports a
result mismatch. The check in
`examples/specification/check/integer-zero-divisor-value-recovery/` covers the
explicitly typed call. The tests in
`crates/veln-sema/src/tests/integer_divisor_recovery/constructors_and_handlers.rs`
also contrast inferred task calls with accepted and refused inputs.

The [aggregate rules `aggregate_unresolved`, `aggregate_independent` and `member_clean`](typing/README.md#selected-aggregate-callers)
check selected joint members against an independent caller.
Collections and ADT constructors do not remove the restriction on a selected
value. For example, `[{bad: renamed}.bad]`, a dictionary key or value containing
that selection, and `Some({bad: renamed}.bad)` cannot publish its recovery
callable shape through an omitted private return or parameter. An independent
string caller may still determine that parameter in either source order. A
vector requires every element, and a dictionary requires every key and value.
If a member is available only as a diagnostic recovery type, the collection
cannot be used as an accepted argument or determine an omitted private
signature. When a member lacks a type bound of its own, other members can
still supply independent bounds and retain their evaluation effects. These
bounds do not admit the collection expression. A clean record field or
constructor payload can still supply independent type evidence when selected
without testing a rejected value. In the check at
`examples/specification/check/integer-zero-divisor-required-inputs/`, only the
independent `Bool` call constrains the omitted private parameter. The compiler
regressions in `crates/veln-sema/src/tests/integer_divisor_recovery.rs` compare
the inferred signature, committed generic instances, and invocation effects
with otherwise equivalent nonzero divisors.

The same refusal applies when a transported callback is an argument of a later
explicit generic call: a diagnostic-only callable shape does not justify an
accepted type/row instance or tentative local completion. A separate clean
payload and a later valid instance still retain their own substitutions and
original declaration targets. The
[`saved-payload compiler tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/concrete_payload_locals.rs)
check these accepted-call facts as well as effects.

The [pattern rules `flow_pack` and `flow_unpack`](typing/README.md#constructor-pattern-evidence) check selected builtin paths.
Constructor payload patterns preserve the same distinction, including when a
concrete payload annotation would otherwise reconstruct the refused callable
shape. Extracting and invoking that payload does not publish the rejected
callable's result or invocation effects. A separate clean payload may still
constrain an omitted private result. The aggregate-provenance
[`JSON`](../../examples/specification/check/generic-joint-public-aggregate-provenance-json/)
and [`human`](../../examples/specification/check/generic-joint-public-aggregate-provenance-human/)
examples retain the joint-value rejection without a derived string mismatch or
public `net` requirement. The
[`semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/aggregate_selected_provenance.rs)
also check wrapper expressions, constructor patterns, caller ordering, clean
members, and retained evaluation effects.

The [saved invocation rules `saved_clean` and `saved_refused`](typing/README.md#constructor-pattern-evidence)
check the selected callback row for nullary calls.
Saving a constructor in an unannotated or annotated local retains these payload
facts for later aliases, projections, and patterns. Its declared nominal shape
is not an admission certificate for a rejected payload. Independent initializer
evaluation effects and a clean payload's invocation effects still remain. The
[`saved-payload JSON example`](../../examples/specification/check/generic-joint-public-concrete-payload-locals-json/)
and its [`human counterpart`](../../examples/specification/check/generic-joint-public-concrete-payload-locals-human/)
contrast these requirements with the absence of the rejected callback's `net`.

The same admission boundary applies to compiler-known typed calls inside a
joint call's argument block. An unresolved annotation in
`channel::bounded<Missing>(1)` rejects that enclosing instance. The channel
expression's independent `concurrency` requirement remains, but the enclosing
invocation's effects and tentative completion of outer locals do not.
Function types written in those type arguments validate their effects and rows
in the caller's package, imports, and rigid binder scope too. For example,
`channel::bounded<fn() -> Int effects [Missing]>(1)` reports `effect.unknown`
when `Missing` is not a visible effect; an undeclared `...E` instead reports
`effect.row_unbound`. Neither annotation silently removes the enclosing
invocation's effects from a successful program. With a legal type argument,
the enclosing accepted call still requires its invocation effects. The
annotation-selection
[`JSON`](../../examples/specification/check/generic-joint-public-annotation-selection-json/)
and [`human`](../../examples/specification/check/generic-joint-public-annotation-selection-human/)
examples also contrast direct clean-field constraints with rejected selected
values, without an unrelated caller supplying the missing parameter type.
A legal qualified generic block annotation such as `api::Item<Int>` instead
preserves the enclosing invocation and its effects. The admission-boundary
[`JSON`](../../examples/specification/check/generic-joint-public-admission-boundaries-json/)
and [`human`](../../examples/specification/check/generic-joint-public-admission-boundaries-human/)
examples corroborate these distinctions and the rejected-export boundary.

The checked
[`private-result example`](../../examples/specification/check/generic-joint-public-nominal-private-results/)
and
[`semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/nominal_private_results.rs)
corroborate inference without an outer expected type, including private
parameter constraints from calls and returned callbacks.

A module immutable value expression has its written annotation type. A module
value is not callable, and explicit type arguments at the call site do not make
it callable. When name resolution selects an available module value, the call
reports `type.not_callable`; when the selected identity is unavailable, the
call does not invent a callable type. In both cases, each call argument is
checked independently. The [name-resolution rules](name-resolution.md#namespaces-and-use-roles)
define declaration selection and shadowing for these calls.

A non-tail expression statement discards its result and does not receive the
enclosing function's return type as an expected type. Its calls still select
independent instances and contribute their invocation and argument-evaluation
effects. Tail expressions, local annotations, and call parameters retain their
expected-type constraints. For monomorphic consumers, ordinary-only generic
consumers, and joint consumers with a complete explicit ordinary list, a known
parameter type still constrains a nested argument call when the outer consumer
is rejected, whether that consumer is pure or effectful. This also applies when
ordinary type inference fails or an explicit type argument is unresolved:
fixed parameter structure and independently resolved explicit substitutions
remain known, but unresolved ordinary binders and rejected inferred solutions
do not. An unresolved part of a written type does not erase its known record
fields or surrounding resolved type constructors. For example, if
`outer<T, U>(x: T)` receives
`outer<String, Missing>(renamed<Int>(argument()))`, `T = String` still
constrains the inner result even though `U` is unresolved. The inner call fails
that result constraint, and neither invocation contributes effects. These
recovery constraints do not accept the outer instance, solve its row, or commit
argument-local completion. The [recovery rule `recover_parameter`](typing/README.md#recovered-parameter-context)
checks a retained primitive parameter and the two empty invocation rows.
The unresolved-consumer
[`JSON`](../../examples/specification/check/generic-joint-public-unresolved-consumer-json/)
and [`human`](../../examples/specification/check/generic-joint-public-unresolved-consumer-human/)
examples also retain an independently evaluated argument's `fs` effect.
The [direct call rules `synth_direct` and `synth_direct_effects`](typing/README.md#direct-calls) check
parameter context, admission and closed invocation effects separately from
any effects in a written callback result.
A value-argument count mismatch preserves context for the supplied fixed prefix;
an extra argument has no parameter context. The
[`fixed_call_argument_prefix`, `fixed_call_missing_argument` and `fixed_call_extra_argument` checks](typing/README.md#explicit-generic-value-arity)
compare fixed value-arity refusal without relying on a tentative substitution. Parentheses and a `begin` argument
preserve known parameter context. A wrong ordinary-type-list length exits
before parameter checking. An explicit annotation that cannot supply a recovery
type does so too, for example an invalid type application such as
`Vec<Int, String>` or an unavailable refinement identity in a source function.
On these exits, arguments are checked independently, without consumer parameter
context.
An unresolved call-bound row or a rejected row solution does not provide
independently known context. The [effect rules](effects.md#effect-labels)
define which invocation and argument-evaluation effects survive rejection.
The compiler and JVM examples under
[public scheme aliases](#public-generic-function-scheme-aliases) corroborate
discarded joint-call results. The checked result-context
[`JSON`](../../examples/specification/check/generic-joint-public-result-contexts-json/)
and [`human`](../../examples/specification/check/generic-joint-public-result-contexts-human/)
examples contrast rejected nested calls with accepted calls through private
wrappers.

A joint consumer with an omitted ordinary list is outside this parameter-context
guarantee. The call reports `type.explicit_type_arguments` and checks its
arguments independently, without guaranteeing consumer parameter context even
for a fixed parameter type. For example, with a fixed `String` parameter,
`rejected(renamed<Int>(1))` does not constrain the nested call's result to
`String`. Writing `rejected<Int>(renamed<Int>(1))` supplies that context and
reports the nested call's `Int`/`String` result mismatch. The omitted-consumer
[`JSON`](../../examples/specification/check/generic-joint-public-omitted-consumer-json/)
and [`human`](../../examples/specification/check/generic-joint-public-omitted-consumer-human/)
examples contrast this unsupported boundary with the explicit-consumer
[`JSON`](../../examples/specification/check/generic-joint-public-explicit-consumer-json/)
and [`human`](../../examples/specification/check/generic-joint-public-explicit-consumer-human/)
examples.

The [body rules `body_tail` and `body_empty`](typing/README.md#body-results)
check the result of `begin` and direct conditional branches.
A `begin` expression checks its body in a nested lexical type environment. Its
final expression supplies the `begin` type and receives the enclosing expected
type. A body with no final expression has type `()`. Bindings declared inside
the body do not escape it. A terminated handled block uses the same body typing
and expected-type flow. Its bindings do not enter handler arguments and do not
escape the handler expression. Local annotations in nested `begin`, handled
block, and `defer` bodies, including a `begin` used as a handler operation
clause, receive the same type-name and schema-boundary checks as local
annotations in a function body. A schema declaration is not an ordinary type,
and schema-only primitive spellings remain invalid in these annotations.

A deferred computation must have type `()`. This applies to the operand of
`defer Expr` as well as the body of `defer NL Body end`; a short statement does
not silently discard a non-unit result. A bare `let` is not an expression
operand. Postfix `?` anywhere in the deferred computation reports
`defer.propagation`; a non-unit block reports `defer.non_unit`; and another
`defer` inside it reports `defer.nested`, including within a nested `begin`,
conditional, or match expression. These restrictions prevent a
deferred block from replacing the cleanup region's value or transferring
result propagation out of the block. Statements following the `defer` statement
are checked in their enclosing context; a later `?` follows the normal
[result-propagation rules](#result-propagation). The [`try_deferred` and
`try_ordinary` rules](typing/README.md#postfix-projection) distinguish the two scopes.

Typed holes use the same concrete expected-type flow as other subexpressions.
When a hole appears under a concrete return, call argument, record field, `if`
branch, `match` arm, or constructor payload context, the hole diagnostic and
JSON details report that type and use it to build advisory symbol candidate
queries.

When a local `let` binding omits its annotation and its initializer leaves the
binding type with `unknown`, later same-function uses may fix the binding to
one concrete type. Implemented constraining uses are declared return
positions, local `let` annotations, call arguments, record fields, match arm
results, `if` branch results, constructor payloads, collection elements, and
dictionary values. Numeric operands also constrain a bare local to the selected
operand type under the [operator rules](#operators-and-diagnostics).
The expected type must be concrete; expected types that still contain
`unknown` are not enough to fix the binding. The binding remains monomorphic:
after one concrete type is fixed, a later incompatible use reports
`type.mismatch`. The [`synth_local` and `check_synth` certificate](typing/README.md#local-expression-certificates)
checks the read type separately from assignment to the typed root. Assignment
uses [`assign_resolved_source`](typing/README.md#source-variance) when the
source arguments differ.
When a first read obtains a complete vector type from a standalone local
annotation, a declared return, or the written parameter of a checked root
call, the [`check_delayed_empty_vector` certificate](typing/README.md#vector-elements)
checks the earlier empty initializer against that context. This includes a
written parameter independent of the omitted binders of a selected ordinary
scheme, including a transparent alias. The same certificate checks a first read through two-way `if` branch tails and direct
`match` arm results when the enclosing conditional receives a written local,
return or checked call-argument context.
For a bare argument to an admitted standalone fixed call, the certificate can
also use a parameter type independently derived from the selected declaration
when it equals the completed binding type. If no same-function use fixes every
`unknown` part of the binding type, checking reports `type.local_inference_incomplete` at the
omitted binding. Initializers with an ambiguous concrete shape, including
empty collection literals, `Nil`, empty dictionary literals, and nullary
generic constructors, use the existing ambiguity diagnostics until a concrete
same-function expected type fixes the binding. The JSON details identify the
local binding slot and include the current inferred type.
For a direct generic call initializer, the [pending-instance boundary](#inferred-generic-direct-calls)
uses this same local completion flow and incompleteness diagnostic, with
additional initializing-call and unresolved-binder provenance.

A known numeric result does not by itself complete unknown parts of its
inputs. For example, after `let values = []`, arithmetic using
`vec_len(values)` can have type `Int` while the vector's element type remains
unknown. The [`selected_query_admit` and `selected_query_refuse_excess` rules](typing/README.md#invocation)
check the corresponding call to a resolved standard declaration when its
collection operand is known. A later `let fixed: Vec<String> = values` completes that element as
`String`; an independent function can instead complete it as `Int`. This also
applies when the arithmetic is inside `defer`, includes an annotated module
value as another operand, or reads different transparent aliases of the same
incomplete vector. Independent incomplete vectors remain independently
constrainable even when they occur in the same arithmetic expression.
Deferred captures retain the binding types available at registration. A later
outer annotation can complete the enclosing local without replacing the
incomplete element type in its earlier capture. Without a constraining later
use, the incomplete vector still reports `type.local_inference_incomplete`.
Discovering the numeric shape cannot commit speculative completion. Conversely,
a constraining use in an evaluated operand block supplies its normal completion
to later operands.
The checked
[`pending-local arithmetic example`](../../examples/specification/check/numeric-pending-local-fallback/)
corroborates later completion in ordinary and deferred bodies.

An unannotated immutable parameter or local and its unannotated transparent
aliases share compatible type information inferred for any group member. A
concrete group fact fills corresponding `unknown` positions recursively,
including type arguments nested inside other named types. A `match` whose
constructor arms resolve one member to a concrete ADT therefore fixes the
persistent type presented by every compatible member that still has unknown
positions. Constructor and residual refinements temporarily narrow that shared
type in the matching arm. After the arm, all still-unannotated members present
the inferred concrete type, including for private-parameter completeness
checking. An explicitly annotated member keeps its own declared presentation
while the group retains one feasible match domain.

Later direct and local-scheme-alias calls use the completed monotype of the
original binding and its transparent aliases, not the incomplete initializer
type. For example, after `let xs = []`, `let ys = xs`, and
`let fixed: Vec<Int> = ys`, `identity(xs)` selects `T = Vec<Int>`. A known
parameter context can supply the same completion within a call. For example,
with `choose<T>(fixed: Vec<Int>, value: T) -> T`, `choose(xs, ys)` completes
both aliases and selects `T = Vec<Int>`. Its unannotated stored result retains
that completed type for subsequent calls. This also applies to `None` and
pending ordinary generic call results. Completion of these monomorphic
values does not select an unresolved generic callback or specialize a retained
function scheme. A rejected enclosing call leaves no tentative completion in
the alias group, even when an argument block contains a successful nested use.
The [`check_delayed_empty_vector` comparison](typing/README.md#vector-elements)
checks a written completion after an independently rejected argument block.
Accepted calls retain their concrete
[invocation effects](effects.md#effect-labels) through private wrappers.

[Rules `synth_vector` and `check_vector`](typing/README.md#vector-elements) check homogeneous synthesis and assignment to a known element type.
Non-empty `Vec<T>` and `Dict<K, V>` literals infer their element, key, and
value positions from every successfully typed contribution. The
[private collection result comparison (`contribution_same`, `source_union`)](typing/README.md#private-collection-results)
uses these contributions to check omitted results. Same-constructor
compiler-owned immutable types recursively join every argument. For source
ADTs, covariant arguments use the bounded join and contravariant arguments use
the bounded meet. Invariant or irrelevant arguments require exact admission,
as do arguments whose variance metadata is missing or unusable. Structural
function joins and other positive contributions may use the applicable
[bounded rules](#bounded-joins-and-meets), including contributed-candidate
fallback. Constructor refinements join into a declaration-ordered variant set,
independent of source order. A join containing every declared
variant, or a join of a refinement and its base ADT, becomes the base ADT. A
contribution that produces its own diagnostic does not change the accumulated
type, so a later successful contribution joins with only the preceding
successful facts. Other conflicting facts remain focused `type.mismatch`
diagnostics at the incompatible element, key, or value.

The [match result rules `synth_match` and `check_match`](typing/README.md#match-results)
check arm contributions and assignment to a complete contextual type.
Complete record contributions join structurally only when they have identical
field-name sets. In that case, inference matches fields by name and recursively
applies the same bounded join to every corresponding field. Field declaration
order and contribution order do not change the resolved type or its
presentation. The contribution is admitted only when every corresponding
field is structurally admissible. An exact-argument mismatch or another
structurally inadmissible recursive field leaves the accumulated type,
presentation, and alias provenance unchanged. A compatible recursive field
whose bounded join has no unique result remains admitted and keeps the
enclosing result unresolved until a later contribution or explicit context
completes it. Records with different field-name sets do not synthesize a merged
field set. They use the contributed-candidate fallback described below, which
can select a unique width-compatible record only when that exact record was
contributed. This state-preservation rule also applies to unannotated `if` and
`match` results and to omitted private results: a rejected record branch
reports its mismatch, and later compatible branches continue from the last
admitted record type.
For a complete single-field record nested to depth `D`, deterministic work
counters visit `D + 1` type nodes during join setup, contribution acceptance,
and result materialization. Rejecting an incompatible leaf visits the same
number of nodes without materializing a result or changing the admitted join.

When a private non-exported helper without ordinary type binders omits parameter
or return annotations, same-module concrete call sites may constrain the
helper's single monomorphic signature. Concrete argument expressions constrain
omitted parameters. A concrete expected result type at a helper call constrains
an omitted return type, and body tail facts are checked against the inferred
return type. Body facts and call-site facts must agree; a later incompatible
call reports `type.mismatch` at the failed argument or expected-result use. When the body
tail is a resolved constructor, an omitted return retains the constructor
singleton and its resolved generic arguments. It can therefore satisfy a
refined call parameter without an annotation. A compatible function-value
context can instead fix that omitted result to the base ADT before function
compatibility is checked. An ordinary direct call widens the singleton at the
call boundary without replacing the inferred helper signature. Direct recursive
edges do not supply inference facts for the recursive helper itself, so an
omitted recursive slot still needs a non-recursive concrete fact or an
annotation. Public functions, tests, functions with ordinary type binders,
exported aliases, and imported public functions do not receive inferred
signatures. An inferred private signature cannot retain a rigid type parameter
owned by another declaration. This exclusion applies
recursively through named type arguments, records, and fixed or variadic
function types, including expected function-value and callback results. The
foreign contribution does not constrain an omitted parameter or result. Its
caller instead checks against concrete facts from other valid callers, and
changing caller declaration order does not change the inferred private
signature. The focused semantic tests are in
`crates/veln-sema/src/tests/generic_function_semantic_binders.rs`.

When the tail is a local with an explicit refinement annotation, an omitted
private result retains the resolved refinement. This applies to local and
imported ADTs; the inferred result uses the resolved ADT's canonical display
name rather than preserving a module qualifier from the local annotation.
For an omitted private result whose final expression is `if` or `match`, typed
branches with refinements of the same instantiated ADT use the control-flow
result join described below. Equal constructor singletons retain that
singleton. The [builtin join rules `contribution_same`, `contribution_forward`
and `contribution_reverse`](typing/README.md#vector-elements) check this
distinction for two-variant builtins. Different singletons can retain a finite refinement set instead of
widening immediately to the base ADT.

Empty `Vec<T>` literals, `Nil` for `List<T>`, and empty dictionary literals
accept concrete expected collection types from local annotations, return
positions, call arguments, record fields, match arm results, constructor
payloads, and compiler-known prelude helper result context for callback return
values. `Nil` in an omitted local binding may also be fixed by a later
same-function use. Empty dictionary literals use `{}` when the expected type
is `Dict<K, V>`; a later same-function use may fix an omitted local `{}`
binding to that dictionary type. Without a dictionary expectation, `{}`
remains an empty record literal. Transparent monomorphic aliases share this
later dictionary completion. For example:

```veln
fn completed() -> Dict<String, Int>
	let xs = {}
	let ys = xs
	let fixed: Dict<String, Int> = ys
	xs
end
```

The annotation fixes both `xs` and `ys` to `Dict<String, Int>`. A known call
parameter or an explicit ordinary type argument can supply the same concrete
dictionary context, including directly to a `{}` argument. This chooses one
monotype; it does not generalize the bindings. A rejected enclosing generic
call leaves no tentative dictionary completion in either alias, so a later
valid context can still choose another dictionary type. The
[`dictionary semantic tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/dictionary_effects.rs)
check direct and aliased arguments, context-free empty records, and rejection
recovery.

An expected collection type that still contains `unknown` is not concrete enough
for an empty collection literal.
When an empty collection literal still lacks concrete context, its
`type.inference_ambiguous` JSON details identify the empty collection slot,
current inferred type, and empty collection type-context constraint.
Record field and constructor payload expected types propagate recursively
through nested initializer expressions when every enclosing field or payload
type is concrete. This lets empty collection literals and nullary
source-declared constructors inside nested record literals and constructor
payloads use the same concrete context they would receive at the top level.
For a record of empty vectors, a later
[format-neutral `encode` operand](source-surface.md#schema-operations) can
supply the complete record context to an unannotated local initializer. The
[`check_record` and `check_delayed_empty_vector` comparison](typing/README.md#vector-elements)
checks this first-use context against the selected schema, including nested
record fields.

A payload constructor for `Option`, `Result` or `List` retains the arguments
of a complete matching expectation if its inferred type can be assigned to
that expectation's base. The selected variant remains the constructor's own
variant. This applies to a written annotation and to a complete type projected
from an enclosing payload. For example, if `Ready(Int)` belongs to `State`,
`Some(Ready(1))` with an `Option<State>` expectation has type
`Option<State>::Some`. A constructor that receives no expectation still
infers its arguments from payloads, even when the enclosing expression has
a concrete field or payload type that was not projected. With an expected
`List<State>`, `Cons(Ready, xs)` accepts `xs: List<State>` or
`xs: List<State::Closed>`: the head and tail can both satisfy the payload types
of the expected list. A `Cons` head can also supply a narrower construction
hint for a tail that needs context, without narrowing the result arguments. See
[`contextual_constructor_result` and `cons_head_context`](typing/README.md#contextual-builtin-constructors)
for the result and payload rules.

Payload-carrying ADT constructors infer omitted type arguments from payload
expressions when there is no surrounding expected ADT type. The constructor
name must resolve to one visible variant, and every type argument must become
concrete from the payloads. Repeated uses of the same type parameter join
same-ADT constructor refinements by the aggregate join rule. Other incompatible
later payloads report `type.mismatch` at that payload expression. If payloads
leave a constructor type argument as `unknown`, the
constructor reports `type.inference_ambiguous` with a constructor slot kind,
current inferred type, and constructor type-context constraint. Where an independently inferred whole
payload covers every variant of its source ADT, its type-argument contribution
is the base ADT by the [`union_complete`](typing/README.md#inferred-payload-constructors),
even if the ADT declares only one variant. The payload expression itself
keeps its singleton type. Bare,
type-qualified,
import-alias-qualified, and import-alias-and-type-qualified constructor forms
use the same visibility and descriptor resolution rules as constructor calls
with expected type context. When visible ADTs share an unqualified constructor
leaf, an expected ADT selects the variant owned by that ADT for both nullary
and payload-carrying constructors. Without that expectation the ordinary
ambiguity rule applies. Nullary generic constructors still require surrounding
type context. The [rules `inferred_option_some` and
`inferred_source_direct_payloads`](typing/README.md#inferred-payload-constructors)
check applications whose whole payloads determine distinct type arguments.

An explicit import alias is one of these import qualifiers; it does not create
a second type, schema, or constructor identity. After the import is selected,
type annotations, variant refinements, constructors, patterns, schema
composition, and schema operations use the target declaration's package and
module identity. The explicit alias contributes no bare type or constructor
candidate. The [name-resolution contract](name-resolution.md#explicit-import-aliases)
defines qualifier selection and quarantine; this page's compatibility,
inference, visibility, and payload rules apply to the selected identity without
regard to the local qualifier spelling. The [schema rules `schema_binary_decode`,
`schema_binary_encode`, `schema_neutral_encode`, `schema_validate_refined` and
`schema_checked_operands`](typing/README.md#schema-operation-certificates)
use the selected schema shape to check the operand types and result wrapper.

The owner package is part of a source ADT's nominal identity. ADTs with equal
type and module spellings but different owner packages remain distinct, even
when their variant names and payload shapes match. A value, refinement, or
constructor selected from one owner is not compatible with the namesake
selected from another owner.

Type annotations resolve imported identities in the package and module that
own the annotated declaration. If a bare annotation has several eligible
imports of the same name after ordinary lookup, it retains their common
terminal identity only if all of them resolve to that identity. An import of
the type itself and an import of its re-export can therefore agree. Distinct
terminals never supply a selected type by import order. This applies to function and handler parameters
and results, module values, local bindings, nested function types, ADT
constructor payloads, and schema fields. If same-spelled modules in two
packages bind one qualifier to different nominal declarations, each annotation
retains the declaration selected by its own package's import. Type-versus-schema
classification also uses that selected package. Source loading order does not
let a namesake type, type alias, or schema from another package replace that
identity during checking or lowering.

An import with an invalid-cased target segment or explicit alias remains
unavailable for normal type and constructor lookup. If correcting that casing
selects one source module and one visible public ADT or constructor in the
import's target package, the checker retains the target identity only for
independent failures. A same-spelled ADT or constructor in another package
cannot satisfy this recovery. The checker checks constructor payload arity and
uses the selected ADT's finite domain for match exhaustiveness. These checks
apply to constructor paths written through the invalid explicit alias and
through the quarantined import's full written target path. They do not accept
the import, publish a type fact, or make the containing module executable.

The payload-observing collection and option/result helpers use their
[source-owned ordinary schemes](prelude-helpers.md#inference-boundary-inventory).
Container, callback, accumulator and expected-result constraints jointly
complete their declared type parameters. An independently typed callback can
therefore determine an empty input's payload; a query's scalar result does not
default an otherwise missing payload. An explicit `_with` context supplies the
first callback argument. The callback relationships include:

| Input | Helpers | Callback facts |
| --- | --- | --- |
| `Vec<T>` | `vec_map`, `vec_filter`, `vec_fold`, `vec_try_map`, `vec_try_map_with` | item `T`; `_with` also supplies context |
| `List<T>` | `list_map`, `list_filter`, `list_fold`, `list_try_map` | item `T` |
| `Dict<K,V>` | `dict_map`, `dict_map_with`, `dict_filter`, `dict_filter_with`, `dict_try_map`, `dict_try_map_with`, `dict_fold`, `dict_fold_with` | key `K`, value `V`; folds also constrain accumulator |
| `Option<T>` | `option_map`, `option_and_then` | item `T` |
| `Result<T,E>` | `result_map`, `result_and_then`, `result_map_err` | success `T` or error `E` |

The `std` package's `io_provider::state` and `io_provider::update` declarations
also receive API-specific generic call signatures. `state` infers `T` from its
initial value or an expected `io_provider::State<T>`. A concrete expected state
type supplies `T` as the expected type of the initial value expression. For
example, `let cell: io_provider::State<Option<Int>> = io_provider::state(None)`
resolves `None` as `Option<Int>`. Without a concrete state expectation, an
otherwise ambiguous initial value retains its ordinary inference diagnostic.
The [`provider_state_context`, `provider_state_inferred`, `provider_state_variant` and `provider_state_nominal` rules](typing/README.md#standard-provider-state-allocations)
check the specialized one-argument allocation with a resolved standard owner
and a complete initializer type, separately from the result observation.
`update` infers `T` from the cell and `C` from the context value. It infers `R`
from the callback's returned record when available, or from the expected result
otherwise. It then checks a pure `fn(T, C) -> {state: T, result: R}` callback.
The [`provider_update_callback_result` and `provider_update_callback` rules](typing/README.md#standard-provider-state-allocations)
check the complete-operand case where the callback supplies `R`.
These rules use the checked types of the argument expressions. Record-field
expressions and branch-selected state values or callbacks therefore supply
their concrete types. When a `state` initializer is a list, `if`, or `match`,
lowering retains the joined concrete type of compatible contributions through
checked core and typed IR. This includes nested named arguments and records
with the same named fields in different source orders. It also includes
record-width joins that select the unique contributed record accepted by every
contribution. These results do not depend on which compatible contribution
appears first. Source-ADT arguments use their checked parameter variance in
these joins. Covariant positions use a bounded join, contravariant positions
use a bounded meet, and an incompatible invariant position reports
`type.mismatch` before checked core or typed IR is produced. Ordinary function
bodies and handler operation clauses preserve the resulting `State<T>` type
through checked core and typed IR. The `T` argument of `State<T>` is invariant:
a cell cannot be assigned to a state type with a wider or narrower value shape.
This preserves the value type expected by every callback that shares the cell.
The rules preserve the generic arguments through core lowering instead of
replacing them with `unknown`. The opaque state API and its runtime behavior
are specified by
[Standard-library filesystem and byte IO](standard-library-filesystem-io.md#atomic-state).
The package identity is part of this compiler-known boundary. A declaration in
another package keeps its declared parameter and result types during checking,
checked-core lowering, and typed-IR lowering even if its module and function
names are also `std::io_provider::state` or `std::io_provider::update`.

The same expected-function rule applies to ordinary same-module helpers, visible
imported public helpers, public aliases, concrete function-typed local bindings,
record fields, return expressions, `match` arms, `if` branches, constructor
payloads, and collection elements. A named same-module private callback receives
omitted parameter types from one concrete function type and its body return is
checked against the concrete return type. Effects are checked as part of
function compatibility.

The [rules `callback_direct` and `callback_local`](typing/README.md#private-callback-inputs)
check scalar parameter contributions from concrete fixed function contexts.
A named private callback in an omitted local binding may receive one later
concrete function expected type through one direct binding hop. Aliases of
aliases, imported functions, public boundary signatures, and function types
containing `unknown` do not constrain the callback. Conflicting later uses report
`type.mismatch` at the incompatible use. Source-backed prelude helpers without a
compiler-known callback rule use their concrete embedded source callback
signature; an unknown-containing signature does not constrain the callback.
Public callback signatures, exported aliases, and recursive slots inferred only
from recursion remain uninferred.

Concrete record, constructor, branch, and collection contexts recurse into
initializers. [Rules `synth_record` and `check_record`](typing/README.md#record-initializers)
check named fields and scalar record requirements. An empty collection or nullary generic constructor requires a
concrete expected type at the context that constrains it; an expected type still
containing `unknown` is insufficient. Empty `Vec`, `Nil`, and dictionary literals
otherwise report `type.inference_ambiguous`; omitted local bindings that remain
unresolved report `type.local_inference_incomplete`.
Record field access gets its result type from the inferred base record type.
[Rule `synth_field`](typing/README.md#record-field-selection) checks this
selection on complete anonymous records; the constructor-arm rules also
check a singleton result on a repeated stable field path.
Wildcard lets use the same annotation rule as named lets but do not add a
binding to the local environment. Record let patterns bind each nested binding
to the corresponding record field type when the right-hand side or annotation
has a known record type. A record let pattern field missing from a known record
type reports `type.field_missing` at the pattern field.
Constructor let patterns bind each nested binding to the corresponding
constructor payload type when the right-hand side or annotation has a known ADT
descriptor type. A constructor pattern that resolves to a different descriptor
reports `type.mismatch` at the constructor pattern. Pattern bindings whose
payload or field type remains `unknown` still report
`type.local_inference_incomplete` unless another diagnostic already explains
the pattern.

`match` infers a scrutinee type before checking arm bodies. Constructor
patterns can constrain an otherwise unknown scrutinee when the visible arm
patterns identify exactly one finite descriptor domain: `Option<T>`,
`Result<T, E>`, `List<T>`, or one source-declared ADT. Payload literal and
nested constructor subpatterns contribute concrete descriptor type arguments
when they determine them. A catch-all arm alone does not infer the scrutinee
type. Ambiguous constructor-pattern domains leave the scrutinee unknown and
report `type.inference_ambiguous` when a concrete scrutinee type is required.
The JSON details identify the match scrutinee slot, candidate domains, and
constructor-pattern domain constraint.

The [binding rules `bind_whole`, `bind_field`, `bind_payload` and `bind_source`](typing/README.md#pattern-bindings) check reads with known pattern origins.
A binding pattern has the scrutinee type. `Some(value)`,
`Option::Some(value)`, `Ok(value)`, `Result::Ok(value)`, `Err(error)`,
`Result::Err(error)`, `Cons(head, tail)`, and `List::Cons(head, tail)`, and
source-declared constructor patterns bind their payload patterns to the
corresponding descriptor argument when the scrutinee type is known.
The [`bind_source`, `bind_source_singleton` and `bind_source_set` rules](typing/README.md#pattern-bindings)
instantiate payloads from the scrutinee and its selected source declaration,
including when the constructor is nested in a record field or another
constructor's payload. A qualifier spelling is not a declaration identity.
Completed match-pattern binding types are retained from the checker for Core
lowering, including nested constructor payloads. Another module's same-spelled
ADT does not change those binding types when declarations are reordered; a
rejected enclosing invocation publishes none of its tentative pattern facts.
A retained pattern declaration can supply the binding environment for
[`synth_local`](typing/README.md#pattern-bindings) even if an unrelated
obligation fails in the same function.
The declaration-order and rejection regressions in
`crates/veln-sema/src/pipeline/core_completion_tests.rs` exercise this boundary.
Source-declared constructor patterns may use bare, type-qualified,
import-alias-qualified, or import-alias-and-type-qualified names when the
constructor is visible. A qualified constructor pattern whose final segment is
lowercase is rejected by the source identifier casing rule and is not an
accepted constructor case. It is not used for constructor payload typing or
ordinary exhaustiveness coverage. A constructor-pattern type mismatch is still
reported when initial-only repair of the final segment resolves a constructor
for a different ADT descriptor. When stable-place refined coverage is
not active, the ordinary exhaustiveness path also computes the constructor
found by changing only the invalid final segment's first ASCII lowercase
letter to uppercase and resolving the resulting path through ordinary
case-sensitive lookup. If that constructor is in the matched ADT descriptor,
the ordinary path suppresses a missing-case diagnostic only for that recovered
case and only when the invalid head is the sole cause of the missing case.
This suppression does not make the invalid arm valid. Constructor spellings
that still differ after that initial-only repair remain missing cases. The
invalid pattern's nested binding patterns and arm expression still receive
checking. For `List<A>`,
`head` binds as `A` and `tail` binds as `List<A>`. A record pattern field binds
nested patterns to the corresponding record field type when the scrutinee type
is known. Unknown or non-record scrutinee types leave nested pattern bindings
unknown. Arm expressions share the expected result type when one is available.

When the scrutinee is an immutable parameter or local binding written either
as its bare name or with one or more redundant parentheses, a valid constructor
arm gives that binding and each transparent alias the constructor's singleton
refinement while
checking the arm expression. The binding's current type can be the base ADT,
one singleton refinement, or a finite refinement union. The refinement retains
the resolved ADT identity and its instantiated generic arguments. The
[`arm_base_constructor`, `arm_singleton_constructor`, and `arm_set_constructor`
comparisons](typing/README.md#local-expression-certificates) use the stable
root and selected constructor, not the read's observed tag.

The same arm-local rule applies when the scrutinee is a record-field path
rooted at an immutable parameter, local binding, or qualified module data
value. Repeated access to the same field sequence receives the constructor
singleton or complete residual type in that arm. A transparent alias of the
root identifies the same path. For a module value, a direct module path, an
explicit import alias, and a compatible transparent local identify the same
package-aware declaration root. Nested matches compose with the enclosing path
refinement, and leaving an arm restores the prior field type. A binding
catch-all denotes that same complete field value. Matching either the
catch-all, one of its transparent aliases, or the original field path refines
every reference to that value for the nested arm. Leaving the nested arm
restores the enclosing residual or singleton fact, and leaving the outer arm
restores the declared field type. The root is identified by its resolved
binding or module declaration, so a shadowing binding, a declaration in another
package, a different root, or a different field sequence does not share the
refinement ([`arm_unchanged_empty`, `arm_unchanged_distinct`](typing/README.md#local-expression-certificates);
[`arm_field_diverges`, `arm_field_descends`](typing/README.md#record-field-selection)). The checked
[`adt-variant-refinement-match-field-path`](../../examples/specification/check/adt-variant-refinement-match-field-path/)
case demonstrates constructor and residual arms, transparent root aliases,
nested refinement, and restoration.

A name introduced by a payload or record subpattern denotes a separate
immutable binding, not a transparent alias of the complete scrutinee.
A later match can refine that new binding without refining the complete
value. The [`arm_unchanged_distinct` comparison](typing/README.md#local-expression-certificates)
distinguishes these roots from a complete binding catch-all.

A singleton or finite-union scrutinee restricts the match domain to its current
variant set. Transparent aliases share the feasible domain of the same
immutable value. A valid widening changes one alias's declared type without
enlarging that shared domain. Matching any group member therefore uses the
shared domain for constructor feasibility, exhaustiveness, and residual
catch-alls, even when the selected member is declared as a wider union or the
base ADT.

Each valid constructor arm removes its variant from the residual set. A binding
catch-all receives the complete residual refinement and becomes a transparent
alias for the complete matched value. The
[`arm_residual_variants` rule](typing/README.md#local-expression-certificates)
checks the difference between the feasible domain and the earlier valid
constructor arms. A non-binding `_` catch-all gives the
existing scrutinee and its transparent aliases that same refinement. Complete
constructor coverage or one catch-all makes the match exhaustive. A nested
`match` observes and can refine the current arm's shared finite domain. Leaving
an inner arm preserves the enclosing refinement. Leaving the outer arm restores
each participating binding's declared or inferred type. The shared feasible
domain remains available only to classify a later `match` on a group member;
it does not narrow that binding's type in ordinary expressions after the arm.

[Hole diagnostics and repair queries](holes.md#hole-diagnostics-and-expected-types)
consume the same arm-local type as ordinary name expressions. The holes
specification owns their visible-binding, candidate, ranking, and `satisfy`
behavior.

```veln
type Boxed<A>
	Filled(A)
	Empty
end

fn use_filled(value: Boxed<Int>::Filled) -> Int
	1
end

fn inspect(value: Boxed<Int>) -> Int
	match value
		Filled(_) => use_filled(value)
		Empty => 0
	end
end
```

The [constructor-arm rules `arm_base_constructor`, `arm_singleton_constructor`
and `arm_set_constructor`](typing/README.md#local-expression-certificates)
relate the declared domain to the pattern's selected tag for a direct read.
The call in the `Filled` arm is accepted because `value` has type
`Boxed<Int>::Filled` in that arm. After the `match`, `value` again has type
`Boxed<Int>`. The checked
[`adt-variant-refinement-match-binding`](../../examples/specification/check/adt-variant-refinement-match-binding/)
also demonstrates a generic base-ADT domain whose catch-alls give every
transparent alias the complete residual after preceding constructor arms. The
same case checks a three-variant refined domain whose binding catch-all,
wildcard catch-all, and original scrutinee binding receive the complete
two-variant residual type. It also checks inferred and annotated transparent
alias chains, a group whose initially unknown members acquire one inferred ADT
type, nested generic arguments whose unknown positions become concrete, direct
widening, and complete-value pattern aliases. Nested matches distinguish the
residual from either singleton narrowing or an alias's wider presentation.

For a stable binding, record-field path, or qualified module immutable-value
reference with a refined domain, arm classification first validates the
constructor name, visibility, owning ADT, substituted generic payload types,
payload arity, nested patterns, and admitted payload bindings. An invalid arm
keeps its intrinsic diagnostic,
consumes no coverage, and produces no derived impossible or redundant
diagnostic. An unresolved constructor path reports `name.unresolved` for the
complete written path at its final segment. A payload pattern incompatible
with the constructor's substituted generic payload type reports the ordinary
`type.mismatch`. A wrong payload arity reports
`type.constructor_pattern_arity` at the complete constructor pattern while
still checking supplied payload patterns and the arm body. An arm rejected by
this validation continues checking its supplied payload patterns and body,
including binding names, unresolved values, and the inherited expected result.
Either failure can leave the match non-exhaustive because the rejected arm
covers no variant. A valid same-ADT constructor outside the original refined
domain reports
`type.match_impossible_variant`. A valid constructor or catch-all with an empty
residual reports `type.match_redundant_arm`. An impossible or redundant arm
does not consume coverage.

Impossible and redundant arms still check payload bindings, their body, and an
expected result inherited from the enclosing expression. A redundant
constructor recovers with its original-domain singleton. An impossible
constructor retains the original scrutinee type. A binding catch-all reached
after complete coverage also uses the original scrutinee type because there is
no empty refinement union. The diagnostic specification defines the stable
classification details and related locations.

Every nested constructor must resolve in its expected payload ADT and have the
expected payload arity. Every nested record field must be unique and present in
its expected record type. Every literal and unit payload pattern must match its
expected payload type. Every payload binding introduced by the pattern must be
admitted to the arm scope. Admission rejects invalid value-name casing,
duplicates of another payload binding, parameter, or visible local, and a
`callsite` binding that would shadow the built-in call-site location. A failure
at the arm head, at either kind of nested pattern, at a literal or unit payload,
or while admitting a payload binding leaves the matched binding at its pre-arm
type while the arm expression is checked. The checked
[`adt-variant-refinement-match-binding`](../../examples/specification/check/adt-variant-refinement-match-binding/)
demonstrates parameter, local, generic, nested-arm, and literal-payload use.

A local binding is a transparent alias when its initializer is only a bare or
redundantly parenthesized immutable parameter, local binding, or qualified
module immutable value. A qualified initializer retains the selected
package-aware declaration identity. This relation is transitive. An initializer
with an incompatible annotation does not establish an alias during diagnostic
recovery. Matching any member refines every member and each qualified spelling
of the selected module declaration, including a binding catch-all for the
complete matched value, for the current arm only.

Qualified, multi-segment references to an available module immutable value are
stable match roots. A direct module path and an explicit import alias select
the same root when name resolution selects the same package-aware declaration.
Matching that root narrows every qualified reference to the declaration for the
current arm, even when a local binding shadows the declaration's leaf name.
Matching a local rooted at that declaration has the same effect. A compatible
wider annotation changes only that local's presentation; matches still use the
declaration's finite feasible domain. Nested matches compose with an enclosing
arm refinement. The original declaration and local types are restored after
the arm. Same-spelled values with different declaration identities remain
independent. An ambiguous, unavailable, inaccessible, or missing path supplies
no stable root. A private module value is available to its exact test companion
under the ordinary companion visibility rule, so that qualified path does
supply the declaration identity and refines like any other available module
value.

A field path rooted in an available module data value is stable when every
step is an ordinary record-field access. The root retains the module value's
package-aware declaration identity, and each field sequence is a distinct
place under that root. A transparent local whose initializer is that module
value preserves the root identity instead of creating an independent record
root. Qualified constructors, function values, calls, separate construction,
equality, contract predicates, Boolean helpers, indexing, operators, and other
computed expressions do not establish a module-value alias or stable root,
even when repeated source text is identical. A computed result can be refined
after it is stored in its own local, but matching that local does not refine
the inputs used to compute it. The checked
[`adt-variant-refinement-match-alias-boundaries`](../../examples/specification/check/adt-variant-refinement-match-alias-boundaries/)
case verifies the available computed-expression, invalid-annotation, and
restoration boundaries. The checked
[`adt-variant-refinement-match-computed-field-boundary`](../../examples/specification/check/adt-variant-refinement-match-computed-field-boundary/)
case verifies that call and record-constructor bases remain outside field-path
refinement (see [`arm_temporary_field`](typing/README.md#record-field-selection)). The qualified module-value
[`human`](../../examples/specification/check/adt-variant-refinement-qualified-module-value-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-qualified-module-value-json/)
cases verify identity sharing, local shadowing, arm restoration, finite-domain
coverage, module-rooted nested field paths, residual arms, bidirectional and
transitive local aliases, widening, nested matches, exact-companion private
access, inaccessible and unavailable path boundaries, and computed-expression
boundaries. The package-identity
[`human`](../../examples/specification/check/adt-variant-refinement-module-field-package-identity-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-module-field-package-identity-json/)
cases verify that equal module, value, and field spellings in different owner
packages remain independent. The checked
[`module-value runtime execution`](../../examples/specification/run/module-value-runtime-execution/)
case verifies that the JVM recovers actual qualified module data through a
match and reads the same declaration through another qualified spelling under
the arm refinement. Veln currently has no indexing expression. Function-value
expressions do not produce ADT values that can exercise alias match refinement
independently.

Without an expected result, refinements of the same ADT identity join by taking
the union of their variant sets when every generic argument is fully resolved
and the corresponding arguments can recursively join under the
same-constructor rules below. The union is independent of arm order and renders
in ADT declaration order. A refinement joined with its base ADT, or a union
containing every declared variant, produces the base ADT. Once the first
refinement starts such a join, later arm results are resolved independently
before they contribute to it. The root-refinement join does not resolve an
ambiguous constructor, complete a missing or nested unknown generic argument,
or supply an expected type to a sibling arm.
An explicit enclosing expected type continues to flow to every arm. A later
result that cannot join reports the ordinary compatibility diagnostic against
the base ADT. A failed compiler-owned contribution with the same root leaves
the finite join unchanged so a later compatible result can continue it. A
result with a different root, or a source-ADT result whose outer shape or exact
argument constraint is incompatible, abandons the finite join. Recovery uses
the base ADT, and a later compatible refinement does not resume it. A
diagnostically failed source-ADT result uses the same recovery after exclusion
from the admitted join. A compatible-shape, same-root source-ADT result whose
recursive bounded join or meet is not yet unique does not abandon the join.
Inference retains that result with the other bounded candidates so a later
contribution can resolve it. If the control-flow aggregate ends without a
unique result, its omitted local or private result is `unknown` and reports the
applicable incomplete-inference diagnostic.
When the first typed arm cannot start an ADT-refinement join, it supplies the
initial result type for the existing compatibility and mismatch rules. When
that type is a concrete base ADT, it supplies context to later arms, including
an otherwise ambiguous generic constructor. The result remains the base ADT.

[Rules `synth_conditional` and `check_conditional`](typing/README.md#conditional-results)
check branch contributions and assignment to a complete contextual type. A
contextual branch may use unequal source arguments when the declaration's
variance allows assignment to the context.
For an omitted private result, the
[`source_conditions` and `source_union` comparison](typing/README.md#private-conditional-results)
checks the inferred union from independently readable branch values.
`if` and `else if` conditions are checked with expected type `Bool`. A
non-`Bool` condition reports `type.mismatch` at the condition expression.
Without a final `else`, every written branch is checked with expected type
`()`, and the complete conditional has type `()`. This applies in discarded
expression positions as well as tail, initializer, and argument positions. A
non-unit branch reports `type.mismatch` at the incompatible expression, with
the omitted-else requirement as related context. An outer expected non-unit
type cannot override this requirement. An explicit but empty `else` remains a
parse error. The [`unit-conditionals`](../../examples/specification/check/unit-conditionals/)
and [`unit-conditionals-human`](../../examples/specification/check/unit-conditionals-human/)
exercise these boundaries.

Every conditional branch checks its direct body in a separate local scope.
Only the final expression receives the branch's expected result type; earlier
expressions are checked without it. A final `let` or `defer` has result type
`()`, regardless of earlier values. Expected constructor and variant-refinement
context flows through the body to that expression. Earlier locals can supply
the tail, but do not escape the branch or enter a later condition. Private
result inference observes the same body-tail and scope rules. A direct body and
an explicit `begin` with the same lines infer the same result type. For example,
if `State` has only `Ready` and `Closed` variants, two branches that bind
`value` to those respective variants and return `[Some(value)]` infer
`Vec<Option<State>::Some>`. The first branch's complete payload type does not
constrain the second branch to `State::Ready`. Context can still complete an
otherwise unknown argument, such as the element type of an empty vec. The
example at `examples/specification/check/direct-conditional-nested-aggregate/`
checks the inferred private result through a typed caller. The
[`source_union`, `inferred_option_some`, and `synth_vector` comparison](typing/README.md#private-conditional-results)
checks this case independently through the branches' local initializers.

With an explicit final `else`, branch body tails share the expected
result type when one is available. Without one, branch results use the same
recursive aggregate join as `match`,
including compiler-owned immutable constructors and checked covariant
source-ADT parameters. An incomplete expected type still supplies its known
parts for branch checking and monotype function-value selection, but does not
establish the complete result type. Both `if` and `match` join accepted branch
results to retain concrete fields absent from that context. For example, a
record containing a monomorphic callback retains the callback's function type
and effects when the record is passed through a branch to a row-polymorphic
call. This also applies when a separate ordinary generic instance transports
the record; it does not store or generalize a scheme in the record.

Typed holes in conditions receive `Bool`. A hole in a branch's final expression
receives `()` when the final `else` is omitted. With an explicit final `else`,
an enclosing expected result type takes precedence. Otherwise the hole can
receive a concrete expectation from the preceding result join as described
below. A hole before the branch's final expression does not inherit that
branch-result expectation; its own expression or annotation context
determines it. See [hole diagnostics](holes.md#hole-diagnostics-and-expected-types).
A branch or match arm that emits a diagnostic does not contribute its result
type to an inferred control-flow join. Later successful results continue from
the last admitted join state, so the inferred result does not retain a nominal
return type from the failed expression.
A root-refinement join does not provide that expectation. A join whose root is
an unrefined compiler-owned immutable type can provide argument-specific
context to a later sibling. An incomplete nested refinement blocks context
only for its affected type argument; complete sibling arguments remain
available independently. Other unrefined named roots provide sibling context
only when their complete joined type is available. The join does not revisit
an earlier branch that lacked that context. The checked control-flow
cases are in
[`adt-variant-refinement-control-flow-result-joins`](../../examples/specification/check/adt-variant-refinement-control-flow-result-joins/)
and its
[`diagnostic companion`](../../examples/specification/check/adt-variant-refinement-control-flow-result-joins-diagnostics/).

After scrutinee type inference and arm expression checking, `match` expressions
over finite domains must be exhaustive. `Bool` scrutinees require coverage for
`true` and `false`; `Option<T>` scrutinees require `Some(_)` and `None`;
`Result<T, E>` scrutinees require `Ok(_)` and `Err(_)`; `List<A>` scrutinees
require `Nil` and `Cons(_)`; source-declared ADT scrutinees require every
declared variant. Variant visibility does not change that finite domain. In an
importing module, private source-declared constructors still require coverage,
so arms for every public constructor are not exhaustive by themselves. Use `_`
or a binding catch-all arm because the private constructors cannot be named
there. `_` and binding patterns are catch-all arms. A
stable binding, record-field path, or qualified module immutable-value
reference whose current type is a singleton or finite refinement union instead
requires only that restricted original domain. A valid out-of-domain
constructor is impossible and does not satisfy or expand the domain. A
non-exhaustive finite-domain match reports
`type.match_non_exhaustive` at the `match` expression. The missing case is the
unqualified coverage label: source-declared ADTs use the constructor leaf name,
with `_` for payload variants. Related notes identify the scrutinee type and
the arms that prove partial coverage.

Coverage classification for one stable-place refined match has linear
instrumented work when the domain size and arm count grow together. This bound
covers complete and incomplete coverage, duplicate and impossible constructor
arms, and a catch-all after complete constructor coverage. For a fixed
singleton domain, widening the base ADT does not increase match-local setup or
retained state. Sequential singleton matches increase setup linearly while
retaining one match state at a time.

An accepted source can declare one refined union of width `N` and nest `D`
direct catch-all matches. Its match-local setup and peak retained or
materialized state grow additively with `N + D`, not multiplicatively with
`N * D`. The unchanged residual reuses the input refinement and does not render
diagnostic text. Deterministic counters cover initialized and peak match-local
collections including the shared-domain cache, shared domain handles,
cumulative residual and refinement materialization, refinements retained while
an arm body is checked, cached dynamically rendered diagnostic text, alias
group and member lookups, retained alias entries, and active group-refinement
frames. Stable-place counters cover record-root and path-key creation and
retention, path-key lookups, discovered field segments, feasible place-state
type-clone nodes, and active refinements and frames.

Increasing alias count, constructor-arm count, nesting depth, or unrelated
local count is checked independently. Unrelated non-ADT locals add no alias-
group work or state. Independently tracked ADT locals add one group and member
of ownership state each, but they do not add repeated lookups or multiply the
work for the matched alias group. Every instrumented match-local owner returns
to zero after analysis.

For a function with `I` import declarations and `P` constructor patterns
written through an explicit alias of the standard `io_provider` module,
opaque-state constructor screening indexes the `I` imports once and performs
one alias lookup per pattern. Its instrumented import work is therefore
additive in `I + P`; it does not rescan every import for every pattern. The
screening still reports each unavailable `State` constructor pattern through
the ordinary name-resolution contract.

Increasing stable field-path depth or repeated access count adds only linear
path discovery and lookup work. Transparent aliases of one record root reuse
that root and its path keys. Distinct active record roots add independent roots
and keys. Nested matches on one stable place add one active refinement and
frame per nesting level. Every stable-place root, key, refinement, and frame is
released after successful or failed analysis.

For a qualified module-value field path of depth `D`, the scaling workload
records `D + 1` feasible place-state type-clone nodes. Doubling the path depth
therefore adds only linear clone-node work. Repeated access to the same path
reuses that feasible state instead of cloning the root type again.

For one qualified module-value root, workloads with 32, 64, and 128 repeated
alias-forming references retain one root and create no field-path keys. Each
initializer performs one lookup to read the arm-local type and one lookup to
retain the declaration identity, in addition to the initial match lookup. Each
adjacent workload therefore has at most twice the preceding lookup work.

Reconciling two equally shaped nested named types that use a different alias
spelling at every named node performs one conflict lookup and at most one
conflict insertion per node. Descending through the type arguments performs
one child-state lookup and retains one presentation-state node per traversed
type node. Increasing the nesting depth therefore adds only linear
presentation work and retained state while the reconciled type uses the
canonical target spelling at every conflicting node.

These counters, rather than elapsed time, define the regression checks;
reported wall-clock timings are observational. Final serialized JSON can still
grow quadratically when a linear number of diagnostics must each expose the
complete refined domain.

### Module immutable value initializers

Every typed module `let` initializer is checked against its written closed
annotation, even when the declaration is unused. The executable
[`check_synth` and record rules](typing/README.md#observing-a-checked-function-body)
compare the self-contained literal and record fragment independently of
publication. The admitted initializer
language contains integer, Float, Boolean, string, and unit literals; negative
integer and Float literals; records whose fields are admitted; visible nullary and payload ADT
constructors whose payloads are admitted; and eligible same-module or imported
module value references. Imported references use the ordinary import exposure,
qualifier, package identity, and visibility rules, including exact-companion
access to a private target. Annotation type lookup uses the package and module
that own the module value. An exact written import path in the annotation takes
precedence over a same-spelled type in the owning module and retains the
imported package identity. Without that exact import selection, a same-spelled
type in another package cannot close the annotation or replace the selected
type or refinement visibility identity.
Parentheses preserve admission. Collection literals, functions, ordinary
calls, effect-operation calls, other operators, field access, control flow,
handlers, and holes are not admitted. An unsupported arithmetic expression
can still produce annotation or operand diagnostics. The initializer's type
check reports `type.remainder_by_zero` for a literal integer zero divisor of
`%`, including a negated zero. This literal check does not require an `Int`
dividend: `2.0 % 0` also reports the dividend's type mismatch. Initializers do
not apply [constant integer divisor admission](#constant-integer-divisor-admission),
so neither `1 / 0` nor `1 % (1 - 1)` adds a zero-divisor diagnostic. Both are
still rejected as unsupported initializers. The check in
`examples/specification/check/module-value-divisor-boundary-json/` shows this
distinction.
An ordinary call whose callee is not a name path is rejected at the complete
call expression. An unresolved named call retains ordinary name-resolution
diagnostics instead of adding an initializer-admission diagnostic.
An empty `{}` follows its contextual type: it is rejected as a collection
literal when a `Dict<K, V>` annotation, record field, constructor payload, or
resolved alias supplies that expectation. Without a dictionary expectation it
remains an admitted empty structural record.

Selected same-module and imported references between package sources form a
dependency graph independent of declaration, source-enumeration, and import
order. Declaration identity includes the owning package and module. An acyclic
forward or imported reference has the target's written annotation. Each cyclic
component is rejected once at a deterministic reference that closes the cycle.
The diagnostic orders its declaration and dependency locations by declaration
identity and source location. An invalid declaration and every declaration
reachable from it through one or more dependency edges, including across
modules, are withheld from later semantic facts; unrelated valid declarations
remain available for checking function bodies. An unrefined read in a body
has the selected value's published annotation and adds no effects
([`synth_module_value`](typing/README.md#published-module-value-reads)).
An admitted initializer reference also uses the selected dependency's
published annotation. The whole initializer must be assignable to its own
written annotation, separately from whether the dependency is available.
A module value initializer resolves imported declarations according to their
final availability. A bare or
uniquely targeted qualified reference can therefore select a valid imported
namesake even when another imported namesake is invalid, independent of source
and import order. Equal exact paths from distinct package origins remain
ambiguous before availability is considered and select no namesake.
It can also select a valid imported value when a same-named imported function
or function alias is withheld by its public-signature visibility failure. A
published function or alias with that name remains a collision. Rechecking an
owner after an imported dependency becomes unavailable does not restore a
module value that collides with a same-module function or alias.
With no valid candidate, the initializer reference remains unresolved. The
checked
[`module-value initializer failure`](../../examples/specification/check/module-value-initializer-unsupported-human/)
and
[`cycle human`](../../examples/specification/check/module-value-initializer-cycle-human/)
cases cover the initializer boundary and the rendered cycle notes, spans, and
order. The checked
[`cycle JSON`](../../examples/specification/check/module-value-initializer-cycle-json/)
case covers the structured related kinds and machine-readable spans. The checked
cross-module cycle
[`human`](../../examples/specification/check/module-value-cross-module-cycle-human/),
[`reordered human`](../../examples/specification/check/module-value-cross-module-cycle-human-reordered/),
[`JSON`](../../examples/specification/check/module-value-cross-module-cycle-json/),
and
[`reordered JSON`](../../examples/specification/check/module-value-cross-module-cycle-json-reordered/)
cases cover imported dependency edges, multi-hop transitive quarantine,
unrelated facts, and invariant cycle locations after source and import
reordering. The checked bare-import cycle
[`human`](../../examples/specification/check/module-value-bare-imported-cycle-human/),
[`reordered human`](../../examples/specification/check/module-value-bare-imported-cycle-human-reordered/),
[`JSON`](../../examples/specification/check/module-value-bare-imported-cycle-json/),
and
[`reordered JSON`](../../examples/specification/check/module-value-bare-imported-cycle-json-reordered/)
cases cover the same invariant diagnostic contract when ordinary import
exposure selects the dependency without a qualifier, including in the presence
of an aliased namesake from another package. The checked
[`admitted initializer JSON`](../../examples/specification/check/module-value-admitted-json/)
case verifies that representative finite-data declarations pass semantic
checking without diagnostics. The checked
[`invalid imported exposure human`](../../examples/specification/check/module-value-invalid-import-exposure-human/)
and
[`invalid imported exposure JSON`](../../examples/specification/check/module-value-invalid-import-exposure-json/)
cases cover bare and qualified initializer references after imported
availability settles, including function publication and owner-recheck
boundaries. The checked
[`imported annotation owner human`](../../examples/specification/check/module-value-imported-annotation-owner-human/)
and
[`imported annotation owner JSON`](../../examples/specification/check/module-value-imported-annotation-owner-json/)
cases cover annotations and constructors selected from a sibling module in the
declaration's package, including recursive and rejected private exposure. The checked
[`exact import owner collision human`](../../examples/specification/check/module-value-exact-import-owner-collision-human/)
and
[`exact import owner collision JSON`](../../examples/specification/check/module-value-exact-import-owner-collision-json/)
cases cover an exact annotation import whose module spelling matches the
declaration owner's module. The checked
[`companion initializer access human`](../../examples/specification/check/module-value-companion-private-access-human/),
[`companion initializer access JSON`](../../examples/specification/check/module-value-companion-private-access-json/),
[`unavailable companion target human`](../../examples/specification/check/module-value-companion-private-unavailable-human/),
[`unavailable companion target JSON`](../../examples/specification/check/module-value-companion-private-unavailable-json/),
[`wrong-target companion human`](../../examples/specification/check/module-value-companion-private-wrong-target-human/),
and
[`wrong-target companion JSON`](../../examples/specification/check/module-value-companion-private-wrong-target-json/)
cases cover the exact-target private-value boundary, including the requirement
that the private target be available before a dependent can be published. The
checked
[`open annotation failure`](../../examples/specification/check/module-value-open-annotation-human/)
case verifies that an undeclared type parameter cannot escape through a module
value annotation.

Bare imported-value exposure uses deterministic construction and lookup checks.
The construction workload varies 32 and 64 exported names independently from
32 and 64 importing modules. Reverse-index entries grow with imports and do not
grow when only the number of exports doubles. Construction materializes no
per-name exposure. The first lookup of one imported name materializes and
caches one exposure; repeating that lookup performs neither operation, and a
different name materializes and caches one more exposure. Distinct-name
workloads compare 64 and 128 imports for both ordinary lookup and initializer
dependency discovery. They count index construction, candidate-target checks,
materialization, cache work, and selection; each applicable count doubles when
the workload doubles. Misses and availability-driven cache replacement are
counted separately.

Availability stabilization has deterministic scaling checks over imported
module-value invalidation chains and fan-out. They count semantic visits,
reverse-dependency entries, dependent-declaration recheck lookups,
retained-history insertions, identity-sized availability-state steps,
stabilization waves, availability updates, and peak pending and retained
identities. Increasing a chain workload from 64 to 128 keeps each checked
count at no more than twice its smaller-workload value plus four operations;
retained-history insertions, stabilization waves, and availability updates use
an allowance of one, and the peak retained-identity count has no fixed
allowance. Each workload also bounds state steps by four times the declaration
count plus four and waves between half the declaration count and the
declaration count plus one. Separate
32 and 64 chain-and-fan-out workloads bound dependency-index entries and
recheck lookups by the number of dependency edges plus one. Doubling the chain
allows at most twice the recheck lookups plus two; doubling only unrelated
declarations allows at most one additional recheck lookup.
These availability/recheck relations propagate semantic invalidation. They are
separate from the initializer dependency-graph edges that reject initializer
cycles.
Same-module cycle storage uses a separate adjacent-size semantic workload. It
compares rings of 256 and 512 declarations after complete analysis, requires
one deterministic cycle diagnostic at each size, and counts every identity
retained by the cyclic-component index and component membership. The retained
count is exactly twice the declaration count, so doubling the ring doubles
retained membership instead of duplicating the complete component per member.
When a failed imported declaration is removed from an ambiguous initializer
lookup, the remaining valid declaration supplies the initializer type. A
dependent module value whose initializer then satisfies its annotation becomes
available to its importers. Duplicate declarations, invalid-cased declarations,
and initializer cycles do not recover through this process. The
checked invalid-import exposure cases cover recovery and retained package
identity in both source and import orders.
If recovery inside a cyclic availability candidate-dependency component causes
a previously failed declaration to fail again, analysis rejects that complete
component as non-convergent. Its declarations remain unavailable and cannot
republish their dependents. This availability component is not an initializer
cycle. A declaration that remains unavailable because of its own intrinsic
failure has not recovered and does not reject otherwise valid declarations in
the component. Declarations outside the rejected component retain their
independently valid facts. The stabilization workload bounds every declaration
recheck, availability-state step, wave, and availability update without a
retry limit or retained global-state history.

A public module value annotation is a public type boundary. Every recursively
named type in generic arguments, function positions, records, and unions must
resolve to a public type. A private named type reports
`type.public_annotation_private`. A private type alias is itself an exposed
private type even when its terminal target is public; the diagnostic identifies
the written alias declaration rather than replacing it with the terminal type.
This rule applies at the top level and inside aggregate annotations. Every
refinement in the same recursive
positions must use a public base and public selected variant; violations report
`type.variant_refinement_private`. The initializer may construct a private
variant when the written annotation exposes only its public base type. The
checked
[`human`](../../examples/specification/check/module-value-public-annotation-visibility-human/)
and
[`JSON`](../../examples/specification/check/module-value-public-annotation-visibility-json/)
cases cover rejected named types and refinements plus the allowed base-only
annotation. The checked private-alias
[`human`](../../examples/specification/check/module-value-private-alias-annotation-human/)
and
[`JSON`](../../examples/specification/check/module-value-private-alias-annotation-json/)
cases cover direct and nested alias exposure.

### Result propagation

The [postfix rules `synth_try` and `try_error`](typing/README.md#postfix-projection) check success and error types.
Postfix `?` unwraps the success type `T` from an operand whose type is
`Result<T, E>`. It uses the existing propagation context rules, including the
prohibition inside a deferred block described above. When the enclosing
function or test returns `Result<_, F>`, `E` must satisfy the existing
propagation error-compatibility rule for `F`, including declared parameter
variance ([`assign_resolved_source`](typing/README.md#source-variance)).
An incompatible error type
reports the ordinary `type.mismatch` diagnostic at the operand.
A primitive literal such as `1` or `false` is not a `Result` and cannot be
propagated ([`try_literal_requires_result`](typing/README.md#postfix-projection)).

The [success selection rules `flow_ok`, `flow_err` and `flow_try`](typing/README.md#result-evidence)
preserve the same selected evidence as binding the success payload in a
constructor pattern. For example, after `let r: Result<Int, String> =
Ok(renamed<Int, Missing>(42))`, the written type determines the shape of `r`
and `r?` has type `Int`. It does not make the refused payload a constraint on
an omitted private parameter in `relay(r?)`. An independent `relay("valid")`
can still determine `String` in either order. A clean `Ok(42)` can supply
`Int`; an error payload never supplies success evidence. Likewise,
if `encode` requires a rejected operand, applying `?` to its result cannot
supply success evidence even when an annotation names the encoded value's type.

For [constant integer divisor diagnostics](#constant-integer-divisor-admission),
`?` can expose an independently established `Int` success type even when
error propagation fails. That type does not admit the failed expression as
a value.

The operator accepts the base `Result<T, E>`, either singleton refinement
`Result<T, E>::Ok` or `Result<T, E>::Err`, and the complete refinement union.
Every form uses the same context and error-compatibility checks. The expression
type is exactly `T`, including when `T` is itself a variant refinement.

At runtime, a success value produces its payload and evaluation continues. An
error value returns through the enclosing function's existing propagation
path. A singleton `Ok` or `Err` type determines that branch statically but does
not change the checks or runtime representation. Source following a statically
known `Err` is still checked normally.

Checked source and diagnostic evidence is in
[`adt-variant-refined-result-propagation`](../../examples/specification/check/adt-variant-refined-result-propagation/),
its
[`human`](../../examples/specification/check/adt-variant-refined-result-propagation-diagnostics-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refined-result-propagation-diagnostics-json/)
diagnostic cases, and the
[`JVM execution case`](../../examples/specification/run/adt-variant-refined-result-propagation/).

## Compatibility and limits

The [model (`assign_refl`, `assign_state_widen`, `assign_option`)](typing/README.md#assignment-rules) checks
reflexivity, singleton widening and `Option` covariance on a limited domain.
The [bounded comparison of `assign_signal_subset`](typing/README.md#bounded-comparison) and fixtures
do not establish equivalence with the compiler.

The type checker retains ordinary function binders as declaration-owned rigid
parameters. Complete explicit type lists instantiate the source-loaded direct
calls described [above](#explicit-generic-direct-calls), including visible
cross-module and dependency-owned declarations. For ordinary-only schemes,
omitted lists use [direct-call inference and local completion](#inferred-generic-direct-calls).
Transparent local aliases of fixed-arity source-loaded declarations with
ordinary type binders retain the scheme under the
[local alias rules](#local-generic-function-scheme-aliases), including an optional
effect-row binder for complete explicit ordinary calls.
[Public aliases and re-exports](#public-generic-function-scheme-aliases) preserve
the same source-loaded ordinary and optional effect-row binders. Artifact-only
cross-package consumption and joint inference with omitted ordinary arguments
remain unsupported.
Complete explicit ordinary lists can infer only the effect row on source-loaded
declaration, transparent local alias, and public alias calls; joint monotype
selection remains unsupported. The
[source-surface specification](source-surface.md#function-declaration-binders)
owns the implemented declaration syntax and its parser limits.

The type checker resolves a structurally valid `A<T>::V` annotation to the
singleton variant type for `V` of the finite ADT `A<T>`. A union of alternatives
for the same ADT identity and generic arguments denotes their finite variant
set. The alternatives are resolved before their base identities are compared,
so qualified and unqualified spellings of the same ADT can form one union.
Duplicate alternatives with the same resolved ADT, canonical generic
arguments, and variant are removed. Alternatives whose generic arguments
differ remain distinct even when they select the same variant. Display follows
ADT declaration order. Canonical generic arguments recursively use resolved
type identities, so an alias argument and its resolved target identify the
same alternative. During recovered union-base comparison, record arguments
match fields by name regardless of written field order, and nested refinement
arguments match variant sets regardless of written alternative order. A
declaration type parameter has an identity in its declaration context and
remains distinct from a same-spelled nominal type. Every named argument keeps
its resolved identity, so a compiler-known type and a source-declared nominal
type with the same leaf spelling remain different union bases.
`Option<T>`, `Result<T, E>`, `List<T>`, and source-defined ADTs use this same
representation. A public type-alias chain whose resolved target is an ADT can
qualify a singleton or union alternative. Alias-qualified and target-qualified
forms use the target ADT identity and generic arguments, so their equal variant
sets are mutually assignable. Each selected variant has the identity of its
target ADT constructor; alias spelling does not create another constructor
identity. Their alternatives share duplicate removal and declaration ordering.
A union containing every declared variant is equivalent to the base ADT.
The [rules `source_union`, `union_partial` and `union_complete`](typing/README.md#source-variant-joins)
check this distinction for inferred results with a resolved local declaration.

An explicit annotation preserves its one unambiguous alias spelling as display
provenance, including the outer alias written through a transitive alias chain.
Target-only annotations and constructor inference use the target ADT's
canonical display name. A join preserves one alias preference when the other
contributions are canonical, but different alias preferences conflict and make
the result use the target name. This reconciliation is independent of
contribution order and still applies when a singleton ADT or a complete
refinement union has collapsed to the base ADT. Presentation does not change
type identity, assignability, variant ordering, or runtime representation. The
checked
[`alias presentation`](../../examples/specification/check/adt-variant-refinement-alias-presentation/)
case covers transitive singleton, union, and generic aliases together with
mutual assignment, inference, finite joins, and complete-domain joins. An
unknown variant, invalid base arity, or union whose alternatives have different
resolved ADT identities or canonical generic arguments is an invalid type
annotation; it does not become an assignable `unknown` contract.
An ASCII-lowercase final segment is also always invalid. If changing only its
initial character to uppercase selects exactly one constructor of an exact or
uniquely casing-recovered base, the checker retains that constructor identity.
It can then report independently provable arity, base eligibility, union-base,
visibility, and assignability failures without adding an unknown-variant
failure caused only by the written casing. A fully recovered refinement nested
in a named generic argument can instantiate that enclosing base for an
independent union-base comparison. The lowercase final still makes the
annotation invalid. If that repair has no unique constructor, the checker
retains only identities selected without the final segment and suppresses
failures that require a constructor. An incomplete nested refinement does not
become a complete generic argument. The same recovery is applied independently
to every written union alternative while preserving canonical ADT identity,
generic arguments, and constructor names. Written union alternative order and
the existing per-alternative check order do not change. The containing
declaration remains unpublished in both cases. The checked
[`human`](../../examples/specification/check/adt-variant-refinement-lowercase-final-recovery-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-lowercase-final-recovery-json/)
cases cover unique and missing recovery, mixed-alternative recovery,
correct-arity generic non-ADT failure, suppression, declaration quarantine,
and retained base and constructor identities. The nested generic argument
[`human`](../../examples/specification/check/adt-variant-refinement-nested-lowercase-recovery-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-nested-lowercase-recovery-json/)
cases cover the retained enclosing comparison. The checked combined-casing
[`human`](../../examples/specification/check/adt-variant-refinement-combined-case-recovery-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-combined-case-recovery-json/)
cases cover simultaneous base and final recovery, declaration quarantine, and
independent visibility failure.
If a structurally valid refinement base resolves uniquely but cannot provide a
finite ADT variant set, the checker rejects the annotation with
`type.variant_refinement_base`. The reason is `not_adt` for a source declaration
without variants or a source-less non-ADT type published by the type-syntax
provider. The reason is `opaque` for a compiler-known type that intentionally
hides its variants. A qualified source type takes precedence over a
same-spelled compiler-known type, so the source declaration determines
eligibility and diagnostic provenance. When the written base is a public type
alias or a finite alias chain, `not_adt` eligibility and declaration provenance
come from the canonical target declaration; the diagnostic still preserves the
outer written alias as `written_type`. A base with invalid generic arity
retains the existing `type.invalid_annotation` failure. For a refinement
anywhere in a public-function parameter or result, or in a public source-ADT
payload, a uniquely resolved direct ADT or transparent type-alias chain and
final constructor also retain an independently provable private-base or
private-variant failure. An invalid annotation in a sibling named-type
argument, function parameter or result, nested type argument, or sibling union
alternative does not suppress that visibility failure. Visibility checking
uses this recovery while traversing named type arguments, function parameters
and results, record fields, and refinement unions.
For these base and argument failures, union comparison and assignability remain
suppressed because they require a valid instantiation. An unresolved base,
with or without type arguments, supplies no identity for final selection,
union comparison, or assignability and uses the ordinary unresolved-name
diagnostic. A declaration type parameter remains a known zero-arity identity,
so applying type arguments to it preserves the identity long enough to report
the ordinary invalid-annotation arity failure. Exact and uniquely
casing-recovered source-backed or source-less type paths use the same arity
rule. A failed refinement does not
suppress an independently provable arity failure in a sibling record field or
other structural type position. The
same eligibility rule applies recursively to parameters, results, locals, ADT
payloads, effect and handler annotations, schema fields, and explicit call type
arguments. A uniquely recovered invalid-cased base retains its identity and is
checked independently; recovery is not attempted when more than one base could
match. A uniquely recovered invalid-cased type nested in a base's generic
arguments likewise does not suppress an independently provable eligibility
failure for that enclosing base. Any such invalid annotation prevents the
containing declaration from being published as usable typed state. For an
ordinary function, effect operation, handler, or ADT constructor, one failed
parameter, result, or payload annotation makes every parameter, result, or
payload type from that declaration unknown to bodies, calls, performs, handles,
and constructor uses. The
declaration identity and independently provable declaration diagnostics remain,
but a valid sibling type cannot produce a derivative mismatch. Schema
eligibility rejects a schema field with the same failure instead of generating
a partially typed helper. A resolved base identity remains available
internally for suppression and later semantic analysis. This checker recovery
alone does not make the invalid refinement selectable. The language service
separately exposes only an eligible workspace base for the invalid-final cases
defined by [editor support](editor-support.md#shared-variant-refinement-navigation).
A source-less base retains the same semantic identity without acquiring a
source target. The checker processes each written type-path
occurrence once during nested recovery. Equal paths at different source spans
remain independent occurrences. The
final uppercase segment of a finite ADT refinement must select one constructor
owned by that ADT. An unknown name, a non-constructor name, or a constructor
owned by another ADT makes the annotation invalid. The checker retains the
base identity for an independent union-base comparison, regardless of the
unknown final's position among the union alternatives, but it does not retain
a constructor identity. The containing declaration is quarantined without
deriving privacy or assignability failures from the missing selection. An
unresolved or incomplete nested argument prevents the enclosing final segment
from being checked as though the base had been instantiated.
The checked
[`human`](../../examples/specification/check/adt-variant-refinement-unknown-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-unknown-json/)
cases verify the rejection and diagnostic projection.

The early quarantine uses the same source-backed declarations as the analyzed
module, including declarations selected from the reusable standard
environment. Private return inference therefore cannot publish a result that
depends on an invalid reusable-base annotation. Recovery visits every generic
argument even when an earlier sibling argument is invalid. It therefore keeps
an independently complete union-base comparison in a later sibling argument,
while the enclosing type remains invalid. Within a refinement union, the
checker retains the earliest independently instantiated base identity and
canonical generic arguments, including from an alternative whose final segment
is unknown, and compares each later independently instantiated base with that
pair. An alternative without a comparable base is skipped. Repeated unknown
finals report separately and preserve the same comparison base. A later
different identity or different canonical arguments report
`type.variant_union_base`; an earlier failed alternative does not suppress that
independent comparison, and its independently provable generic-arity failure
remains. A
mixed-base union is an invalid annotation. It quarantines the complete
function, effect operation, handler, or ADT-constructor signature when it
occurs in one of those declarations. The
[diagnostic specification](diagnostics-json.md#diagnostic-families) defines the
closed details, related declaration or provider context, and downstream
suppression; the checked
[`human`](../../examples/specification/check/adt-variant-refinement-base-diagnostics-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-base-diagnostics-json/)
cases verify those boundaries.
The focused union-base
[`human`](../../examples/specification/check/adt-variant-union-base-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-union-base-json/)
cases verify ADT identity, invariant generic arguments, per-alternative spans,
recursively nested nominal-identity display, declaration-type-parameter and
nominal-type name collisions, compiler-known and source-nominal name
collisions, isolation from unrelated source declaration names, complete base
rendering across different generic arities, and recovery after an invalid
earlier alternative.
The focused
[`reordered JSON`](../../examples/specification/check/adt-variant-union-base-reordered-json/)
case verifies order-independent record fields and nested refinement sets while
preserving written record-field order in conflicting diagnostic details.
The reusable-base and union-overlap
[`human`](../../examples/specification/check/adt-variant-refinement-base-overlap-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-base-overlap-json/)
cases verify source-backed standard provenance, omitted-result recovery, and
written-order comparison around a failed union alternative.
The qualified source-collision
[`human`](../../examples/specification/check/adt-variant-refinement-qualified-source-collision-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-qualified-source-collision-json/)
cases verify source precedence over colliding compiler-known identities. The
nested-recovery
[`human`](../../examples/specification/check/adt-variant-refinement-nested-recovery-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-nested-recovery-json/)
cases verify occurrence-scoped recovery.
The declaration-quarantine
[`human`](../../examples/specification/check/adt-variant-refinement-declaration-quarantine-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-declaration-quarantine-json/)
cases verify the cross-carrier sibling boundary through direct, one-hop alias,
and transitive-alias constructor views. An invalid-cased ordinary function's
recovered function value exposes the same declaration-wide unknown parameters
and result. A function alias copies that quarantined signature after qualified
base resolution, including when resolution uses a reusable base environment.
For `N` independent invalid bases, visibility analysis grows linearly with the
source occurrences it examines. This includes invalid-cased bases, unrelated
diagnostics interleaved around the base failures, and structurally separate
sibling type positions.

A refinement anywhere inside a public function parameter or result annotation,
or inside a payload of a public variant of a public source ADT, can expose only
a public terminal ADT and public selected variants. The traversal enters named
type arguments, function parameters and results, record fields, and refinement
union alternatives. It checks a named public ADT at its declaration and does
not expand that ADT again at every use.
The written base can name the ADT directly or resolve through a finite chain of
local or imported transparent type aliases. At a root annotation, a direct
private ADT fails at the final identifier of the written base type, excluding
any preceding module qualifiers. For example, `main::Secret::One` selects
`Secret`, not `main::Secret`. A direct public base with a private selected
variant fails at the final variant segment. An alias-qualified root failure
instead selects the outermost written alias identifier for both terminal
failure kinds. A record-field failure selects the complete written refinement
or refinement union at that field. Every form retains each source-written
alternative in `written_type`.

Alias traversal terminates without a visibility identity when a cycle or an
ambiguous alias prevents unique resolution. For a resolved chain, diagnostics
identify alias declarations from the outermost alias to the innermost alias,
then the inaccessible terminal declaration and public boundary. Exact test
companion access can use a private target in test code but does not make the
same target publishable through a public function signature. A same-ADT union
reports each distinct inaccessible direct or alias exposure path in written
order and does not repeat an exact path. Separate and nested record fields
remain distinct paths, including when they expose the same terminal variant.
Distinct aliases to the same terminal variant remain distinct paths. Public
refinements remain valid when the terminal base and selected variants are
public. The same private refinements remain valid on private functions.

An alias declaration does not replace or upgrade the terminal declaration's
visibility. An imported or reusable public alias, including an implicit
standard-prelude alias, still exposes a private terminal type or variant when
it is used anywhere in a checked public-function signature or public variant
payload of a public source ADT. The diagnostic retains the terminal identity
and declaration location through each local and imported alias hop.

The visibility check selects the base identity by unique exact lookup or
initial-only casing recovery. The written uppercase final constructor must
resolve exactly to one declaration. When the selected ADT contains multiple declarations with the
exact written variant name, that alternative has no visibility identity. It
does not produce a privacy diagnostic or by itself quarantine the public
function; the duplicate declaration keeps its independent `name.duplicate`
diagnostic. Other union alternatives retain their independent visibility
checks and can still quarantine the function. Casing recovery must select
exactly one base ADT. A recovered base keeps its written spelling in diagnostic
details. Its `name.invalid_case` diagnostic precedes the independently provable
visibility failure. Ambiguous or unresolved base recovery does not manufacture
a visibility identity or a privacy diagnostic. The check treats alternatives
as direct roots only when they occupy the complete annotation. Record-field
traversal identifies its own candidates; paths nested inside other type shapes
do not become direct roots through recovery.
Exact qualified lookup binds the base to the written module or import identity
before it checks arity and uniqueness. An imported `State` therefore remains
the base of `imported::State<Int>::Hidden` when the current module also declares
`State`; a local namesake cannot replace it after an arity mismatch. Initial-only
casing recovery preserves the same qualified source identity. The
[name-resolution contract](name-resolution.md#namespaces-and-use-roles) defines
the matching and fallback rules.

When a privacy diagnostic reports a related type or variant declaration, that
location belongs to the selected ADT descriptor, including its generic arity.
A same-module declaration with the same type and variant names but a different
arity cannot replace that related location.

The visibility check follows transparent aliases with cycle-safe resolution.
An inaccessible refinement reached before a repeated declaration still fails.
The diagnostic path starts with the public parameter, result, or ADT payload
boundary, then records `type_argument`, `function_parameter`,
`function_result`, `record_field`, and `union_alternative` segments in
structural order. Each distinct ordered exposure path produces one diagnostic.
For a refinement nested in a named type argument or function position, the
primary span is the outer written structural type occurrence. Alias, private
declaration, and public boundary notes retain their established order.

An invalid square-bracket type position does not
make a record nested inside the brackets part of the traversal. Its
`type.invalid_annotation` diagnostic precedes an independently provable
visibility failure in a later direct sibling field. A visibility failure leaves
an all-`unknown` signature only as internal same-module recovery state. The
failed function is absent from the callable facts inherited by another module.
A visibility-invalid public ADT retains its unambiguous same-module source
identity but is absent from imported public type facts. Publication quarantine
also follows every resolved named ADT dependency in a public payload. This
includes an ordinary named type, a refinement base, a named type argument, and
a dependency reached through a transparent alias. The closure is independent
of declaration order, terminates on recursive type graphs, and continues until
no additional public ADT depends on a quarantined ADT. A valid neighboring ADT
remains published. A public function whose parameter or result contains a
quarantined ADT is absent from callable facts even when that function writes
only the ordinary base type. The ordinary use does not repeat the causal
privacy diagnostic. A public function alias also checks the terminal signature
when the source function is private. It applies the same refinement traversal
and quarantined-ADT dependency rules in that declaration's module and package.
A refinement exposure reports `type.variant_refinement_private` at the alias
that directly publishes the private declaration. Related notes retain the
original signature occurrence, private declaration, and public alias boundary;
they do not describe the private source function as public. Further re-exports
inherit the publication failure and its causal diagnostic without repeating it.
The private function retains its local signature. An alias cannot republish a
failed public function or an unpublishable private signature directly or through
another module. Qualified lookup and unqualified import-candidate lookup both
exclude the failed function and every alias derived from it. This environment lookup is
the compiler's semantic publication boundary. The
[package-documentation catalog](package-documentation.md#published-boundary)
applies its separate package-atomic semantic-visibility gate to exported
signatures. The failure also prevents creation of the checked declaration
collection in core and prevents IR output. The checked
[`human`](../../examples/specification/check/adt-variant-refinement-public-visibility-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-public-visibility-json/)
cases verify source order, primary spans, related declarations and public
boundaries, and structured details. The focused semantic tests in
`crates/veln-sema/src/tests/variant_refinement_annotations_and_private_results/public_visibility.rs`
verify duplicate exact names, declaration-order independence, and continued
checking of another union alternative. The record-field
[`human`](../../examples/specification/check/adt-variant-refinement-record-visibility-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-record-visibility-json/)
cases verify nested and separate field paths, union order, and alias context.
The structural visibility
[`human`](../../examples/specification/check/adt-variant-refinement-structural-visibility-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-structural-visibility-json/)
cases verify named arguments, function positions, public ADT payloads, union
paths, outer structural spans, and deterministic related context.
The focused
[`invalid-arity overlap`](../../examples/specification/check/adt-variant-refinement-structural-visibility-invalid-arity-overlap/)
case verifies that invalid named-type arity in either order does not hide a
private refinement in a sibling function or named-argument position.
The focused
[`invalid-arity root union`](../../examples/specification/check/adt-variant-refinement-invalid-arity-root-union-json/)
case verifies that recovery retains the written union-alternative indices and
reports each private refinement before the declaration is quarantined.
The publication-closure
[`human`](../../examples/specification/check/adt-variant-refinement-publication-closure-human/)
case verifies one causal privacy diagnostic and failed command output across
ordinary named payload, alias, function-parameter, and function-result
dependencies. The focused semantic tests in
`crates/veln-sema/src/tests/variant_refinement_annotations_and_private_results/public_visibility.rs`
and its `publication_and_recovery.rs` support verify their unpublished
environment identities.
The alias-qualified
[`human`](../../examples/specification/check/adt-variant-refinement-alias-visibility-human/)
and
[`JSON`](../../examples/specification/check/adt-variant-refinement-alias-visibility-json/)
cases verify outer alias spans, source-written details, and ordered alias,
terminal, and boundary notes for parameter and result roots.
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
cases verify that lookup-oriented bounded path displays do not shorten the
written alternative used for presentation or identity.
Visibility diagnostics retain the private declaration span when the ADT comes
from a reusable or dependency environment. Direct visibility analysis grows
linearly with the relevant source occurrences for wide refinement unions, many
public declarations, parse-clean recovered bases, and qualified imports. This
bound includes casing recovery, same-named imported ADTs, and unrelated
declarations. Publication quarantine over a chain of dependent public ADTs also
grows linearly with the declarations and payload-refinement dependencies it
examines.

For `N` valid imports and `N` qualified public function aliases, checked
lowering performs import selection work that grows linearly with `N`. The
deterministic scaling check compares `N = 64` and `N = 128`. Its work metric
aggregates imports and candidate bindings processed or retained, alias target
requests, and candidate-selection steps. For workload size `N`, call this
total `W(N)`. The check requires `W(128) <= 2 * W(64) + 16`. The fixed
allowance covers size-independent setup. The check counts semantic work
instead of elapsed time, so runner timing noise does not affect the bound or
prescribe a selection data structure.

For one direct refinement whose qualified base requires initial-only casing
recovery, increasing the qualifier depth adds linear path-normalization and
comparison work. The deterministic scaling check compares depths 64, 128, and
256 and requires each incremental qualified-path byte-work measurement to
double in publication quarantine, diagnostic collection, and checked lowering.
The measurement counts inspected path bytes instead of elapsed time, so runner
timing noise does not affect the bound.

For one refinement nested through named type arguments in a public function
parameter, increasing the nesting depth adds linear structural-visibility work
when the candidate count stays fixed. This applies both to an accepted public
variant and to one rejected private variant. The deterministic scaling check
compares depths 64, 128, and 256 and bounds the combined traversal counters at
twice the preceding measurement plus a fixed allowance. A refinement-free
annotation does not enter the structural-visibility walk, and a private
function does not perform public-signature visibility traversal. The maximum
supported refinement nesting depth completes the same analysis. The check uses
work counters rather than elapsed time, so runner timing noise does not affect
the bound.

Wide record annotations on public function parameters and results check each
refinement occurrence in their record fields. Each private occurrence rejects
publication, and analysis work grows linearly with the written occurrences.
For a depth-`D` named wrapper around a width-`M` record, traversal and outer
structural-span selection grow with `D + M`. A rejected private refinement in
each field must still materialize `M` complete depth-`D` diagnostic paths, so
that required diagnostic output can grow with `D * M`; the span-selection walk
does not add another depth-by-width scan. Deterministic work counters separate
these two costs from wall-clock timing.
The checked
[`generic alias boundaries`](../../examples/specification/check/adt-variant-refinement-generic-alias-boundaries/)
case also verifies that imported alias-qualified constructor context supplies
generic payload arguments and that target-qualified and differently
alias-qualified patterns preserve those payload binding types.

A resolved constructor expression has its singleton variant type. The
[`synth_source_constructor` and `check_source_constructor` certificates](typing/README.md#inferred-payload-constructors)
use a nongeneric declaration even when there is no result expectation. This
also applies to selected nongeneric compiler-provided constructors with
closed payload declarations. The expected base ADT can supply generic arguments to the constructor, and its refinements
supply those same base arguments. The expected variant does not replace the
selected constructor or waive assignment to the expectation. The singleton
can widen directly to its base without a runtime conversion. An unannotated local
binding retains the singleton, including while a later expected type fills an
unknown generic argument. The later constraint does not replace the
constructor's variant identity. Core lowering erases the refinement to the
base ADT, so constructor tags, payloads, and runtime representation are
unchanged.

An unannotated record literal retains the inferred type of each field
initializer. A constructor initializer therefore gives its field the
constructor singleton type. Field access exposes that retained type, including
when the field is passed to a parameter that requires the same singleton. An
omitted private helper result inferred from such a record retains the same
field type.

An expected record type supplies the expected type of each matching field
during construction. A constructor singleton can widen at that direct field
boundary, so `{state: Ready}` can construct an expected `{state: State}`.
Without that expected record type, the inferred value is
`{state: State::Ready}`. A later assignment of that value to
`{state: State}` is accepted by record depth covariance.

Unannotated collection elements, dictionary keys and values, and inferred
generic ADT payload positions retain constructor refinements. Several values
contributing to one position use the same declaration-ordered join rule as
collection inference. Constructor payload patterns and collection helpers
observe the retained type argument after substitution. Retaining a tag does
not make the original binding mutable or prevent a later call from selecting
a wider instance. For example, after `let xs = [Some(1)]`,
`vec_push(xs, None)` can select `Option<Int>` for the new vector without
changing `xs`. Likewise, `dict_insert` can add `None` to a new dictionary
when the original dictionary has only `Some` values. A construction context
projected from an unannotated aggregate may guide a nested payload without
fixing its type argument. For example, with `Wrap(Option<State>)` and
`Ready` a variant of `State`, an unannotated `Wrap(Some(Ready(1)))` can give
`Some` a construction hint of `Option<State>` while retaining `State::Ready`
as its type argument. A fixed `Option<State>` result annotation on
`Some(Ready(1))` instead supplies the `State` argument. The
[`projected_option_some` rule](typing/README.md#inferred-payload-constructors)
checks the projected case for admitted compatible payloads.
Private omitted-result inference applies these rules too, so its inferred signature agrees with
ordinary body inference. The [private constructor comparison with
`repeated_source_payloads` and `nested_source_vector_payloads`](typing/README.md#private-constructor-results)
checks this correspondence when a single parameter receives contributions
from whole payloads or from one whole payload and a vector element. If an element, entry, or payload expression fails to
type-check, its recovered type does not contribute to the aggregate join. The
failed expression leaves the previously accumulated join unchanged for later
successful contributions and for an inferred private result. This exclusion
also applies when a call argument or constructor payload fails but recovery can
still identify the call or constructor's refined result type.
It also applies when an `if` or `match` has an incompatible branch or arm: the
control-flow expression's recovery type does not contribute to an enclosing
aggregate or omitted private result.

When contributions have the same resolved source-ADT constructor and arity,
context-free inference reads that declaration's checked classifications in
parameter order. A covariant argument recursively uses the bounded join. A
contravariant argument uses the bounded meet. Invariant and irrelevant
arguments must match exactly without context. Missing, invalid, inaccessible,
or ambiguous classification metadata also requires exact arguments. Local and
imported declarations use the same rule because lookup uses resolved nominal
identity rather than displayed spelling.

### Bounded joins and meets

The [bound rules `join_finite`, `join_option`, `meet_left` and `meet_right`](typing/README.md#bounded-comparison) check finite
variant union, recursive option joins and contributed meets on a fixed domain.

Bounded inference retains every successfully typed, structurally admissible
contribution. For a same-constructor source ADT, invariant and irrelevant
arguments must match exactly before the contribution is admitted. An
exact-argument mismatch reports `type.mismatch` at that contribution and leaves
the retained bounds and presentation state unchanged. Records with different
field sets remain eligible for width fallback, but every field path shared by
the records must satisfy this exact-argument admission rule. When the same-constructor,
identical-field, and structural-function rules do not produce a join, the
contributed-candidate fallback selects the unique contributed type that accepts
every contribution and is assignable to every other valid candidate. A bounded
meet applies the dual candidate rule: the selected contributed type is accepted
by every contribution and accepts every other valid candidate. The variant
union describes the cases that any incoming value can have within one
resolved declaration. This rule does not make bound selection a general
construction of least upper or greatest lower bounds. In particular, a meet
does not synthesize an intersected variant type, and record-width fallback
does not synthesize a record with only common fields. An explicit context
can supply a compatible type that inference would not synthesize. Resolved
identity, rather than alias spelling, determines candidate equality.
Successfully admitted exact arguments and bounded candidates reconcile alias
preferences across all retained contributions, including while a sibling bound
remains unresolved. The contributed-candidate fallback also reconciles shared
parts of every admitted contribution, not only contributions whose complete
shape remains a candidate for the result. A record-width contribution that
cannot itself become the selected shape can therefore supply an alias
preference for a shared field. Conflicting preferences use the canonical
presentation, and contribution order does not change that presentation. A
rejected or diagnostically failed contribution does not change the retained
contributions or presentation state.

The [rules `contributed_upper`, `contribution_first` and `contribution_later`](typing/README.md#private-vector-contributed-bounds)
check a contributed upper bound on independently typed vector elements.

The [pure function rule `join_function`](typing/README.md#pure-functions)
checks input meets and result joins with empty effect rows.

Structural functions join only when their fixed parameter counts and variadic
presence match. Every fixed and variadic input uses the bounded meet. The
result uses the bounded join. When every effect list is concrete, the lists form
a sorted set union. If any effect list contains a row tail, every contribution
must have the same complete effect list. The join preserves that list and does
not synthesize a row-bearing effect set from differing contributions. Every
recursive component must resolve. If a component has no unique result, inference
does not construct a function with an `unknown` component. Compatible explicit
context can select a result when a source-expressible bounded result exists.
When no compatible written type exists, as for a meet of disjoint singleton
refinements, an explicit annotation receives the ordinary incompatibility
diagnostic. An omitted local or private result that remains unresolved
reports its existing incomplete-inference diagnostic with `unknown` as the
inferred type. A contribution whose function shape is incompatible instead
reports `type.mismatch` at that contribution and does not change the retained
join. Records with different field sets and other positive
contributions use the contributed-candidate rule after the same-constructor and
identical-field rules. Record-width function inputs therefore select the wider
contributed record, while record-width function results select the narrower
contributed record. The checked
[`bounded function inference`](../../examples/specification/check/bounded-function-inference/)
case covers refinement inputs, effect union, explicit-context compatibility,
delayed candidate selection, and canonical alias presentation when candidate
and non-candidate record shapes contribute conflicting aliases. Semantic
regression coverage independently checks context-free inferred signatures and
every contribution order. The
[`diagnostic companion`](../../examples/specification/check/bounded-function-inference-diagnostics/)
checks unresolved local and private results plus incompatible explicit context.

The contributed-candidate fallback performs at most quadratic assignment
comparisons in the number of retained contributions. The deterministic
workload contributes 8, 16, and 32 records with one common field and one
distinct field, both with and without a final contributed record that resolves
the join. For `N` contributions, the comparison count must not exceed `N * N`;
after doubling the input, it must not exceed four times the preceding count
plus the larger input size.

A companion structural-function workload contributes functions whose input
records have widths from 1 through `N`, so its generated source types contain
`S(N) = N * (N + 1) / 2` record fields and have maximum width `N`. Its work
metric includes candidate admission and selection, normalized-key nodes,
record-index construction, successful and failed field lookups, presentation
reconciliation, and selected-result materialization. The workload compares
`N = 8`, `N = 16`, and `N = 32`. It requires total work to remain linear in
`S(N)`. After doubling `N`, work must not exceed four times the preceding work
plus a linear allowance in the larger width. This excludes repeated cubic or
quartic traversal in the maximum width while permitting work proportional to
the quadratic source-type input. Elapsed time is observational and is not an
acceptance threshold.

Repeated normalized function results do not cause a nested result solve after
each admission. The deterministic 16, 32, and 64 contribution workload compares
outer functions with an `Int` result against outer functions with the same
structural-function result. Its work metric counts every candidate iteration
and every normalized-key type node, including keys built for cache hits. The
nested workload adds only the constant work of its initial result solve beyond
the non-nested control; repeated admissions add no nested candidate solve.
After doubling the input, candidate iterations can grow by at most four times
plus the larger input size, and normalized-key work can grow by at most twice
plus a constant allowance. The workload also checks the resolved identity,
presentation, and linear retained-state bound. Elapsed time remains
observational.

Distinct structural-function results have a separate deterministic workload.
It contributes functions with one `Int` input and descending-width record
results, including a rejected incompatible result and alternating aliases of
one resolved field identity. At width `N`, the admitted generated result types
contain `S(N) = N * (N + 1) / 2 + 3 * N + 5` field occurrences. The work
metric counts candidate iterations, normalized-key nodes, candidate ordering,
result materialization, record-field matching, and presentation reconciliation.
For `N = 16`, `N = 32`, and `N = 64`, total work must not exceed `200 * S(N)`,
temporary relation state must not exceed 8 entries or 1024 key bytes, and the
rejected result must leave the resolved result and retained state unchanged.
After doubling `N`, candidate iterations must not exceed four times the
preceding count plus `N`, total work must not exceed seven times the preceding
count plus `64 * N`, and retained state must not exceed four times the
preceding count plus `8 * N`. The final result identity and presentation are
also checked. Elapsed time remains observational.

The retained fallback state grows at most linearly in the number and owned size
of admitted contributions. The deterministic 8, 16, and 32 contribution
workload counts retained candidate slots and all owned type and text material.
After doubling the input, the count must not exceed twice the preceding count
plus a constant allowance. Candidate comparison also handles deeply nested
records, named arguments, and functions without using the host call stack.

Recursive bounded function inference uses explicit linear work frames. The
deterministic workload joins two functions whose result contains a function
below 512, 1024, and 2048 covariant source-ADT wrappers. At depth `D`, the
join visits exactly `D + 4` bounded frames. Each doubled depth permits at most
twice the preceding frame count plus one. Elapsed time is observational and is
not an acceptance threshold.

Direct function-return chains also use linear work and retained state. The
companion deterministic workload joins two zero-parameter function chains at
depths 512, 1024, and 2048. Their leaf functions differ only by the `stdio`
effect, and the resolved leaf must contain that effect. The workload counts
type-clone nodes, bounded frames, and retained state while checking that setup,
materialization, and destruction complete on a 128 KiB worker stack. After
doubling the depth, clone nodes must not exceed twice the preceding count plus
16, bounded frames must not exceed twice the preceding count plus 4, and
retained state must not exceed twice the preceding count plus 32. Elapsed time
is not an acceptance threshold.

Same-constructor contributions to compiler-owned immutable `Option<T>`,
`Result<T, E>`, `List<T>`, `Vec<T>`, and `Dict<K, V>` recursively join every
argument. `Result` joins its value and error arguments independently, and
`Dict` joins its key and value arguments independently. The rule applies to
collection elements, repeated generic constructor payloads, and unannotated
`if` or `match` results. Each recursive join can include another compiler-owned
constructor or a source-ADT variant refinement. A concrete expected type still
checks each contribution by ordinary assignment compatibility.

Later successful contributions can complete still-unknown slots in an earlier
admitted expression. Later context does not re-resolve an earlier expression
that emitted a diagnostic. Independently known covariant arguments remain
available while sibling arguments are pending. An independently inferred payload
does not erase an argument required by another payload. For example,
`Cons(1, Cons(2, Nil))` retains the integer argument while the nested `Nil`
receives `List<Int>` context. Repeated direct constructor payloads and
dictionary members that have complete types are inferred without using the
partial join as their expected type. A complete local reference follows the
same rule. These contributions can therefore widen the join instead of being
forced to equal its current refinement. When the join root is an unrefined
compiler-owned immutable type, the accumulated type can provide
argument-specific context to a later context-dependent expression.
This includes a nullary generic constructor or a payload-carrying constructor
whose payloads do not determine every generic argument, such as
`Ok(1)` without an independently known error type. Independently inferred
generic arguments keep their own presentation; the admitted context fills only
the arguments that remain unknown. An incomplete nested refinement domain blocks
context only for its affected argument. Complete sibling arguments are inferred
or completed independently. Dictionary keys and values maintain separate joins.
A partial dictionary contribution can therefore retain a known key while its
value is pending, or a known value while its key is pending. A later
contribution can complete the pending argument without rechecking the earlier
expression. The same argument-level progress applies when a partial `Result`
precedes the contribution that supplies its other argument.
For `Paired([Closed], [])` under an admitted `Pair<Vec<State::Ready>>`, the
complete `[Closed]` payload widens the argument independently. The empty
sibling then receives `Vec<State::Closed>` context from that payload. An outer
aggregate can join the resulting pair with the admitted pair in either order.
For repeated direct constructor payloads, a partial type admitted without a
diagnostic can still have an `unknown` argument made
concrete by a later contribution under the ordinary inference rule above. An
omitted local reference receives this admitted context only when its type still
has an `unknown` part. The context fills those parts without replacing its
known arguments. Thus `let xs = []` followed by `[[1], xs]` fixes `xs` as
`Vec<Int>` and infers `Vec<Vec<Int>>`; the same rule applies in dictionary
members, control-flow results, and repeated constructor payloads. The
[`check_delayed_empty_vector` certificate](typing/README.md#vector-elements)
compares the two-contribution cases with independently typed scalar vectors.
An omitted
`{}` local receives admitted context only when that context is a complete
`Dict<K, V>`; otherwise the initializer remains an empty record. If
the original check instead reports an ambiguity or a mismatch, later facts do
not cause that expression to be checked again. The failed expression leaves the
accumulated join unchanged under the transactional rule below. An independently
available concrete expected type still checks the contribution by ordinary
assignment compatibility.

Presentation reconciliation applies at each joined compiler-owned constructor.
One alias preference and canonical spelling retain that alias. Different alias
preferences for the same compiler-owned identity make the inferred node use
the canonical `Option`, `Result`, `List`, `Vec`, or `Dict` spelling. The result
is independent of contribution order, and the presentation choice does not
change the joined arguments or resolved identity. The checked
[`compiler-owned alias presentation`](../../examples/specification/check/compiler-owned-covariant-alias-presentation/)
case covers the conflicting-alias result in both contribution orders.

Constructor payload inference collects a constraint from every direct or
nested occurrence of a type parameter. Constraint traversal starts positive at
each constructor payload template. A record field and a function result
preserve the current polarity. A fixed or variadic function input reverses it.
An argument of a resolved named constructor composes it with that constructor
parameter's checked classification. Missing or unusable classification
metadata makes the nested argument invariant. These are the same composition
rules used by [source ADT parameter classifications](#source-adt-parameter-classifications).
The supporting
[constructor constraint polarity decision](../reference/source-decisions/records/result-constructor-constraint-polarity.md)
records why function polarity is adopted without importing another language's
complete type relation.

| Effective occurrence | Inference constraint |
| --- | --- |
| Positive | A lower bound selected by the bounded join. |
| Negative | An upper bound selected by the bounded meet. |
| Invariant | An equality constraint on one complete type. |
| Irrelevant | No constraint. |

An equality constraint fixes the argument. Every lower bound must be assignable
to that argument, and the argument must be assignable to every upper bound.
Without equality, one or more lower bounds select their bounded join; that
result must satisfy every upper bound. Upper bounds alone select their bounded
meet. Constraint selection considers the complete set of accepted bounds. A
prefix whose structural bounds have no bounded result remains unresolved; a
later bound can make the complete set resolvable. The selected result must then
satisfy every accumulated bound. This transition and its result are independent
of payload order. If there is no effective concrete constraint, or the complete
set has no required join or meet, the constructor keeps its existing
explicit-context requirement and reports the existing ambiguity without
context. It does not synthesize a union, intersection, bottom type, or `unknown`
argument. An explicit expected constructor type can supply an argument that
irrelevant occurrences or unavailable bounds do not infer. Before using that
argument, inference checks it against every retained lower, upper, and equality
constraint. An incompatible payload reports its focused mismatch and leaves the
previously admitted aggregate state unchanged.

All occurrences contributed by one payload are accepted or rejected together.
If one occurrence conflicts, no occurrence from that payload constrains the
constructor type arguments. A later valid payload therefore continues from the
last successfully inferred type instead of from a partial result of the failed
payload. This rule also applies when one payload contributes several lower,
upper, or equality constraints through nested types.
Constraint collection also validates the complete concrete payload shape. A
different outer named constructor, a missing required record field, or an
incompatible function shape rejects the payload even when another nested
occurrence could contribute a constraint. That rejection leaves the retained
constraints and constructor result unchanged, so later valid payloads continue
from the last accepted result.

Successful direct and nested contributions reconcile alias
presentation for the inferred type argument. Different alias preferences make
the target ADT's canonical name permanent for that inference, even when a later
contribution repeats one alias. The result is independent of payload order and
applies recursively through record and function positions. A rejected payload
transaction does not contribute alias provenance, so it cannot create or clear
a presentation conflict. The checked
[`invariant alias presentation diagnostic`](../../examples/specification/check/adt-variant-refinement-invariant-alias-presentation-diagnostics-human/)
case covers the canonical result for both contribution orders.

The checked
[`constructor generic constraint inference`](../../examples/specification/check/constructor-generic-constraint-inference/)
and
[`constructor generic constraint diagnostics`](../../examples/specification/check/constructor-generic-constraint-inference-diagnostics/)
cases exercise ordinary constructor checking, inferred private signatures,
context requirements, unavailable bounds, and rejected payloads through the
public `check --json` command.

A same-constructor covariant join is transactional across all arguments. If a
later nested argument cannot join, the join validates the complete contribution
before changing any admitted argument, refinement set, alias presentation, or
still-unknown argument of an omitted local, including through a direct local
alias. The aggregate surface then applies its recovery rule. Collections,
dictionaries, and repeated constructor payloads retain the last admitted state,
so a later valid contribution can continue the join. An unannotated `if` or
`match` retains that state after a failed same-root compiler-owned contribution.
A structurally inadmissible or diagnostically failed source-ADT contribution
abandons its finite control-flow join as described above. A compatible-shape,
same-root source-ADT contribution with a recursively unresolved bounded result
remains admitted and can be completed by a later candidate. Permuting
successful contributions produces the same resolved type and presentation.
Atomic validation applies to compiler-owned constructors and source-ADT
parameters; continuation after an inadmissible contribution applies only when
the aggregate surface retains the join.

Projecting an admitted aggregate context through nested compiler-owned
constructors has bounded linear total work and retained state. The deterministic
workload nests `Result<Int, String>` inside `D` `Option` arguments, then joins
an independently typed value with `D` nested `Some` calls around `Ok(1)`. It
measures both ordinary body inference and omitted private-result inference at
depths 32, 64, and 128. The counter includes input type scans, expression and
payload-parameter edges, cloned type nodes, and materialized type nodes,
including inference-template materialization. It also records maximum retained
projection state. For adjacent measurements `W(D)` and `W(2D)`, the check
requires total work to remain within a constant allowance of `2 * W(D)` and
retained state to grow at most linearly. A separate 16, 32, and 64 parameter
workload places every distinct parameter in one constructor payload and applies
the same adjacent-size rule. Another workload places `T` below 16, 32, and 64
nested `Option` arguments in a source-ADT payload, then projects the concrete
`Int` argument through that payload in both inference pipelines. Its total work
and retained type nodes obey the same adjacent-size linear bound. Elapsed time
is observational and is not an acceptance threshold.

A repeated-parameter workload measures 32, 64, and 128 successful constraints
on one constructor parameter in both inference pipelines. It measures direct
lower bounds, upper-only occurrences through repeated `fn(T) -> ()` payloads,
equality occurrences through repeated uses of an invariant named constructor,
and mixed lower-and-upper occurrences through repeated `fn(T) -> T` payloads.
Separate workloads measure 16, 32, and 64 pairwise-incomparable nominal lower
bounds and upper bounds whose required join or meet remains unavailable. The
work metric includes retained-type clones, constraint comparisons, join and
meet updates, bound validation, and presentation reconciliation. In both the
resolvable and unavailable workloads, each doubled size may use at most twice
the preceding work plus a fixed allowance of 128. Elapsed time is observational
and is not an acceptance threshold. Releasing 4,096 retained unavailable lower
or upper constraints must complete on a 256 KiB analysis-thread stack and must
preserve the context-free ambiguity diagnostic.

A structural-transition workload alternates two function lower bounds whose
pair has no bounded result, then adds a function bound that makes the complete
set resolvable. It measures 8, 16, and 32 repetitions in ordinary body
inference and omitted private-result inference. The work metric also includes
bounded-candidate ordering, relation-key construction, result materialization,
relation-cache retained state, and record-field matching. The record-field
metric counts each actual field admitted to the match index and each template
field lookup. It must increase at every measured width, and each doubled width
may use at most twice the preceding field work plus 8. Total work at each
doubled width may use at most twice the preceding total plus 256. The result
must be the same resolved function type in both inference pipelines. Elapsed
time is observational and is not an acceptance threshold.

A repeated structural-bound workload retains an upper constraint, then starts
its lower-bound stream with function results `Other` and `State::Ready`. It
alternates `State::Closed` and `State::Ready` results after that prefix. Each
new adjacent pair has a bounded result, but the retained `Other` result keeps
the complete lower-bound set unresolved. The workload measures 16, 32, and 64
repetitions in ordinary body inference and omitted private-result inference.
Each doubled size may use at most twice the preceding deterministic work plus
256. This rejects repeated full-prefix retries while leaving the existing
ambiguity outcome unchanged. Elapsed time is observational and is not an
acceptance threshold.

Complementary workloads project repeated list and dictionary members through
wide record and function contexts. Wrapped workloads put each structural
context behind one direct source-ADT payload and repeat `Boxed({})` or
`Boxed(None)`. Outer-sibling workloads instead place one wide admitted value
before separate `Boxed({})` or `Boxed(None)` contributions to exercise every
aggregate projection call. Each workload compares 4, 8, and 16 members or
siblings at a fixed context width, context widths 4, 8, and 16 at a fixed count,
and both axes growing together. Input-scan accounting classifies shared named
argument storage once, matching production reuse instead of traversing the
same context for every sibling. The retained-state metric also counts that
shared storage once. In both inference pipelines, each adjacent size may at
most double each prior metric, with allowances of 128 for total work and 16
each for retained state and structural merge probes. The wrapped cases also
require repeated results to reuse their shared context. A direct structural-
merge workload compares record and function widths 16, 32, and 64; its first
measurement performs at least 16 probes, and each adjacent measurement permits
at most twice the prior probe count plus 2. These checks bound projection
growth by the sum of contribution count and context width instead of their
product. Elapsed time is observational and is not an acceptance threshold.

For a source ADT nested through `D` covariant source-ADT arguments, the join
retains `D + 1` state nodes. Accepting another equally shaped contribution
visits `D + 1` nodes, retains `D + 1` join nodes, and visits `D + 1`
presentation nodes without cloning or materializing the joined type. Reading
the result materializes `D + 1` nodes without cloning them. The deterministic
scaling check compares depths 512, 1024, and 2048 for both equal and differing
leaf refinements. Each doubled depth permits at most twice the preceding count
plus one. A rejected contribution at depth 256 visits the same linear path,
performs no presentation or materialization work, and leaves the previously
materialized result unchanged. Elapsed time is observational and is not an
acceptance threshold.

When an invariant source-ADT argument contains a record with `N` fields, an
equal record argument matches by field name independently of field order. The
comparison performs one tracked index insertion and one tracked lookup per
field. The deterministic scaling check compares reversed field orders at
widths 64, 128, and 256 and requires exactly `2 * N` tracked operations. A
field-type conflict or a missing field rejects the argument instead of
accepting a partial record match. Elapsed time is observational and is not an
acceptance threshold.

When a concrete payload has the form `Box<A>`, a matching refined carrier such
as `Box<State::Ready>::Boxed` can supply `State::Ready` for `A`. This direct
carrier inference allows `Carried(Boxed(Ready))` to infer
`Carrier<State::Ready>::Carried`. It does not make named type arguments
covariant merely from their spelling. When `Box` is a source ADT whose checked
payload parameter is covariant, context-free inference can recursively join
`Box<State::Ready>` and `Box<State::Closed>`. A later assignment of
`Box<State::Ready>` to `Box<State>` uses the same checked classification.

An explicit aggregate component type supplies context while the aggregate is
constructed. A constructor singleton can widen directly at that component
boundary, so `[Ready]` can construct an explicitly expected `Vec<State>` and
`{State::Ready: 1}` can construct an explicitly expected `Dict<State, Int>`.
The same rule lets `Boxed(Ready)` construct an explicitly expected
`Box<State>`. Without that context, the values retain `Vec<State::Ready>`,
`Dict<State::Ready, Int>`, and `Box<State::Ready>::Boxed`. A later assignment
widens the inferred vector to `Vec<State>` and the inferred dictionary to
`Dict<State, Int>` because those compiler-owned immutable constructors are
covariant. A source ADT assignment applies that declaration's checked parameter
classification. A direct payload such as `Box<A>` makes `A` covariant, so the
corresponding inferred `Box<State::Ready>` also widens to `Box<State>`. A
parameter used in both input and output positions is invariant and rejects the
same widening. Context-free aggregate inference consumes checked source-ADT
classifications and the covariance of compiler-owned immutable constructors.
It also joins complete records with identical field-name sets, structural
functions, and other positive contributions under the bounded rules above.

### Source ADT parameter classifications

The [variance rules `source_variance` and `assign_source`](typing/README.md#source-variance) compare
these classifications on fixed unary declarations. `assign_resolved_source`
uses classifications derived from captured source payloads in direct-call
certificates.

Source declarations keep the syntax `type Name<T...>` and have no variance
modifier. The checker derives one classification for each declared parameter
from every payload field of every variant, including private variants. It
starts each payload occurrence in a positive position and applies these rules
recursively:

| Payload position | Effect on the occurrence |
| --- | --- |
| Direct parameter or record field | Preserve the current positive or negative position. |
| Function result | Preserve the current position. |
| Fixed or variadic function input | Reverse positive and negative positions. |
| Argument of a named constructor or refinement | Compose the current position with that constructor parameter's checked classification according to the following table. A resolved alias uses its target constructor. |

| Current position | Covariant parameter | Contravariant parameter | Invariant parameter | Irrelevant parameter |
| --- | --- | --- | --- | --- |
| Positive | Positive | Negative | Invariant | No occurrence |
| Negative | Negative | Positive | Invariant | No occurrence |
| Invariant | Invariant | Invariant | Invariant | Invariant |
| No occurrence | No occurrence | No occurrence | No occurrence | No occurrence |

Composition uses the resolved constructor identity and exact arity. It uses a
source constructor's checked classifications only when that declaration is
resolvable and its metadata is usable. Compiler-owned immutable constructors
use their checked covariant classifications. If a composed constructor is
unavailable, inaccessible, ambiguous, has the wrong arity, or otherwise lacks
usable checked metadata, each of its arguments is treated as invariant. The
checker does not infer covariance from a constructor name or displayed
signature.

The checker aggregates occurrences across the complete declaration. A
parameter used only positively is covariant. A parameter used only negatively
is contravariant. A parameter with an invariant occurrence, or with both
positive and negative occurrences, is invariant. A parameter with no effective
occurrence is irrelevant. These rules apply recursively through other source
declarations and do not depend on declaration order. A recursive cycle with no
other occurrence remains irrelevant. For example, `Producer<T>`
with payload `T` is covariant, `Consumer<T>` with payload `fn(T) -> ()` is
contravariant, `Fixed<T>` with both payloads is invariant, and a parameter not
used by any variant of `Ignored<T>` is irrelevant. Nesting any of those types
composes its classification with the enclosing record, function, or named
constructor position.

For a retained path dependency, the classification belongs to the exact
captured package payload. When a later consumer analysis captures different
dependency bytes, the checker derives the classifications again and invalidates
the dependent analysis even when the declaration identity and generic arity
are unchanged. Reusing the same captured bytes keeps the prepared dependency
layer. The package-shaped accepted
[`dependency-source-adt-variance`](../../examples/specification/check/dependency-source-adt-variance/)
case and its rejected
[`diagnostic companion`](../../examples/specification/check/dependency-source-adt-variance-diagnostics/)
corroborate the two payload contracts. The [`assign_resolved_source` comparison](typing/README.md#source-variance)
uses each consumer's dependency template and independently checks that
only the covariant declaration allows the widening. The LSP session
regression applies both revisions and the restoration to one unchanged
consumer assignment.

Variance production for a nested covariant `Pair` comb has bounded linear
instrumented work. The scaling check compares nesting depths 128 and 256.
When the depth doubles, the factor-evaluation count and dependency-edge count
may each grow by at most twice the smaller count plus eight. Elapsed time is
observational and is not an acceptance threshold.

Assignment variance lookup keeps declaration construction and nested
comparison work additive. The scaling check combines 256 and 512 public aliases
with source-ADT nesting depths 256 and 512. Doubling only the alias count may at
most double registry-construction candidate scans plus eight and does not
increase assignment index lookups. Doubling only the nesting depth may at most
double assignment index lookups plus two and does not increase construction
scans. With both dimensions doubled, each count equals its corresponding
single-dimension result, and their sum may at most double the baseline sum plus
ten. Elapsed time is observational and is not an acceptance threshold.

At a direct assignment, argument, or result boundary, variant assignability is
defined as follows. For direct calls with identical type arguments, see the
[variant rules (`assign_state_widen`, `assign_set_widen`, `assign_variant_member`, `assign_variant_subset`)](typing/README.md#direct-calls).

| Actual | Expected | Outcome |
| --- | --- | --- |
| `A<T>::V` | `A<T>::V` | Accepted. |
| `A<T>::V` | `A<T>::V \| A<T>::W` | Accepted. |
| `A<T>::V \| A<T>::W` | a same-base superset | Accepted. |
| a variant set | a same-base strict subset | Rejected. |
| a singleton or variant set | `A<T>` | Accepted by direct widening. |
| `A<T>` | a singleton or variant set | Rejected. |
| `A<T>::W` | a different singleton `A<T>::V` | Rejected. |

For compiler-owned immutable ADTs and covariant source-ADT parameters, the
argument comparison also permits a refinement such as
`Option<State::Ready>::Some` where
`Option<State>::Some | Option<State>::None` is expected. The argument must
widen covariantly and the actual variant set must remain a subset of the
expected set. Reversing either relation is rejected.

The base ADT identity is nominal and includes the resolved owning package and
module. A refinement of one ADT cannot widen to a same-spelled base ADT from
another package or module.

The type checker applies the same rules to refined call parameters and declared
function results. A final `if` or `match` checks every successfully typed branch
or arm against the declared result, including a branch excluded by a constant
condition. An earlier error that leaves an expression untyped does not add a
derivative refinement mismatch.

Complete record and function types use the same assignment relation
recursively. See the [record rules (`assign_record`, `required_next`, `required_empty`)](typing/README.md#record-initializers) for direct arguments and nested fields. A source ADT uses the checked classification retained for each
parameter of its resolved declaration. Local declarations, imported
declarations, refinements, and aliases of those declarations use the same
classification because assignment selects metadata by resolved constructor
identity and arity. This includes source aliases published by the standard
prelude: the alias keeps its ordinary source-visible representation while its
arguments use the target declaration's checked classifications. A refinement
uses the classification of the complete ADT
declaration, including variants outside the selected set; it does not derive a
more permissive classification from only the selected variants. If usable
checked metadata is absent or ambiguous, every argument falls back to invariant
comparison.

| Type form | Assignment condition |
| --- | --- |
| Record | Every expected field exists in the actual record, and each actual field type is assignable to the expected field type. Extra actual fields are permitted. |
| Fixed function inputs | The fixed counts match. For each position, the expected input type is assignable to the actual input type. |
| Variadic function inputs | Both functions are variadic, their fixed counts match, and the expected variadic element type is assignable to the actual variadic element type. A fixed function and a variadic function are incompatible. |
| Function result | The actual result type is assignable to the expected result type. |
| Function effects | Every actual effect occurs in the expected effect set. The check applies independently at every nested function node. |
| Same named type | The resolved constructor identity and arity match. A covariant source parameter requires the actual argument to be assignable to the expected argument. A contravariant parameter reverses that comparison. An invariant parameter requires resolved structural equality. An irrelevant parameter performs no argument comparison, but both complete arguments remain part of type identity. Compiler-owned immutable `Option<T>`, `Result<T, E>`, `List<T>`, `Vec<T>`, and `Dict<K, V>` use covariance in every argument. Missing or unusable source metadata falls back to invariance. `unknown` retains its recovery behavior inside a compared argument. |

The [immutable argument rules (`assign_option`, `assign_list`, `assign_vec`, `assign_result`, `assign_dict`, `assign_builtin_base`, `assign_builtin_tag`)](typing/README.md#direct-calls)
check these comparisons at direct calls and in record fields.

Function inputs are contravariant as complete types. Function results and
record fields are covariant. Two nested function-input positions reverse the
comparison twice, so the original direction is restored. A function nested in
an input reverses its own effect comparison with the rest of that nested
function type; nested effects are not merged into the enclosing function.
The [callback rules (`assign_function`, `inputs_reverse`, `rest_reverse`, `effects_next`)](typing/README.md#direct-calls)
check this direction for closed builtin effect rows.

An incompatible complete refinement comparison reports
`type.variant_mismatch` at the assigned expression, call argument, branch, arm,
or final result. Its JSON details contain the rendered `actual_type`, rendered
`expected_type`, declaration-ordered `expected_variants`, and an
`excluded_variants` fact. That fact has `form: listed` and a declaration-ordered
`variants` array when the actual type is a finite refinement. It has
`form: all_except_expected` and an empty `variants` array when the actual type
is the complete base ADT. A `variant_exclusion` related note renders the same
fact for human output, and another related note identifies the expected local
annotation, parameter, result declaration, compiler-known helper parameter, or
generated schema encode helper parameter inferred at the call site. Invariant
named-type arguments are compared by resolved structural equality, not by
alias display spelling. If the arguments differ
only by aliases of one target, an outer refinement exclusion therefore remains
a `type.variant_mismatch`, and each rendered side retains its own alias
spelling. If the resolved nested refinements differ, or a nested record,
named-type argument, ADT payload, or function position otherwise fails
compatibility, there is no truthful top-level variant exclusion and the
comparison uses the ordinary `type.mismatch` diagnostic instead. For that
ordinary nested mismatch, the checker selects the first failed position in a
stable compatibility order. Named arguments use declaration order, record
fields use field-name order, and functions compare fixed inputs, the variadic
element, the result, and the effect set in that order. Function inputs and
contravariant named arguments reverse the comparison direction. Invariant
arguments require an exact match. For named types with the same resolved
identity, argument comparison precedes an outer base-to-refinement or
finite-refinement exclusion. A failed argument therefore selects the ordinary
`type.mismatch`; an outer `type.variant_mismatch` remains eligible only when
the arguments are compatible. Resolved identities determine the position, so
alias spelling and inference traversal do not change it. This selection does
not change assignment compatibility; the
[diagnostic contract](diagnostics-json.md#diagnostic-families) defines how the
failed path and comparison direction appear in human and JSON output.

Generated schema encode boundaries are the exception: they inspect supported
record and container positions and report `type.variant_mismatch` for an
innermost base-to-refinement or excluded-variant comparison when all other
inspected positions are assignable. The schema expectation reaches list and
vector literal items,
dictionary literal values, and the payload argument of `Some`, `Ok`, or `Err`
while the supplied record is checked. The exception follows a generated encode
helper through an immutable local binding initialized from that helper. It does
not follow an ordinary function value merely because its visible function type
is the same.
The [one-shot helper rules `schema_binary_encode`, `schema_neutral_encode`,
`schema_decode_binary_helper`, `schema_decode_neutral_helper`, and
`target_schema_callable`](typing/README.md#selected-one-shot-schema-helpers)
check selected generated calls with the record of the selected declaration
and an empty invocation row. For encode, `schema_binary_encode` and
`schema_neutral_encode` require the generated input record and return
`Result<ByteChunk, EncodeError>` and `Result<Record, String>`, respectively.
For decode, `schema_decode_binary_helper` takes `ByteView` and
`schema_decode_neutral_helper` takes the decoded record. Both return
`Result<Record, String>`. `target_schema_callable` checks the target role for
both directions.
Format-neutral generated decode helpers retain refinements in their parameter
and successful result types but remain ordinary structural record boundaries.
A base ADT, an excluded constructor, or a base-typed decode result supplied at
a refined nested position therefore reports `type.mismatch`; decode does not
use the generated-encode variant-exclusion exception.
This exception changes diagnostic selection only; it does not change ordinary
structural assignment.
The checked examples cover
accepted source and compiler-known cases in
`examples/specification/check/adt-variant-refinement-call-typing/`, JSON failures
in `examples/specification/check/adt-variant-refinement-call-typing-diagnostics-json/`,
and human diagnostics in
`examples/specification/check/adt-variant-refinement-call-typing-diagnostics-human/`.
Aggregate retention, joins, contextual widening, projection, and omitted
private results are checked in
`examples/specification/check/adt-variant-refinement-aggregate-retention/`;
rejected narrowing and generic argument mismatch are checked in its
`-diagnostics` companion.
Complete structural assignment is checked in the accepted
[`complete-type-structural-assignability`](../../examples/specification/check/complete-type-structural-assignability/)
case and its
[`diagnostic companion`](../../examples/specification/check/complete-type-structural-assignability-diagnostics/).
Those cases cover compiler-owned covariance through direct constructors and
public aliases.
Checked source-ADT variance assignment is covered by the accepted
[`source-adt-variance-assignment`](../../examples/specification/check/source-adt-variance-assignment/)
case and its
[`diagnostic companion`](../../examples/specification/check/source-adt-variance-assignment-diagnostics/).
They cover all four classifications, aliases, imported declarations, nested
structural polarity, refinements, and distinct nominal owners.
If a whole-project analysis contains a rejected named-generic argument or
function input, variadic-element, result, or effect-set comparison, the
complete checked program and package signature are unavailable. The tool
reports every applicable mismatch instead of publishing
the successful portion of that analysis. This boundary is independent of
reachability: an invalid declaration outside the selected run entry still
rejects execution. The focused
[`JSON`](../../examples/specification/check/generic-function-variance-whole-analysis-json/)
and
[`human`](../../examples/specification/check/generic-function-variance-whole-analysis-human/)
cases corroborate the complete failure and its nested comparison paths.
Context-free covariant joins for local and imported source ADTs are checked by
the accepted
[`source-adt-variance-inference`](../../examples/specification/check/source-adt-variance-inference/)
case.
Recursive compiler-owned joins, argument independence, contribution order,
and control-flow inference are checked by the accepted
[`compiler-owned-covariant-inference`](../../examples/specification/check/compiler-owned-covariant-inference/)
case. Transactional exclusion of an unavailable nested join is checked by its
[`diagnostic companion`](../../examples/specification/check/compiler-owned-covariant-inference-diagnostics/).
Structural record joins across aggregate, generic payload, control-flow, and
private-result inference are checked by the accepted
[`structural-record-joins`](../../examples/specification/check/structural-record-joins/)
case. Its
[`diagnostic companion`](../../examples/specification/check/structural-record-joins-diagnostics/)
checks exact-shape rejection and transactional preservation after a recursive
field join fails in collection, control-flow, and omitted-private-result
inference.

Variant-refinement semantic-token classifications are specified in
[editor-support.md](editor-support.md#token-classes), and its navigation and
rename behavior is specified by
[editor support](editor-support.md#lsp-navigation-formatting-and-rename) and
[MCP](mcp.md#saved-workspace-navigation). Decoder capability admission for
refinement-bearing representation schemas is current behavior under the
[execution](execution.md#schema-execution) and
[diagnostic](diagnostics-json.md#diagnostic-families) specifications.
For `validate Schema from value at offset`, a supported format-neutral schema
with at least one reachable refinement or predicate derives an input record by
replacing each such refinement with its resolved base ADT. The derivation
recurses through anonymous records and composed format-neutral schema fields
and through `Option<T>`, `Result<T, E>`, `List<T>`, `Vec<T>`, and
`Dict<String, T>`. The derivation also traverses same-module source ADTs and
visible imported source ADTs. It instantiates each constructor payload with
the written generic arguments and replaces refinements at reachable payload
positions. It preserves source-ADT nominal identity and every generic argument
position, so `Box<State::Connected>` derives `Box<State>` rather than an
unrelated structural shape. Container and
dictionary-key recognition requires a resolved declaration owned by the
toolchain standard package. A same-spelled source ADT does not satisfy that
boundary, including one declared by an application-owned module named
`std::prelude`. A dictionary on a refinement path with any key type other than
the standard `String` is ineligible. The result is
`Result<SchemaRecord, DecodeError>` and retains the written refinements.
When predicates make a schema eligible without any refinements, the input and
successful result use the same schema-local record type.
Contextual typing applies the erased record to `value` and requires
`ByteOffset` for `offset`; an unrelated ADT, generic argument, record shape, or
scalar remains a static mismatch. Other supported field types that contain no
refinement remain unchanged in both records, including containers, anonymous
records, composed format-neutral schemas, and source-ADT payloads. Every
reachable source-ADT constructor and payload type must be visible from its use
position and must have a supported format-neutral shape. A direct or mutual
recursive payload graph is eligible when every return to an active source ADT
uses the same nominal identity and exact instantiated generic arguments as that
active occurrence. Refinement erasure continues through those regular recursive
edges. A constructor refinement constrains only the ADT occurrence where it is
written. It is not copied onto a recursive payload occurrence whose declared
type is the unrefined ADT. A refinement explicitly written on the recursive
payload type constrains that payload occurrence and every later occurrence
reached through the same refined payload declaration. It remains in the result
record and is erased independently in the input record. Refinements in the
payload's instantiated generic arguments follow the same result-retention and
input-erasure rules.
A return with different instantiated arguments, including
generic-expanding recursion, makes the validation operation a static failure.
Every reachable composed schema must be format-neutral. Field `where` clauses
and schema `validate` clauses remain in the runtime-validation boundary,
including on composed branches without refinements. A binary schema anywhere
in that graph makes the operation a static failure, as does the
provider-dependent unavailable-descriptor diagnostic.
This schema behavior does not alter the checked variance of a named generic
constructor, and it does not add generic inference.

Assignment compatibility treats `unknown` as compatible with any type. Record
assignment is width-compatible: every expected field must exist in the actual
record and be assignable. Named types with the same resolved constructor use
the source declaration's checked covariant, contravariant, invariant, or
irrelevant parameter classifications. Unavailable checked metadata falls back
to invariance. Compiler-owned immutable `Option<T>`, `Result<T, E>`, `List<T>`,
`Vec<T>`, and `Dict<K, V>` are covariant in every parameter, so an actual
argument may widen to the expected argument but the reverse assignment fails. The
[dictionary key covariance decision](../reference/source-decisions/records/result-dictionary-key-covariance.md)
records the immutable lookup and update properties that support the `Dict` key
rule. The exception requires the same resolved compiler-owned constructor.
Public aliases of `Option`, `Result`,
`List`, and `Dict` retain it by resolving to that identity, while a source or
imported declaration with the same displayed name cannot acquire it. This
separation also applies to a same-spelled source declaration in the root
module and to aliases of that declaration. Source aliases instead retain their
target declaration's checked classifications. The rule does not relate distinct
nominal constructors and does not coerce runtime values. Without a concrete
expected type, the same covariance recursively joins arguments only for
same-constructor compiler-owned contributions under the inference rules above.
For same-constructor source ADTs, covariant arguments use the bounded join and
contravariant arguments use the bounded meet; invariant and irrelevant
arguments, or arguments with unavailable checked metadata, still require exact
admission. Structural functions and other positive contributions can also join
when their bounded structural or contributed-candidate rules select one unique
result. A context-free join remains unavailable when those rules cannot select
a unique result, so inference requires compatible explicit context.
Recovery still lets `unknown` match a complete argument. The compiler-known
host `Path`, `String`, and the source-defined portable `path::Path` are distinct
named types at assignment boundaries. The host path runtime representation is
not source-visible. The portable path API and its checked separation cases are
specified by [Standard-library Portable Paths](standard-library-paths.md).
Function assignment checks fixed parameter count, parameter types, variadic
shape, return type, and effects. Variadic and fixed-arity function types are
not assignment-compatible with each other. Two variadic function types are
compatible only when their fixed counts match and each input is compatible in
the contravariant direction. The actual callable's effects must all be present
in the expected function type's effect list, so a pure callable can satisfy an
effectful function type but a `stdio` callable cannot satisfy a pure function
type.

For a function declared with `<effect E>`, a final `...E` tail in its function
types is call-bound. Each occurrence contributes a set-inclusion constraint in
the structural direction of that occurrence: function inputs reverse the
direction, while results and effect sets preserve it. One call solves all
occurrences together. Every supplied variadic argument contributes through the
declared variadic element type. The solver chooses the least concrete set
satisfying every lower bound and accepts the call only when that set also
satisfies every upper bound. The result does not depend on argument or
nested-type traversal order.
The accepted substitution instantiates every row occurrence in the call's
result type as well as the effects attributed to the caller. A nested payload,
such as `Option<fn() -> () effects [...E]>`, contributes through its complete
payload type before compatibility is decided. Any accepted argument expression
contributes its checked type. This includes ordinary function calls, `perform`
expressions, and schema `decode`, `encode`, and `validate` expressions passed
beside a row-contributing argument. An accepted non-row argument does not
replace the row solution contributed by another argument. A row that occurs
only in the result type is still call-bound and receives the empty substitution
when the call supplies no lower bound. These rules apply to both a declared
function and a direct local binding of that function.

A pipeline into a row-polymorphic call inserts its left expression as the first
argument before the call is checked and before the row is solved. A pipeline
used as another argument contributes its checked result type. Both forms
preserve the same row effect through private-function inference as their
equivalent direct calls. An `if` argument is accepted only when its primary and
every `else if` condition satisfy `Bool`. With an explicit final `else`, every
branch must satisfy the expected argument type. Without one, every branch must
satisfy `()` and the complete unit result must satisfy the argument type. A
condition or branch failure rejects the complete call.

Concrete entries beside the tail remain in the instantiated effect set. A
call-bound row with no concrete lower bound becomes the empty set. A row bound
by the enclosing function remains rigid while that function body is checked;
it cannot be treated as an empty call substitution or as a wildcard for a
concrete effect. When it constrains another call-bound row, the substitution
retains that enclosing row tail together with any concrete lower bounds instead
of solving the enclosing row. If argument compatibility or any row upper bound
fails, the call is rejected and none of its tentative row substitution
contributes to the caller's inferred effects or escaping result type. The
rejected result recovers as `unknown`; reusing it does not reveal a tentative
concrete row or add effects from that row. This transactional rule also applies
when an argument expression reports an error, a constructor payload is
incompatible, a value propagated with `?` is incompatible, or the call uses a
direct local binding. For a row-bearing constructor payload, fixed fields and
the remaining payload structure must also be compatible. A fixed field failure
rejects the complete payload without publishing a substitution from a
row-bearing sibling field. A successful argument expression contributes its
checked type regardless of its expression form. A direct local binding of a
declared row-polymorphic function keeps that declaration's call-bound row for
calls through the binding. A function-typed parameter whose row belongs to the
enclosing declaration remains rigid instead.
The accepted
[`effect-row-call-constraints`](../../examples/specification/check/effect-row-call-constraints/)
case observes the least shared lower-and-upper solution in both traversal
orders at public effect boundaries. It also checks result instantiation and
empty return-only rows through declared and local calls. Its
[`rejection companion`](../../examples/specification/check/effect-row-call-rejection/)
checks unsatisfied concrete and rigid-row bounds, accepted ordinary-call
arguments, escaping-result recovery, and transactional rejection through direct
calls, local bindings, and constructor payloads. It also requires the diagnostic
for a concrete effect written beside a row, so the concrete-entry preservation
rule is independently observable. The
[`argument-consistency case`](../../examples/specification/check/effect-row-call-argument-consistency/)
checks that accepted `perform`, prefix, and pipeline arguments preserve another
argument's row solution. It compares direct pipelines with private-helper
boundaries. It also checks that an incompatible value propagated with `?`, an
invalid prefix or binary operand, or an invalid `if` condition publishes no
tentative substitution. The
[`constructor-record case`](../../examples/specification/check/effect-row-call-constructor-record-payload/)
checks accepted and rejected fixed fields beside a row-bearing field in one
payload component. The
[`schema-argument case`](../../examples/specification/check/effect-row-call-schema-arguments/)
checks that accepted `decode`, `encode`, and `validate` arguments preserve the
row effect through private-helper inference.

One record literal cannot declare the same field name twice. Duplicate record
literal fields are name errors before record assignability chooses an expected
field type.

[Rules `synth_dictionary` and `check_dictionary`](typing/README.md#dictionary-contributions) check key and value contributions separately, including assignment to known nominal types.
Dictionary literals infer `Dict<K, V>` from their expected type when available.
An empty `{}` expression becomes an empty dictionary only when the expected type
is `Dict<K, V>`. Without an expected dictionary type, the first entry supplies
the initial key and value contributions. Each later entry contributes to the
same positions. Key and value positions independently use the recursive
same-constructor covariant join described above. When that bounded join and
ordinary compatibility are both unavailable, an incompatible key or value
reports `type.mismatch`. A dictionary key may be any implemented expression;
the parser only reserves a first bare `name: value` entry for record literals.

Record field access `expr.name` requires the base expression to have a record
type containing `name`. The access has the declared field type. Accessing a
field absent from a known record type is a type error reported at the field
name, with the base expression reported as related context.

## Operators and diagnostics

Implemented operator typing for ordinary expressions (see the
[operator result rules `op_arithmetic`, `op_ordering`, `op_integer`, `op_boolean`, `op_equality`, `op_not`, `op_complement`, and `op_negate`](typing/README.md#operator-results)):

- `not` expects `Bool` and returns `Bool`.
- Unary `-` accepts `Int` or `Float` and returns the operand type.
- Unary `~` expects `Int` and complements all 64 bits.
- `or` and `and` expect `Bool` operands and return `Bool`.
- `&`, `^`, and `|` expect `Int` operands and return their bitwise AND, XOR,
  and OR result as `Int`.
- `<<`, `>>`, and `>>>` expect `Int` operands. `<<` discards shifted-out high
  bits, `>>` extends the sign bit, and `>>>` fills high bits with zero. A
  literal count outside `0..63` reports `type.invalid_shift_count` at the
  count expression (see the [`op_shift_left_literal`, `op_shift_right_literal`, and `op_shift_right_logical_literal`](typing/README.md#operator-results)).
  A dynamic invalid count fails with
  `runtime.invalid_shift_count`; shift counts are never masked modulo 64.
- comparisons other than equality expect matching `Int` operands or matching
  `Float` operands and return `Bool`. A `Float` expected result does not apply
  to comparisons, so `Float` comparison is selected from the operand types.
- `+`, `-`, `*`, and `/` require two `Int` operands or two `Float` operands
  and return that same type. `7 / 2` returns `3`; `7.0 / 2.0` returns `3.5`.
- `%` expects `Int` operands and returns the signed integer remainder. It has
  the same precedence and left associativity as `*` and `/`. Its nonzero
  result has the dividend's sign, including for negative divisors, and
  minimum `Int` remainder by `-1` is `0`. A `Float` context does not widen a
  remainder operand or result. In contract and `satisfy` predicates, a
  composite remainder operand is checked through its nested arithmetic leaves;
  a non-`Int` leaf reports `type.mismatch` at that leaf.
- `==` and `!=` return `Bool` and require a common operand shape. Two nominal
  types must have the same declaration identity; variants and their base type
  compare using that base. Records must have matching field labels. Matching
  fields and covariant type arguments may differ by the same refinement
  widening; other type arguments must match exactly. This includes irrelevant
  parameters: assignment can ignore their arguments, but equality admission
  still uses them as part of the resolved operand shape. Contravariant
  assignment likewise does not imply equality admission. For example, `State` and
  `State::Ready` can be compared, but `Int` and `Float` or declarations of
  `State` from different modules cannot. Incompatible operands report
  `type.mismatch` on the right operand with the left operand in a related note.
  A function value as either operand reports `type.equality_function_operand`
  at that operand.
- `|>` requires a named or qualified call expression on the right. The left
  expression is checked as the first argument of that call, and the pipeline
  result is the call result
  ([`pipeline_insert_first`](typing/README.md#pipeline-invocations)). A non-call
  target reports `type.pipeline_target`
  ([`pipeline_refuse_expression`](typing/README.md#pipeline-invocations)), as does
  a call whose callee is not a name path
  ([`pipeline_refuse_indirect_call`](typing/README.md#pipeline-invocations)).

A selected numeric operand type can complete a bare monomorphic local whose
annotation was omitted. For example, `observed + 1`, `-observed`, or
`observed < 1` can constrain an incomplete numeric `observed` to `Int`.
This is local completion, not generic instantiation: a standalone unresolved
generic operand still reports `type.generic_ambiguity` rather than receiving
an `Int` default. Completed generic operands retain their inferred numeric
type as specified by [inferred direct calls](#inferred-generic-direct-calls).

Ordinary numeric operators never convert an operand or result between `Int`
and `Float`. A known operand type can supply context for an unresolved peer; an
arithmetic result expectation can supply context when the operands do not yet
establish a numeric type. Neither changes a known operand type. A mixed
expression such as `1 + 2.0` reports `type.mismatch` at the incompatible
operand; assigning `7 / 2` or `-1` to `Float` reports `type.mismatch` at the
whole value expression. To change the type of a numeric value, use an
[explicit standard-library conversion](standard-library-numeric-constants.md#usage)
before or after the operation. See
[`op_arithmetic`, `op_negate`, and `op_ordering`](typing/README.md#operator-results).
Contract predicates use [separate numeric rules](contracts.md#predicate-usage-and-validation).

Nested negation and arithmetic preserve the checked type through core, typed
IR, and execution. A deferred operand reads its captured binding; a later
same-spelled replacement does not change that operand's type or freeze the
replacement's independent type. Discovering an operand's shape does not skip
its ordinary checks, invocation effects, or registration-time capture.

These rules also apply to `if` and `match` numeric operands inside `defer`.
Their conditions, scrutinees, patterns, and bodies retain the normal
[source-order capture rules](name-resolution.md#value-calls-and-shadowing).
Arm-local bindings and refinements can determine an arm's numeric result, but
they do not escape the arm. An earlier operand can capture a binding before a later operand of the same
numeric type replaces it. Type discovery does not reorder those references: a reference after the replacement
cannot authorize that earlier replacement. Discovering a result type does not
make a duplicate binding legal or permit nested cleanup registration. The checked
[`deferred branch example`](../../examples/specification/check/numeric-deferred-branch-shapes/)
illustrates field and literal results, fresh pattern bindings, arm refinements,
and an independently typed replacement after capture.

Numeric operand context belongs to the source and lexical bindings being
checked. Loading an unrelated source in the same analysis does not change its
selected generic instances or diagnostics. This remains true for distinct
modules and for dependency packages with equal source paths and module names.
Reordering those sources does not turn a fixed
`Int` operand into a `Float` peer, erase a known `Float` context, or treat an
unresolved shape as fixed.

Float arithmetic and comparison operators lower as calls to compiler-known
prelude functions. Every accepted dotted-decimal, decimal-exponent, or
hexadecimal-exponent Float literal is rounded once to binary64 before typed
execution. Every exponent form has type `Float`. Literal spelling does not
change its type, and a Float-literal pattern compares the rounded value with
the existing Float matching semantics. `Float` values follow the backend floating-point value
space, including infinities and NaN values, although source literals admit
only finite results. Arithmetic may still produce non-finite values. Unary
negation flips the sign of zero, so `-0.0` produces negative zero.

Scalar `Float` equality and inequality use primitive binary64 semantics. NaN
is unequal to itself and every other `Float`. Each infinity is equal to itself,
the two infinities are unequal, and positive and negative zero are equal.
The `<`, `<=`, `>`, and `>=` operators return false whenever either operand is
NaN. Otherwise, negative infinity orders below every finite `Float`, and every
finite `Float` orders below positive infinity. The checked
`examples/specification/run/scalar-float-nonfinite-comparisons/` case exercises
NaN in both operand positions, both infinities, signed zero, and a finite value.

Equality compares ADTs by resolved constructor tag and corresponding payloads.
`Option` and `Result` follow the same rule, and `List` compares each element
in order. `Vec` compares length and corresponding elements. Records compare
field names and corresponding values, regardless of field order. `Dict`
compares entries independently of order: each entry must pair with exactly
one entry whose key and value both compare equal. This comparison does not
change which keys dictionary lookup or insertion treats as interchangeable.

Each comparison of elements, fields, keys, and payloads uses the same equality
as a scalar comparison. A container or ADT containing NaN therefore need not
equal itself, even when both operands refer to the same value. For example,
`[nan] == [nan]` and `Some(nan) == Some(nan)` are false, while
`[0.0] == [-0.0]` is true. `!=` is the negation of `==`, including for
containers. The checked `examples/specification/run/structural-equality/`
case exercises these rules through the JVM backend.

Integer bitwise operations use signed 64-bit two's-complement patterns on
every backend. Their precedence from highest to lowest is prefix, multiply,
add, shift, comparison, equality, `&`, `^`, `|`, `and`, `or`, and pipeline.
The multiply level contains `*`, `/`, and `%`. The formatter writes spaces around binary operators and no space after unary
`~`. Contract typing and runtime checks accept these operators, and static
contract reasoning evaluates literal-only bitwise expressions. Repair
reasoning leaves nonliteral bitwise predicates runtime-checked instead of
inventing an arithmetic rewrite.

### Constant integer divisor admission

An ordinary executable `/` or `%` reports a zero divisor when both operand
types are independently established as `Int` for this check and the divisor
is an integer constant expression that evaluates to zero. The dividend need
not be constant. A type supplied only for recovery does not establish `Int`:
`(missing + 1) / 0` reports the unresolved name, not a zero divisor. Saving
such a result in an unannotated binding does not establish its type, but a
binding with a written `Int` type supplies that type even if its initializer
reports an error. An independent `Int` block tail, branch result, or selected
field can also supply the type without making the expression's evaluation
valid. For example, after
`let {good: n, bad: b} = {good: x, bad: true + 1}` with `x: Int`, `n / 0`
reports a zero divisor but `b / 0` does not. Dot access and `match` bindings
also use evidence for the selected field. A duplicate label is still an error;
for type recovery, the first occurrence of that label supplies the field
read's type and determines whether it independently establishes `Int`.
The checker still checks the later fields. For example,
`{n: 1, n: missing + 1}.n / 0` reports a zero divisor in addition to the
record's errors, while `{n: missing + 1, n: 1}.n / 0` does not.

At an `if` with a final `else` or a `match`, at least one result arm must
independently establish `Int` at the selected path. An arm with no evidence at
that path does not contradict an independent `Int`. A `Bool` arm beside a
recovery-only `Int` does not suffice. A record arm with a known
non-`Int` type at the selected field contradicts an independent `Int`, even if
contextual record checking reports `Int` there for recovery. For example,
joining `{n: 1}` and `{n: true}` does not establish `Int` for `n / 0` when `n`
is read from that record, in either arm order. A mismatch in a different field
does not remove evidence for `n`. The competing type can come from a
well-typed computation, such as `x == 1` with `x: Int`, rather than from a
literal. The recovery type of an invalid computation such as `true + 1`
does not supply that computation's result as evidence.
Where the ordinary join leaves a result or field without independent type
evidence, a failed arm's written result can supply evidence for the divisor
diagnostic. This does not add a type to the ordinary join or make the failed
evaluation admissible.

When joining written evidence, agreement is checked at the selected path.
Record arms can agree on a shared field even if other fields differ. A
constructor payload must agree in owner, tag, and payload position; `?` can
use the compiler `Result::Ok` payload, not an `Err` payload or another type's
`Ok`. Conflicting written evidence cannot establish a type at that path. For
example, selecting `n` from a join of failed calls with written results
`{n: Int}` and `{n: Bool}` does not establish `Int`, in either arm order.
This holds for nongeneric and generic calls, including when the ordinary
checker retains one of the record types for recovery. The same applies to `?`
on conflicting written `Result` success types. Saving the join in an
unannotated binding does not erase the conflict. An enclosing join does not
restore that evidence even if another arm supplies one of the conflicting
types.

A written record annotation can independently establish the types of
destructured fields. For a constructor pattern in a `let` or `match`, the
input's nominal type must be independently established. The constructor
must belong to that type, its tag must be possible, and the pattern must
have the declared number of payloads. The whole constructor pattern must
fit: invalid or duplicate bindings, a nested record pattern that names an
absent field or repeats a label, and incompatible literal patterns invalidate
selection even for a different payload. This includes conflicts with visible
bindings under the [shadowing rules](name-resolution.md#value-calls-and-shadowing).
In an enclosing record pattern, only the first occurrence of a field can
supply this evidence. An error in an unselected field does not invalidate a
constructor selection. For example, after `let {a: Box(n), b: _} = {a: Box(1)}`
with `Box(Int)`, `n / 0` reports the zero divisor even though `b` is missing.
With `Pair(Int, Bool)` and a visible `flag: Bool`, the `flag` binder in
`let Pair(n, flag) = pair` prevents `n / 0` from reporting a divisor
error unless a previous `defer` captured that `flag` binding. A `match` arm
has no such exception. If selection fails, its recovery bindings do not
establish `Int` for this check. A later match does not turn an ADT type
obtained only through such a binding into evidence for a fixed payload.

A valid selection can use a fixed payload type from the declaration even
if the constructor argument is ill-typed, unresolved, or absent. For
example, if `Box` declares one `Int` payload, `let Box(n) = Box()` supplies
the type for `n / 0` without admitting `Box()`. Conversely, matching a
`Box` value with `Box(n, _)` does not establish `Int` for `n / 0`. A fixed
payload of a generic constructor also supplies its type when another
payload depends on an unresolved type argument.

Where a payload depends on a type argument, the argument needs independent
evidence, not merely a type filled in from context. If `Box<T>` declares
`Wrap(v: T)`, `let Wrap(e) = Wrap(Err("x"))` does not establish the success
type of `e` any more than `let e = Err("x")` does. Matching the same wrapped
value also does not establish that type. In contrast, matching
`Wrap(Ok(42))` or annotating the `let` pattern with `Box<Result<Int, String>>`
establishes an `Int` success type. A written function signature used as a
constructor argument can also establish a type argument. A vector or
dictionary literal does not establish an argument type solely by using a
recovery binding as an element, key, or value.

Similarly, given a local `f` annotated `fn(Int) -> Int`,
`f(true) / 0` can report both the argument mismatch and the divisor error.
The written result type supplies `Int`; it does not admit the call. A local
alias can preserve that type, including one bound by reading or destructuring
a field of a written record type. For example, if `r` is declared as
`{f: fn(Int) -> Int}`, then `let f = r.f` supplies the dividend type for
`f(1) / 0`. A call through a local uses the evidence for that callable's
result type, not a function type supplied only for recovery. For example,
if `Hold` has one `fn() -> Int` payload, `Hold(f) => f() / 0` can report the
zero divisor, but `Hold(f, _) => f() / 0` does not. A pipeline to a resolved
function with a fixed written result also supplies that result type:
`(1 |> plus(2)) / 0` reports a zero divisor when `plus` takes two `Int`
arguments and returns `Int`. If the selected callable instead returns `Bool`,
the checker reports an operand type mismatch, not a zero-divisor diagnostic.

A refused call to a resolved ordinary-only generic function can supply its
written result type for this diagnostic if the value argument count is
correct and the entire written result is concrete without solving the type
parameters. For example, when `fixed<T>(seed: T, required: Int) -> Int` is
selected, `fixed(true, false) / 0` reports both the argument mismatch and the
zero divisor. The same applies with explicit type arguments, with a pipeline
that supplies the first argument, or when the failed call is the tail of a
`begin` block. A handler expression preserves this evidence from its body.
Evidence from a fixed written result follows the selected path: if `fixed`
instead returns `{n: Int}`, `fixed(true, false).n / 0` reports both errors.
If it returns `{f: fn() -> Int}`, `let f = fixed(true, false).f` followed by
`f() / 0` also reports both errors. The written callable result supplies `Int`
for the divisor check without admitting the local invocation. The same
selection can follow a result arm of an `if` with a final `else` or a
`match`, even if no arm supplies an admitted callable. A field read or record
pattern can select the callable from that result. If the result is saved and
used in another branch join, the diagnostic can still use the evidence from
the original arm. The evidence is specific to the selected field: if only
`f` has a written `Int` result, a separate `g` with a written `Bool` result
cannot use it. Using a nonzero divisor leaves the original argument errors
in place. The written type does not admit either invocation, publish a generic
instance or invocation effects, or make tentative constraints available to
inference.

If the written result is instead an ADT `Box` with a constructor `Box(Int)`,
`match fixed(true, false)` can supply `Int` for `Box(n) => n / 0`, even
when the failed scrutinee has no ordinary result type. The written type can
also supply this evidence when the call is saved in an unannotated binding,
when a field of a fixed written record result has type `Box`, or when a
nested pattern selects it from a constructor payload whose entire type comes
from that argument. The written type belongs to that payload. It does not
infer the constructor's type argument or establish a type for other payloads
that use the same parameter. This diagnostic-only selection
requires the written owner, a possible tag, the declared payload count, and a
valid pattern. For example, repeated bindings in `Pair(n, n)` do not establish
an operand type. A wrong value argument count or a written
result that depends on a type parameter cannot supply this selection. The
same pattern requirements apply to an explicit call with the same fixed type.
A selected fixed payload can supply evidence through a record field, the
written return type of a local callable, or the success type selected by `?`.
For example, for `Box({n: Int})`, both `Box(r) => r.n / 0` and
`Box({n: n}) => n / 0` establish `Int`. If `Hold(f)` selects a diagnostic-only
`fn() -> Int` payload, saving it with `let r = {f: f}` and reading it with
`let g = r.f` still establishes `Int` for `g() / 0`. This evidence does not
publish a checked callable binding or admit its invocation. The written type
cannot complete argument types, contribute invocation effects, or constrain
an omitted private return.

An ADT known only through this selection does not supply a nominal type to the
ordinary branch join or payload evidence for a different tag. An `if` with a
final `else` or a `match` can preserve the same fixed written ADT type from
failed result arms for a subsequent divisor check. Different written types
cannot combine to supply a constructor selection. For example, two failed
calls with written results `Choice<Int>::Empty` and `Choice<Bool>::Present`
do not establish `Int` for a subsequent `Present(n) => n / 0` arm. A written
`Result<Int, String>::Err` recovered from an outer constructor also does not
establish `Int` for `Ok(n)` beside a recovery-only `Ok` value.

For `?`, the operand's independently established `Result` success type
supplies the corresponding type of the propagated value. For example,
`value? / 0` with `value: Result<Int, Bool>` reports the zero divisor even
if the enclosing function propagates a different error type. A fixed written
`Result` type from a refused ordinary-only generic call provides the same
evidence. If one branch ends in such a call with a written `Result<Int, String>`
and the other ends in `Ok(true)`, the written result can establish `Int` for
a zero divisor after `?`. The argument and payload errors still stand.
A field selection can follow the success selection. For example, if `fixed`
returns `Result<{n: Int}, String>`, then `(fixed(true, false)?).n % 0`
reports both the argument mismatch and the zero divisor. The compiler's
`Ok` can also carry diagnostic-only evidence specific to its payload:
`match Ok(fixed(true, x / 0))?` with a fixed `Box` result keeps the
written `Box` type for a valid `Box(n)` arm. A field of the `Ok` payload
can be selected after `?` in the same way. An `Err` payload is not success
evidence, even if context supplies the same type for both slots. A constructor
named `Ok` from another ADT does not supply compiler `Result` evidence.

A failed constructor whose success type is `Int` only because it recovered
with its expected type does not supply `Int`: `Ok(true)? / 0` and
`(true |> Ok())? / 0` report the payload type mismatch, not a zero divisor.
A bare `Err` can get its success type from context but cannot establish that
type for a joined branch. Saving that `Err` in an unannotated local or an alias
does not make its contextual success type independent. With `Ok(true)` and
`Err("x")` as the arms of an `if` used in `(if … end)? / 0`, neither arm
establishes `Int`, so only the payload mismatch is reported. The same holds
if the `Err` arm returns the unannotated local. A sibling `Ok(42)` or a local
annotated with `Result<Int, String>` independently establishes the success
type, so in those cases both diagnostics are reported.

Neither operand type evidence nor contextual recovery admits a failed value
as a call argument or a private result constraint. See the
[private inference rules](#inference-rules) for recovery at invocation and
collection boundaries.

The checks in
`examples/specification/check/integer-zero-divisor-operand-types/`,
`examples/specification/check/integer-zero-divisor-operand-paths/`,
`examples/specification/check/integer-zero-divisor-branch-propagation/`, and
`examples/specification/check/integer-zero-divisor-fixed-generic-calls/`
exercise these type boundaries. The
`examples/specification/check/integer-zero-divisor-constructor-provenance/` and
`examples/specification/check/integer-zero-divisor-pattern-selection/`
checks distinguish independent payload types from contextual types and
invalid selections. The
`examples/specification/check/integer-zero-divisor-constructor-arity/`
shows that a fixed payload type does not admit a malformed construction.
The [`compound payload check`](../../examples/specification/check/integer-zero-divisor-compound-payloads/)
contrasts fixed payload projections with invalid patterns and type-dependent
written results. The check in
`examples/specification/check/integer-zero-divisor-saved-generic-payloads/`
compares the divisor locations after saving and wrapping a refused call.
The check in
`examples/specification/check/integer-zero-divisor-projected-generic-payloads/`
checks the divisor and operation spans when a selection follows two failed
branches, including selection through a shared field or an `Ok` payload. The
[`selection conflict check`](../../examples/specification/check/integer-zero-divisor-selection-conflicts/)
contrasts agreeing and conflicting written types and checks that a written
type does not supply evidence to a sibling payload.
The check in
`examples/specification/check/integer-zero-divisors-human/` also verifies
human messages for the zero divisor and the related operation.

An integer constant expression is one of the following:

- An integer literal or a parenthesized integer constant expression.
- Unary `-` or `~` applied to an integer constant expression.
- One of `+`, `-`, `*`, `/`, `%`, `&`, `^`, `|`, `<<`, `>>`, or `>>>` applied
  to two integer constant expressions.

Evaluation follows the [executable integer rules](#executable-integer-evaluation),
including signed 64-bit wrapping. For example, `x / (1 - 1)` and
`x % ((1 << 32) * (1 << 32))` are rejected, but `x / (2 - 1)` passes this
check when `x` is `Int`. A binding reference or a call is outside this domain.
If `z` is bound to `1 - 1`, `x / z` passes this static check and fails at runtime
if evaluated with `z` equal to zero.

A failed evaluation does not produce a zero value. Each nested `/` or `%`
checks its own divisor. For example, `x / (1 / (1 - 1))` rejects the inner
division but does not report a zero divisor for the outer division. In
`((x % 0) + 1) / 0`, with `x: Int`, the inner refusal does not invalidate
the dividend's `Int` type, so both divisors are reported. A computed shift
count outside `0..63` still fails at runtime if the shift is reached; it does
not make an enclosing divisor a constant zero.

The check applies even in a branch that will not execute. It does not depend on
constant folding. The divisor expression is the primary diagnostic span, and
the complete operation appears in a related note. See
[Check JSON And Diagnostics](diagnostics-json.md#diagnostic-families) for the
diagnostic identifiers and the
[`divisor_nonzero`, `divisor_no_value`, and `divisor_zero` rules](typing/README.md#operator-results)
for the admission judgement. The [inference rules](#inference-rules)
exclude a provisional `Int` result from private signature constraints even
while the dividend's type is unresolved. This does not establish the divisor
diagnostic: that diagnostic still requires independent `Int` evidence for
both operands.
Other arguments can supply independent context for checking a generic call
without admitting the rejected invocation. The check in
`examples/specification/check/integer-zero-divisor-value-recovery/` exercises
rejected values transported through bindings and private calls.

This rule does not change `Float` division. A non-`Int` remainder operand,
such as `0.0` on the right of `%`, reports `type.mismatch`, not a zero-divisor
diagnostic. [Contract](contracts.md#predicate-usage-and-validation),
[`satisfy`](holes.md), [schema](#schema-predicate-operators), and
[module immutable value initializer](#module-immutable-value-initializers)
arithmetic use their own admission rules. Schema count, length, and validation
expressions and compound assignment do not accept `%`.

### Executable integer evaluation

An `Int` is a signed 64-bit two's-complement value. Executable integer
operators use these rules on every backend:

| Operation | Result |
| --- | --- |
| `+`, `-`, `*`, unary `-` | Retain the low 64 bits and interpret those bits as a signed value. |
| `/` with a nonzero divisor | Truncate toward zero. Minimum `Int` divided by `-1` produces minimum `Int`. |
| `%` with a nonzero divisor | Produce the signed remainder with the dividend's sign. Minimum `Int` remainder by `-1` is `0`. |
| `&`, `^`, `\|`, `~` | Operate on all 64 bits. |
| `<<` | Accept a count from `0` through `63`, discard shifted-out high bits, and fill low bits with zero. |
| `>>` | Accept a count from `0` through `63`, discard shifted-out low bits, and extend the sign bit. |
| `>>>` | Accept a count from `0` through `63`, discard shifted-out low bits, and fill high bits with zero. |
| `<`, `<=`, `>`, `>=` | Compare the signed values. |
| `==`, `!=` | Compare the operand values and produce the corresponding Boolean value. |

When a zero divisor is discovered at runtime, division or remainder fails
after both operands have evaluated once from left to right. Earlier output
remains observable, registered cleanup runs, and later expressions do not
execute. A computed shift count outside `0..63` remains a runtime invalid-shift
failure. The operator-specific source diagnostics above run before execution.

### Closed scalar expression folding

Folding is automatic after the original source passes semantic checking; it
does not require a command flag or a `const` declaration. It applies to local
initializers, arguments, returned values, control-flow expressions, and cleanup
regions in function and test bodies. These executable bodies fold closed `Int`
expressions formed from literals, unary `-` or `~`, and the arithmetic,
remainder, bitwise, shift, equality, and ordering operators listed above. They
also fold closed `Bool` expressions formed from literals, `not`, `and`, `or`,
and same-type equality. Parentheses do not change eligibility.
The result uses the [executable integer evaluation](#executable-integer-evaluation)
rules. Every signed result, including minimum `Int`, remains exact.

The compiler folds each successful closed subtree. A reference, call, field
access, aggregate, or other dynamic operand prevents folding its containing
operation but does not prevent an independent closed child from folding.
Float and mixed-type operations are not in this folding domain. The compiler
does not propagate constants through bindings, apply algebraic identities,
remove branches, or execute functions.

Module immutable-value initializers, schema expressions, and textual contract
predicates do not use this executable folding pass. Their existing lowering or
static reasoning remains independent.

A shift by a computed count outside `0..63` remains a runtime operation. Its
successful children can fold, but the failing operation retains its count and
operation spans. A constant zero divisor in an ordinary executable expression
is rejected before folding. All source in either branch of a closed condition
is still checked. The checked
[`literal-constant-folding-source-checking`](../../examples/specification/check/literal-constant-folding-source-checking/)
case exercises that source-checking boundary.

### Schema predicate operators

Schema field `where` predicates and schema-level `validate` predicates accept
decoded `Int` and `Bool` references. A `Bool` reference can form the predicate
directly or participate in Boolean equality and Boolean operators. An `Int`
reference uses the ordinary arithmetic, comparison, bitwise, and shift typing,
precedence, and literal shift-count range. Equality requires matching `Int` or
`Bool` operands. Decoded `String`, `Float`, and source-ADT references are
rejected at analysis time. A bitwise operator whose ordinary parse gives it a
comparison or equality operand is rejected as an `Int` operand mismatch;
parentheses can make the intended integer bitwise subexpression explicit. The
checked
[`schema-predicate-precedence-diagnostics`](../../examples/specification/check/schema-predicate-precedence-diagnostics/)
case covers that boundary. Schema predicates do not accept `%`. They do not
use the [ordinary constant-divisor check](#constant-integer-divisor-admission):
`value / (1 - 1)` with an `Int` value passes divisor validation. A division
by zero during predicate evaluation follows the
[schema execution failure rules](execution.md#schema-execution). The
[`predicate boundary check`](../../examples/specification/check/integer-zero-divisor-predicate-boundaries/)
exercises static admission of the computed divisor.

## References

- Callback-dependent private signature and caller-local inference:
  [`private-publication tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/private_effect_publication.rs)
  inspect omitted results and transitive call-site parameter constraints for
  accepted and rejected inferred-effect callbacks. The
  [`caller-local tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/private_effect_locals.rs)
  inspect actual local types, not only incomplete-inference diagnostics.
- Rejected-result transport and independent recovery:
  [`producer-publication semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/rejected_producer_publication.rs)
  inspect omitted private signatures before and after independent caller
  constraints, including local aliases, private wrappers, individual record
  projections, destructuring, and match bindings. They also contrast valid and
  unresolved compiler-known typed-call annotations inside a joint argument.
  The [`selected-field tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/selected_field_constraints.rs)
  inspect a private parameter supplied only by the selected field, and reject
  callable constraints from an unselected joint field through local patterns
  and private returns. The
  [`typed-call annotation tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/typed_call_annotations.rs)
  compare diagnostics with invocation admission, caller ownership, evaluation
  effects, and local rollback.
- Type inference and compatibility: `crates/veln-sema/src/types.rs` and
  `crates/veln-sema/src/type_annotation_parser.rs`.
- Effect-row typing: `crates/veln-sema/src/effect_rows.rs`.
- Numeric source isolation:
  [`source-identity semantic tests`](../../crates/veln-sema/src/tests/calls_pipeline_and_float_types/numeric_syntax_source_identity.rs)
  compare complete diagnostics and accepted generic instance facts for sources
  analyzed alone, together, and in reversed order. They cover literal `Int`,
  literal `Float`, and nonliteral peers, including same-named dependency sources.
  CLI controls cover
  [`separate`](../../examples/specification/check/numeric-syntax-source-identity-independent-int-json/),
  [`combined`](../../examples/specification/check/numeric-syntax-source-identity-forward-json/),
  [`reversed`](../../examples/specification/check/numeric-syntax-source-identity-reverse-json/),
  and [`dependency-owned`](../../examples/specification/check/numeric-syntax-source-identity-owners-forward-json/)
  inputs.
- Recursive dividend rechecking:
  `crates/veln-sema/src/tests/integer_divisor_recovery/dependent_calls/candidate_publication/recursive_dividends.rs`
  checks candidate withdrawal, settled signature types, and consuming call
  instances and effects. They cover a tentative type that flows through a
  local into a second private call, with and without a repeated call to the
  first helper. A zero divisor in a list element, a record field, a match
  scrutinee, or a match arm still withdraws the dependent candidate; the
  nonzero controls retain it.
- Competing parameter constraints:
  `crates/veln-sema/src/tests/declarations_and_names/private_signature_inference/trial_constraint_order.rs`
  checks the inferred signature and the mismatch span when competing arguments
  become available at different points in rechecking, including through a
  return inferred in another body. Compatible arguments are controls. The
  tests also check that distinct bodies with the same function name still
  contribute to their respective callees while reporting `name.duplicate`.
- Tentative parameter recheck work:
  [`tentative parameter recheck tests`](../../crates/veln-sema/src/tests/declarations_and_names/private_inference_performance/tentative_parameter_rechecks.rs)
  compare inputs with 80 and 160 identity helpers whose signature types are
  omitted. Calls use independent arguments or form a lexical chain inside or
  before a `defer` body. The chain can repeat writes to a parameter, carry an
  outer binding into `defer`, or run next to an annotated binding, a local
  alias, or an independent scope. The measurements include wildcard
  initializers, nested record destructuring, and matches, both as unrelated
  statements and as parts of the dependency chain. A discarded closed field
  read, list, explicit call with a fixed target, or pipeline with a fixed
  target adds no body scans and at most one body line per scan relative to
  the same chain without that expression. The measured line count matches
  the control with a single `let _ = 1` instead. A refusal in an unrelated
  function does not prevent the chain from inferring `Float` parameters and
  returns, and the refusal still reports its diagnostic. A refusal that the
  candidate actually depends on must still be checked before publishing its
  inference results.
  When the input doubles, each measured counter may at most double. These
  counters cover body scans, dependency visits, call-site discovery and
  traversal, signature snapshot entries and lookups, and visits to trial
  contributor, writer, and reader edges.
  These are work bounds for the tested inputs, not elapsed-time guarantees.
- Diagnostic-only callable fields:
  [`branch evidence tests`](../../crates/veln-sema/src/tests/integer_divisor_recovery/ordinary_generic_calls/branch_evidence.rs)
  compare first and last field selections across successive branch joins,
  with nonzero and `Bool` controls. They check the diagnostic spans and the
  absence of admitted calls, completed locals, generic instances, and
  invocation effects. The
  [`shared-prefix rejoin test`](../../crates/veln-sema/src/analysis/body/divisor_operand_types/branch_witnesses/tests.rs)
  retains earlier field maps and repeatedly rejoins two extensions of a common
  prefix. It checks that each rejoin preserves both new fields without changing
  the retained maps. At 128, 256, and 512 rejoins, the test bounds total merge
  work by the number of rejoins times the logarithm of the final field count,
  using work counters rather than elapsed time.
- Diagnostic-only nominal results:
  [`selected result tests`](../../crates/veln-sema/src/tests/integer_divisor_recovery/ordinary_generic_calls/selected_results.rs)
  compare valid projections with wrong owners, impossible tags, and invalid
  patterns. The
  [`refused transport tests`](../../crates/veln-sema/src/tests/integer_divisor_recovery/ordinary_generic_calls/selected_results/refused_transport.rs)
  also cover conflicting written types. These checks distinguish diagnostic
  evidence from publishing generic instances or completing locals and omitted
  parameters from refused calls.
- Divisor recovery on shared constructor payloads:
  The regression in
  `crates/veln-sema/src/types/private_inference/scoped_body_inference/divisor_projection_tests.rs`
  doubles the depth of a chain whose two payloads refer to the same preceding
  binding. Private inference must preserve the selected refusal paths, with or
  without a branch and with or without a separate type error at the leaf. The
  test compares recovery field visits and unique retained nodes, not elapsed
  time. The regressions in
  `crates/veln-sema/src/types/private_inference/scoped_body_inference/recovery_joins_tests.rs`
  bound the same counts by chain depth at 256, 512, and 1024 levels, separately
  in private inference and function-body checking. They compare one refused
  chain, a join of distinct refused chains, and a nonzero-divisor control.
  A separate check in the same test file varies missing pattern fields from
  one to 64 at each of two fixed recovery-join depths. It verifies that the
  field errors increase without increasing recovery field visits or deferred
  join work, while the pattern still selects a present sibling field.
- Numeric shape-discovery scaling:
  [`numeric-context tests`](../../crates/veln-sema/src/tests/generic_inferred_direct_calls/numeric_context.rs)
  check non-generic addition chains with literal operands, repeated references
  to one local, or distinct locals at depths 64, 128, and 256. Each doubling
  permits at most twice the previous aggregate work plus 32.
  Structured-operand chains use 32, 64, 128, and 256 terms. They cover repeated
  and distinct record fields, monomorphic calls, blocks with local bindings,
  and remainder expressions, each both in ordinary bodies and inside `defer`.
  An ordinary-body control also covers calls under a match refinement. Each
  doubling permits at most twice the previous work plus 64, both in aggregate
  and separately for reference walks, capture construction, scoped-fact
  construction, and private-inference visits. All these chains require no
  diagnostics. Fixed `if` and `match` operands have the same bounds at 16, 32,
  64, 128, and 256 terms, with record-field and literal-only results, inside and
  outside `defer`. Additional controls wrap field-result branches in `begin`.
  Literal-only branches require no lexical captures or scoped-place facts.
  Capture-sensitive `if` chains use 16, 32, 64, and 128 terms with a legal
  same-spelled replacement in each arm. The first reference occurs in a preceding
  statement, inside the arm before its replacement, or in an earlier arithmetic
  operand. These chains obey the same aggregate and per-category doubling bounds
  above, and their largest inputs must also lower to checked core and typed IR.
  A collision-free deferred field-branch chain supplies an equal-size control.
  The [`private-query tests`](../../crates/veln-sema/src/types/private_inference/independent_shapes/tests.rs)
  apply the same sizes and bounds to capture-sensitive branch chains queried
  directly by private inference, including its query-preparation work. They
  require an accepted `Int` result and preservation of the first binding capture.
  The aggregate metric also counts query starts, syntax and lexical shape
  probes, dependency-name insertion and copying, and alias-member construction.
  Preparation work counts even before a retained shape is found. Elapsed time
  is not a pass condition, and these bounds do not apply to arbitrary expressions.
  The same module checks that speculative completion does not make an
  initially incomplete binding a fixed numeric input. It also checks mixed-mode
  lowering, retained `Int` locals, and independent generic instances and
  invocation effects across deferred capture and shadowing. Field-read,
  monomorphic-call, block, remainder, and branch controls contrast a reference
  before a same-spelled replacement with one after it: shape discovery must not
  make an otherwise duplicate binding legal by capturing a later reference early.
  Separate guard checks distinguish capture-independent structured leaves from
  blocks with an outer-name collision or a nested cleanup registration; a fixed
  result type alone does not establish capture independence. Branch controls
  include conditions, scrutinees, arm-local bindings and refinement restoration.
  Mixed `Int`/`Float` operands check first-reference ordering in both operand
  orders, and rejected joint calls must still roll back pending completion even
  when an earlier operand makes a later replacement legal. Initially incomplete
  inputs remain ineligible for retained fixed-input evidence after tentative
  completion, including in capture-sensitive branches.
  The checked [`deferred branch example`](../../examples/specification/check/numeric-deferred-branch-shapes/)
  covers fixed field and literal results, condition and pattern inputs, arm-local
  refinements, and an independently typed replacement after cleanup capture.
- Numeric shape-discovery fallback:
  [`fallback semantic tests`](../../crates/veln-sema/src/tests/generic_inferred_direct_calls/numeric_context/fallback.rs)
  compare addition chains of 16, 32, 64, and 128 terms using module values,
  initially incomplete locals completed by later annotations, or unresolved
  branch results. Module values include bare, imported, qualified, and
  import-alias spellings. Local controls run inside and outside `defer`.
  The [`changing-capture tests`](../../crates/veln-sema/src/tests/generic_inferred_direct_calls/numeric_context/fallback/changing_captures.rs)
  use the same sizes with a different pending local in each term, either
  independent empty vectors or transparent aliases of one pending vector.
  Thus the reference set changes across overlapping prefixes in both cases;
  alias equivalence also survives capture-subset remapping.
  Each doubling permits at most four times the previous work plus 64, both in
  aggregate and separately for reference walks, capture construction,
  scoped-fact construction, and private-inference visits. The aggregate includes
  query preparation before cache lookup, as in the fixed-input checks above,
  including name-ID summaries, input validation, and alias-state comparisons.
  Fixed lexical controls retain the twice-previous-work-plus-64 bound. Successful
  inputs require no diagnostics; unresolved branches retain one diagnostic per
  unresolved occurrence. These fallback bounds exclude repeated cubic discovery
  for these workloads; they do not claim general linear analysis or a wall-clock
  threshold.
  The same tests check later completion with different element types, incomplete
  locals without a constraining use, completion between evaluated siblings,
  checked-core and typed-IR results, and registration-time deferred capture types.
  Both changing-capture families lower their largest successful inputs to core
  and IR. Separate later `Int` and `String` constraints must not be fixed by
  numeric shape discovery. Deferred captures retain their registration-time
  incomplete types.
  [`Cache transition tests`](../../crates/veln-sema/src/types/private_inference/independent_shapes/tests/numeric_cache.rs)
  check that completion, rollback, replaced or newly visible bindings, capture
  writes, and changed arm-local facts do not reuse an incompatible result shape.
  They also check reference-subset and group renumbering, direct type writes,
  capture updates through sibling snapshots, and hidden alias writes that must
  not become read-only argument evidence. Numeric snapshots and lexical subsets
  retain the enclosing function's caller identity, ordinary binder scope, and
  return context; a changed caller invalidates shape reuse. The
  [`recursive-prefix semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/numeric_recursive_prefix.rs)
  compare cold and reused queries and direct, public, and transparent local
  spellings under the same recursive-group restriction.
  Shape reuse does not replace ordinary argument admission or invocation effects.
  The
  [`dependency-storage test`](../../crates/veln-sema/src/types/private_inference/aliases_and_bindings/reference_dependencies.rs)
  compares `N = 32, 64, 128, 256` distinct referenced names. It counts retained
  interned names and bounded shared name summaries once per allocation. Each size
  retains at most `2 * N + 136` names, and each doubling retains at most twice the
  preceding count. This bounds retained owned names, not compact name-ID sets,
  capture projections, or all inference state.
- Atomic state argument inference:
  `crates/veln-sema/src/tests/standard_library_effects/lowering_and_types/io_provider.rs`.
- Refined-match coverage scaling:
  `crates/veln-sema/src/tests/variant_refinement_match_scaling.rs`.
- Aggregate and alias-presentation join scaling:
  `crates/veln-sema/src/tests/variant_refinement_aggregate_scaling.rs`.
- Deep structural-record join setup, acceptance, rejection, and materialization
  scaling:
  `crates/veln-sema/src/tests/variant_refinement_aggregate_scaling/deep_record_join_scaling.rs`.
- Source-ADT covariant inference, checked variance parameter order, and
  resolved declaration identity:
  `crates/veln-sema/src/tests/source_adt_variance_inference.rs`.
- Bounded function inference, contributed-candidate comparison scaling, and
  deep recursive frame scaling:
  `crates/veln-sema/src/tests/bounded_function_inference.rs`.
- Source-ADT variance production and assignment lookup scaling:
  `crates/veln-sema/src/adt/tests/variance.rs`, in
  `nested_pair_comb_has_linear_factor_and_dependency_work` and
  `assignment_variance_lookup_work_is_additive_in_aliases_and_nesting`.
- Invalid variant-refinement base recovery scaling:
  `crates/veln-sema/src/tests/variant_refinement_annotations_and_private_results.rs`.
- Direct variant-refinement visibility, union-base comparison and diagnostic
  rendering, and qualified-path recovery scaling:
  `crates/veln-sema/src/tests/variant_refinement_annotations_and_private_results/scaling.rs`.
- Qualified public-alias import-selection scaling:
  `crates/veln-sema/src/tests/variant_refinement_annotations_and_private_results/public_visibility/publication_worklist.rs`.
- Import-selected package identity and namesake ADT compatibility:
  `crates/veln-sema/src/tests/declarations_and_names/import_aliases.rs` and
  `crates/veln-sema/src/tests/import_package_identity.rs`.
- Module-value annotation ownership and visibility across same-spelled package
  modules: `crates/veln-sema/src/tests/import_package_identity.rs`.
- Imported module-value availability propagation and its deterministic work
  counters: `crates/veln-sema/src/tests/module_values.rs`.
- Parser coverage: `crates/veln-syntax/src/tests/calls_and_generics.rs`,
  `literals_and_numbers.rs`, and `patterns_and_control_flow.rs`.
