---
role: specification
authority: normative
update-when: Veln effect labels, call-bound or context-free function effect-row inference, compiler-known call signatures, nominal handlers, or effect-boundary behavior changes.
specification-coverage: usage=#representative-usage; behavior=#effect-labels; limits=#limits
---

# Effects

## Representative usage

The following handler discharges the nominal `Ask` effect for the handled body:

```veln
effect Ask
	value() -> Int
end

handler ask(offset: Int) for Ask
	value() => offset + 1
end

fn compute() -> Int effects [Ask]
	perform Ask::value()
end

test handled() -> Result<(), String>
	let observed = handle compute() with ask(41)
	if observed == 42
		Ok(())
	else
		Err("handler returned unexpected value")
	end
end
```

This page specifies effect labels and compiler-known effectful calls.

## Effect Labels

The [row comparison (`row_inclusion`, `substitute_bound`, `call_row`)](typing/README.md#effect-rows) checks inclusion,
substitution and call bounds over a finite set of resolved labels and tails.
The [direct call rules `synth_direct` and `synth_direct_effects`](typing/README.md#direct-calls) also
check invocation effects separately from argument evaluation. For a fixed
call with a closed written nominal row, they can use resolved labels from the
selected declaration without observing its body.

Implemented effect labels are:

- `stdio`
- `fs`
- `net`
- `db`
- `time`
- `random`
- `process`
- `concurrency`

Function and test `effects [...]` declarations may name these labels. A
declaration that names any other effect reports `effect.unknown` at the
unknown effect label. The checker currently infers `stdio`, `fs`,
`net`, `time`, `process`, and `concurrency` from compiler-known calls. The
other labels are reserved coarse-grained public boundary labels for source
compatibility. The [explicit numeric conversions](standard-library-numeric-constants.md)
are pure: their invocation contributes no effect labels. Evaluation of a
conversion argument still contributes any effects required by that argument.

An accepted explicit or inferred ordinary-type instance retains
the declaration's concrete effects after parameter substitution. Private
wrappers infer those effects, so a public caller must declare them even when it
calls only the private wrapper.
This rule also applies to source-loaded dependency calls and calls in handler
operation clauses. Each caller retains the effects of its selected instance;
an unrelated pure instance in another package cannot remove them, even when
package-relative source names and call positions coincide.
A [joint declaration call with explicit ordinary types](types.md#explicit-types-with-an-inferred-effect-row)
also substitutes its call-bound effect row. With
`apply<T, U, effect E>(f: fn(T) -> U effects [...E], x: T) -> U effects [...E]`,
`apply<Int, String>(callback, 42)` fixes both ordinary types and infers only `E`.
Pure callbacks select an empty row; effectful callbacks supply their required
labels and rigid enclosing tails. A row with no lower bound selects empty.
The substituted row reaches callback parameters and results as well as the
callee's invocation effects. Transporting a callback does not invoke it.
A public caller must declare the accepted invocation effects, including through
a private wrapper. A fixed ordinary argument's own rigid rows are not inferred
anew. The checker rejects incompatible callbacks and row upper-bound conflicts
after both substitutions. Rejection retains argument-evaluation effects, but
publishes no tentative callee effects, rows, or local completion. These rules
also cover rejection by the call's result context. This facility does not add
joint inference with omitted ordinary arguments or joint monotype function-value
selection. Transparent local and public aliases support these explicit joint
calls under the alias rules below. Recursive callback dependencies follow the
same rejection boundary: comparison evidence can retain a mismatch without
publishing the rejected invocation's effects.
The checked [`joint source`](../../examples/specification/check/generic-explicit-joint-calls/)
and [`boundary diagnostics`](../../examples/specification/check/generic-explicit-joint-calls-json/)
support this boundary.

[Discarding a non-tail call result](types.md#inference-rules) does not discard
its invocation effects. An accepted explicit joint call still contributes its
substituted row and concrete effects through private wrappers. Conversely,
for monomorphic consumers, ordinary-only generic consumers, and joint consumers
with a complete explicit ordinary list, a known parameter type remains a result
constraint on a nested argument call. This holds whether the outer consumer is
pure or effectful and whether the argument is bare, parenthesized, or returned
from a block. Rejecting the consumer does not remove this independently known
context, including when ordinary inference fails, an explicit ordinary type
argument is unresolved, or the value-argument count is wrong. Only supplied
arguments with a corresponding parameter receive that context. Independently
resolved explicit substitutions remain usable even when another written type
argument, or a nested part of one, is unresolved. This preserves known parameter
structure, not an accepted outer instance or tentative argument-local completion.
Unresolved ordinary binders, rejected inferred ordinary solutions, unsolved
call-bound rows, and rejected row solutions do not supply known context. If the
result constraint rejects the nested joint call, neither its invocation effects
nor the rejected consumer's invocation effects become required; legitimate
argument-evaluation effects remain required. Rejection does not complete an incomplete local from tentative
constraints, so a later valid call can use a different ordinary type. The
[`result-context semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/result_contexts.rs)
corroborate both accepted discarded calls and rejection under tail, annotation,
parameter, and block-result contexts. The checked result-context
[`JSON`](../../examples/specification/check/generic-joint-public-result-contexts-json/)
and [`human`](../../examples/specification/check/generic-joint-public-result-contexts-human/)
examples observe the same effect separation through private wrappers, including
accepted-call controls.

A call rejected before parameter checking instead checks its arguments
independently, without consumer parameter context. Under the
[inference rules](types.md#inference-rules), this includes a wrong
ordinary-type-list length or an explicit annotation with no recovery type.
An independently accepted nested call still contributes its invocation effects;
the rejected consumer contributes none. The unresolved-consumer
[`JSON`](../../examples/specification/check/generic-joint-public-unresolved-consumer-json/)
and [`human`](../../examples/specification/check/generic-joint-public-unresolved-consumer-human/)
examples contrast these exits with a partially unresolved explicit type list:
the independently written `String` substitution still lets the corresponding
parameter reject the nested `Int` call. Only independent argument evaluation
requires `fs`, not the rejected invocations' `stdio` or `net`.

An unsupported joint consumer with an omitted ordinary list checks arguments
independently under the [inference rules](types.md#inference-rules); it does not
guarantee consumer parameter context, even for a fixed parameter type. An
accepted nested call can therefore retain its invocation effects as legitimate
argument-evaluation effects while the rejected consumer contributes none.
The omitted-consumer
[`JSON`](../../examples/specification/check/generic-joint-public-omitted-consumer-json/)
and [`human`](../../examples/specification/check/generic-joint-public-omitted-consumer-human/)
examples require the accepted inner call's `stdio`, but not the rejected outer
call's `net`. In the explicit-consumer
[`JSON`](../../examples/specification/check/generic-joint-public-explicit-consumer-json/)
and [`human`](../../examples/specification/check/generic-joint-public-explicit-consumer-human/)
controls, a complete ordinary list supplies the fixed `String` parameter
context. That context rejects the inner `Int` result, so neither invocation
contributes its effects. This distinction does not discard independent
argument-evaluation effects when an explicit call is rejected.

A generic function reference contributes no invocation effects merely by
supplying an inference shape. Under the
[monotype-selection rules](types.md#generic-declarations-as-monomorphic-function-values),
an expected callback type with an unresolved effect-row tail does not select
that reference, even when its ordinary types are fixed. A rejected selection
in an argument initializer suppresses the enclosing call's invocation effects
and tentative local completion; independent argument-evaluation effects remain.
Selecting a complete monotype first allows the resulting callback to be passed
to a row-polymorphic parameter. That accepted call contributes its substituted
row and concrete effects normally. The function-selection
[`JSON`](../../examples/specification/check/generic-joint-public-function-selection-json/)
and [`human`](../../examples/specification/check/generic-joint-public-function-selection-human/)
examples contrast both paths, including later valid instances after rejection.

Type compatibility alone also does not admit a function reference or call
that changes the caller's rigid instance within a recursive group. The
[recursive instance rules](types.md#generic-declarations-as-monomorphic-function-values)
apply through declarations and transparent local and public aliases. Rejection
inside an argument preserves independent evaluation effects but not the
enclosing invocation's effects or tentative local completion. A recursive
target rejected before parameter checking checks its arguments independently,
even when a written ordinary type name is unresolved. It does not impose its
parameter types on those arguments, so an accepted nested call retains its own
effects. The recursive-admission
[`JSON`](../../examples/specification/check/generic-joint-public-recursive-admission-json/)
and [`human`](../../examples/specification/check/generic-joint-public-recursive-admission-human/)
examples observe both boundaries through private wrappers.

Rejection inside an argument also prevents the enclosing invocation from
contributing its effects. Neither a recovery result type nor a valid block tail
can restore a rejected nested call, initializer, or non-tail statement. A
mismatched `match` arm likewise prevents invocation effects even when the match
has a known expected type. For example, suppose an inner joint declaration
requires `stdio`, its argument requires `fs`, and an outer consumer requires
`net`. If the inner call omits its required ordinary list, the private wrapper
requires only `fs`, not `stdio` or `net`. Writing a valid complete ordinary list
makes both invocations contribute their effects, so the wrapper requires all
three. The result is the same when a block stores the inner call's result and
then returns an independently typed value. The argument-admission
[`JSON`](../../examples/specification/check/generic-joint-public-argument-admission-json/)
and [`human`](../../examples/specification/check/generic-joint-public-argument-admission-human/)
examples corroborate these distinctions. The
[`argument-admission semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/argument_admission.rs)
also check monomorphic and ordinary-generic consumers and later independent
local completion after rejection.

Argument admission uses the existing
[value-call resolution rules](name-resolution.md#value-calls-and-shadowing).
Bare and qualified imports that select the same visible declaration retain the
same invocation effects, including through a module alias. An inaccessible,
ambiguous, missing, or unsupported callee remains rejected in a non-tail
statement or initializer. Its independent operand-evaluation effects remain
required, but the rejected enclosing call publishes neither invocation effects
nor tentative completion. The call-admission
[`JSON`](../../examples/specification/check/generic-joint-public-call-admission-json/)
and [`human`](../../examples/specification/check/generic-joint-public-call-admission-human/)
examples contrast those refusals with accepted named calls, and observe later
completion with another type.

An ambiguous bare call that shares a prelude helper's spelling is still a
rejected invocation; the helper's signature cannot restore the enclosing
call's invocation effects or tentative completion. For example, if an ambiguous
`int_to_string(argument())` occurs in a joint argument block, an independent
`argument()` requiring `fs` still contributes `fs`. A rejected enclosing
consumer requiring `net` contributes no `net`, and a later valid call requiring
`db` still contributes `db`. The prelude-admission
[`JSON`](../../examples/specification/check/generic-joint-public-prelude-admission-json/)
and [`human`](../../examples/specification/check/generic-joint-public-prelude-admission-human/)
examples observe this separation through a private wrapper. Legal prelude
lookup and local shadowing retain accepted invocation effects.

Accepted calls inside a `match` arm retain their invocation effects under that
arm's scoped refinements. This includes a stable scrutinee, its transparent
aliases, stable record fields, and residual catch-all bindings. The facts do
not escape the arm. In contrast, an invalid constructor payload pattern rejects
an enclosing argument even when the arm results have the required type.
Unsupported joint monomorphic function-value selection in an initializer also
rejects an argument block; a valid tail cannot restore it. Neither failure
publishes tentative local completion or the enclosing callee's invocation
effects. Independently evaluated arguments retain their effects, and a later
valid instance may complete the local with a different type. The scoped-admission
[`JSON`](../../examples/specification/check/generic-joint-public-scoped-admission-json/)
and [`human`](../../examples/specification/check/generic-joint-public-scoped-admission-human/)
examples check these effect distinctions, accepted controls, and diagnostic
provenance through private wrappers.

The same [argument-admission rules](types.md#explicit-types-with-an-inferred-effect-row)
apply to ordinary-only function-value selection, field access, `?`, `let`
patterns, and match-domain or coverage errors inside a joint call's arguments.
A non-Unit deferred result, an unsupported literal in a `let` pattern, or an
unresolved value or named call in an initializer also rejects the enclosing
argument. A normal block tail cannot erase these failures. A Unit result from a
deferred body cannot erase a rejected statement inside that body either.
Deferred-context violations, locals still unresolved at their block's exit,
and duplicate record fields follow the same rejection rule. Record-field
evaluation effects remain independent of structural validity, including distinct
effects from fields with the same name. These failures retain legitimate
argument-evaluation effects, but not the enclosing callee's invocation effects
or tentative local completion. The
[`refuse_argument_statement` and `refuse_argument_prefix` checks](typing/README.md#refusal-in-an-argument-block)
compare the absence of invocation effects when a direct non-tail line has
an operator refusal or an exact unresolved or ambiguous lookup.
Completing a block-local monotype before its scope ends or using a legal Unit
deferred computation does not reject the argument; an otherwise valid call still
contributes its invocation effects.

Static rejection also applies when the expression has the expected type:
[constant zero `Int` divisors](types.md#constant-integer-divisor-admission),
out-of-range literal shift counts, and `?` with an incompatible enclosing
`Result` error type do not certify an argument. Saving a result that requires
a refused input, such as a vector with a refused element, in an annotated local
does not restore the invocation effects of a call that uses it. When a private
function's omitted return depends on a refused divisor result, calling it
directly or through a local alias does not contribute its invocation effects.
A [provisional recursive return](types.md#inference-rules) cannot justify an
invocation while a required divisor check remains unresolved. The same holds
if a call that the return depends on still needs an omitted parameter type,
even if the candidate tentatively supplies that type. Once the return settles,
a valid consuming call contributes its invocation
effects. For example, a `Float` dividend with an `Int` divisor can report an
operand mismatch without suppressing the consuming call's effects. If
rechecking a required deferred evaluation withdraws the return candidate,
the consuming invocation still contributes no effects of its own, even if
the final check cannot establish the dividend type and so reports no
zero-divisor diagnostic. Calls supported by independent types are not
subject to that withdrawal. The same boundary applies
when the `defer` and the dependent tail are inside a nested `begin` block
whose result is saved and then returned. Selecting an independent field can
instead preserve the inferred return and the consuming invocation's effects
without clearing the original divisor diagnostic.

If a discarded statement or one branch of an argument depends on a refused
divisor result, the argument is not admitted. This includes reading a binding
that carries the refusal, even if the read reports no additional diagnostic.
An independent tail or branch can still supply the argument's type for
checking, but the callee contributes no invocation effects. This applies to
monomorphic calls and to explicit or inferred generic calls. Independent
argument-evaluation effects still contribute, including when checking an
argument requires [context from the refused argument list](#refused-effect-arguments).
The [type inference rules](types.md#inferred-generic-direct-calls) distinguish
such type evidence from admission. The check at
`examples/specification/check/integer-zero-divisor-lexical-arguments/`
reports the divisor error without requiring the refused call's declared
`stdio` effect.
Discarding an initializer with a wildcard does not hide an invalid annotation
or a constructor that needs type context. The producer-admission
[`JSON`](../../examples/specification/check/generic-joint-public-admission-producers-json/)
and [`human`](../../examples/specification/check/generic-joint-public-admission-producers-human/)
examples corroborate the original failures, retained argument effects, and
later independent local completion, alongside accepted controls.

A valid local function-type annotation preserves nominal effect identity in its
module, package, import, and companion-access context. Adding that annotation to
a callback binding does not suppress an enclosing accepted invocation's effects.
For example, `let cb: fn() -> Int effects [Ask] = ask` has the same effect
identity as the unannotated binding when `ask` declares or infers that `Ask`. This rule
also applies to imported effects and source-loaded dependency owners. The
[private inference rules](types.md#inference-rules) also apply when the callback
is annotated. A public
caller of a private wrapper must still declare the enclosing invocation's
concrete effects as well as any callback effects actually invoked. The
nominal-annotation
[`JSON`](../../examples/specification/check/generic-joint-public-nominal-annotations-json/)
and [`human`](../../examples/specification/check/generic-joint-public-nominal-annotations-human/)
examples observe missing `stdio` through public and imported transparent schemes,
with fully declared controls. The
[`semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/nominal_annotations.rs)
also check dependency ownership and rejection of incompatible or inaccessible
annotations. Annotation validity is separate from initializer assignability:
a pure callback may widen to a visible nominal effect set, but an unknown or
inaccessible label still reports `effect.unknown`, and a row without an
enclosing binder reports `effect.row_unbound`. These failures span the written
effect path or row tail, including whitespace within a qualified path. They do
not admit the enclosing invocation's effects or its provisional local
completion. Independent argument effects, name diagnostics, and later valid
instances remain observable. The effect-annotation
[`JSON`](../../examples/specification/check/generic-joint-public-effect-annotation-errors-json/)
and [`human`](../../examples/specification/check/generic-joint-public-effect-annotation-errors-human/)
examples check this distinction using pure initializers and a visible-label
widening control.

These validity rules also apply to function types nested in explicit ordinary
type arguments, including callback parameters, records, and generic type
arguments. Labels resolve in the caller's package, module, import-access, and
row-binder scope, not in the aliased declaration's owner. A legal enclosing
rigid row remains rigid; an unbound row does not become the callee's binder.
Compiler-known typed calls use the same annotation scope and validity rules;
[their enclosing-call admission boundary](types.md#inference-rules) preserves
independent evaluation effects without accepting an invalid annotation.
An invalid annotation rejects the instance and diagnoses the original effect
entry even if its value argument is pure. It does not silently discard the
instance while reporting a successful check. The explicit-annotation
[`JSON`](../../examples/specification/check/generic-joint-public-explicit-effect-arguments-json/)
and [`human`](../../examples/specification/check/generic-joint-public-explicit-effect-arguments-human/)
examples contrast unknown, inaccessible, and unbound entries with valid
widening and the callee's independent public-effect requirement. The
[`accepted example`](../../examples/specification/check/generic-joint-public-explicit-effect-arguments/)
uses visible labels and an enclosing rigid row.

Declaring a callback's required effects explicitly or inferring the same
effects from its body gives the same call-admission and invocation-effect
outcomes. Declaration order does not change this outcome.
If those effects reject the enclosing invocation, its tentative effects do not
become requirements of private wrappers or their public callers. Written
effects and independent argument-evaluation effects remain required. The
[private inference rules](types.md#inference-rules) also prevent that rejected
invocation from determining omitted private types. The private-publication
[`JSON`](../../examples/specification/check/generic-joint-public-private-effect-publication-json/)
and [`human`](../../examples/specification/check/generic-joint-public-private-effect-publication-human/)
examples contrast rejection with accepted inferred-effect controls.

This rejection rule also applies when the callback calls back into the wrapper
containing the invocation. A callback bound cannot justify accepting a call
only because rejecting that same call removes the conflicting effect. Such a
cycle retains the argument mismatch and any incomplete-inference diagnostics,
but the rejected invocation contributes no effect requirement to the wrapper,
callback, or downstream public caller. The mismatch's comparison evidence is
not a published function effect. A separate accepted call, written effect, or
argument evaluation still contributes its own effects, including the same
label. Valid recursive callbacks remain accepted. A temporary mismatch during
inference does not by itself establish a recursive rejection; independent
instances and comparisons that become valid remain available. The cyclic
recovery [`JSON`](../../examples/specification/check/generic-joint-public-cyclic-effect-recovery-json/)
and [`human`](../../examples/specification/check/generic-joint-public-cyclic-effect-recovery-human/)
examples distinguish rejected invocation effects from written and independent
effects, with a valid recursive control.

This boundary does not depend on the callback comparison changing during
inference. Peer calls can propagate a provisional requirement around a
separate recursive path while both rejected consumers compare the same
callback. Checking still reports ordinary argument mismatches, without
publishing the rejected consumers' effects. The constant-comparison
[`JSON`](../../examples/specification/check/generic-joint-public-constant-comparison-orbits-json/)
and [`human`](../../examples/specification/check/generic-joint-public-constant-comparison-orbits-human/)
examples check this distinction and preserve independent argument effects and
later local completion. The
[`accepted controls`](../../examples/specification/check/generic-joint-public-constant-comparison-controls/)
use the same recursive calls with a pure consumer or a widened callback bound.

The same boundary holds for a callback carried inside a record, list, or
nested aggregate. Comparison evidence stays local to the source occurrence,
expected type, and corresponding callable shape; it does not add invocation
effects to the aggregate or callback signature. The aggregate-cycle
[`JSON`](../../examples/specification/check/generic-joint-public-aggregate-cycles-json/)
and [`human`](../../examples/specification/check/generic-joint-public-aggregate-cycles-human/)
examples also distinguish a rejected invocation from independent argument
effects, written effects, and a later accepted instance.

A shared inferred row can connect a callback's lower bound with an upper
bound nested in another monomorphic argument. These bounds can both change
while private callback effects are inferred. The recursive rejection rule
still compares the arguments together under one row substitution; it does not
combine independently observed callback effects into a new comparison.
Retained comparison effects do not become the callbacks' published effect
requirements. Reordering the declarations in the shared-row cycle does not
make a rejected invocation publish an instance or complete argument locals.
The shared-row
[`JSON`](../../examples/specification/check/generic-joint-public-shared-row-orbits-json/)
and [`human`](../../examples/specification/check/generic-joint-public-shared-row-orbits-human/)
examples retain nested input mismatches without a spurious public `net`
requirement. The
[`semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/shared_row_orbits.rs)
contrast that cycle with written-effect and pure-callback controls, and inspect
independent evaluation effects and later local completion after rejection.

Recursive callback admission uses a coherent set of argument comparisons, not
partial requirements published by an earlier declaration in the same inference
step. Moving or renaming declarations does not select a different admission
state. In particular, a shared-row cycle is not rejected merely because another
consistent snapshot would reject one of its calls. Starting with the written
requirements, mutually compatible calls may establish their common `net`
requirement together. The accepted
[`check example`](../../examples/specification/check/generic-joint-public-stable-shared-rows/)
compares every declaration order through direct, public, and transparent local
calls. Its [`JVM counterpart`](../../examples/specification/run/generic-joint-public-stable-shared-rows/)
executes the accepted instances through their original bodies.

The following distinctions apply to recursive inference. A callback transported
as a value has no invocation requirement of its own.

| Callback dependency | Admission and publication |
| --- | --- |
| Requirements grow to mutually compatible argument bounds | Accept the calls and publish their required effects. A temporary mismatch is not retained merely because it occurred before stabilization. |
| A shared row links three initially pure callbacks with upper/lower constraints `C ⊆ E₁ ⊆ B`, `∅ ⊆ E₂ ⊆ A`, and `B ⊆ E₃ ⊆ C`; each accepted consumer requires `net` | Accept all three consumers with `A = B = C = {net}`. No failure comparison justifies choosing the alternative snapshot that rejects the third consumer. |
| The shared bounds instead require `A ⊆ E₁ ⊆ B`, `{net} ⊆ E₂ ⊆ C`, and `B ⊆ E₃ ⊆ A`, and inferred acceptance repeatedly invalidates those comparisons | Retain the recursive mismatches. The consumers publish neither instances nor `net`; an unreachable all-`net` snapshot is not acceptance evidence. Written `net` requirements or compatible pure lower bounds still provide legal controls. |
| A consumer requires `net`, but accepts only a pure callback whose own body contains that consumer invocation | Reject the conflicting callback comparison without publishing that invocation's `net`. Widening the callback bound to include `net` accepts the call. |
| A comparison becomes valid after a different recursive invocation is rejected | Recheck it without making a stabilized real recursive failure compatible. Recover the independent accepted instance, its own effects, and its private type constraints; do not freeze all published effects or choose another admission state by source/name priority. |

A recovered invocation must satisfy its applicable argument comparisons
alongside the other accepted calls. Settled effect propagation alone does not
make a still-incompatible argument valid. Recovering another invocation must
not restore provisional effects that invalidate an earlier recovered comparison.
The rejected consumers' effects remain unpublished.

Releasing an independent comparison does not require accepting every recursive
comparison in the same function or dependency cycle. For example, if `a` passes
`b` to a pure-callback consumer requiring `net`, and `b` passes `a` to that
consumer, both recursive invocations remain rejected. A separate
`harmless<fn() -> Int>(a)` may still be accepted inside `a`, just as it is outside
the cycle. Returning a sink's callback through `begin`, an `if` branch, or a
`match` arm preserves that distinction; multiple checks of one argument do not
turn the harmless invocation into part of the recursive conflict. If that
independent invocation requires `db` and its callback bound allows `db`, `a` and its public callers retain `db`, but not the rejected
consumers' `net`. This also applies when factories transport the callbacks or an
independent result constrains an omitted private parameter. The conflicting-release
[`JSON`](../../examples/specification/check/generic-joint-public-conflicting-release-json/)
and [`human`](../../examples/specification/check/generic-joint-public-conflicting-release-human/)
examples observe the two recursive mismatches and the independent public `db`
requirement, without a mismatch at the harmless invocation.

The same distinction applies when a monomorphic factory with an omitted return
type transports the recursive callback. Its inferred callable result includes
nested effects, so effect-only stability cannot establish admission. A consumer
fixed to `fn() -> Int` still rejects a callback whose accepted invocation would
require `net`, whether the argument is that callback or `factory()`. This produces
a normal `type.mismatch`, not nontermination. The rejected instance contributes
no invocation effects or tentative private constraints. A clean factory tail can
still return the final pure callback; that transport is not a rejected consumer
result. The factory-orbit
[`JSON`](../../examples/specification/check/generic-joint-public-factory-orbits-json/)
and [`human`](../../examples/specification/check/generic-joint-public-factory-orbits-human/)
examples cover the explicit joint paths, ordinary-only and monomorphic consumers,
and written-return, direct-callback, and widened controls. The
[`semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/private_effect_publication.rs)
also inspect retained independent evaluation effects, collateral recovery, and
later local completion after rejection.

Both the factory's and wrapper's result annotations may be omitted. Changes in
the inferred ordinary result shape do not turn a rejected recursive consumer
into an accepted instance: checking still terminates with normal mismatch or
incomplete-private-inference diagnostics, not a compiler failure. Writing one
result annotation or adding an independent clean tail can supply ordinary type
information without admitting the rejected invocation. Widening the callback's
effect bound remains a legal control. The ordinary-shape-orbit
[`JSON`](../../examples/specification/check/generic-joint-public-ordinary-shape-orbits-json/)
and [`human`](../../examples/specification/check/generic-joint-public-ordinary-shape-orbits-human/)
examples cover this omission boundary.

Ordinary argument mismatches and recursive callback effect rejection can also
coexist across mutually recursive functions:

```veln
fn consume<T, effect E>(x: T) -> Int effects [net]
	1
end
pub fn sink = consume
fn a() -> Int
	sink<fn() -> Int>(b())
	1
end
fn b() -> Int
	sink<fn() -> Int>(b)
	a()
end
```

Checking reports `type.mismatch` at both `b()` and `b`. The first argument is an
`Int`, not a callback. The second callback conflicts with its pure bound when
the consumer's `net` requirement is considered. Neither rejected invocation
adds `net` to `a` or `b`; retaining the callback mismatch does not publish that
comparison's effects. Moving or renaming the functions does not change these
outcomes. Passing `b` rather than `b()` and widening both callback bounds to
include `net` accepts the recursion and requires `net`.

Independent effects of evaluating `b()` remain required. If that evaluation
requires `fs` or `db`, a public caller must declare those effects, but not the
rejected consumers' `net`. Rejection also discards tentative local completion;
a later accepted instance can complete the local with a different ordinary
type and row. The mixed-rejection
[`JSON`](../../examples/specification/check/generic-joint-public-mixed-rejection-orbits-json/)
and [`human`](../../examples/specification/check/generic-joint-public-mixed-rejection-orbits-human/)
examples observe these boundaries and retain an accepted widened-callback
control. The
[`semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/mixed_rejection_orbits.rs)
also cover declaration and name order, direct and transparent alias routes,
ordinary-only and monomorphic consumers, and written-effect controls.

A private function can end by calling a factory that returns a second function,
whose body in turn returns the first function as a value. This callable-result
cycle requires a recursive ordinary result type rather than a finite inferred
type. Different nested callable effects do not resolve that ordinary type
equation. Checking this unresolved callable-result cycle terminates with
`type.private_inference_incomplete`; a written result or an independent tail
can instead expose an ordinary `type.mismatch`. This does not infer recursive
types or disable inference for finite callable-result chains. A rejected
consumer still contributes neither its invocation effects nor its type
constraints; independent argument effects and later valid instances remain.
The callable-result-cycle
[`JSON`](../../examples/specification/check/generic-joint-public-callable-result-cycles-json/)
and [`human`](../../examples/specification/check/generic-joint-public-callable-result-cycles-human/)
examples check the cyclic boundary and annotated or independent-tail controls.
The [`semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/callable_result_cycles.rs)
also contrast finite higher-order chains with cyclic transport across
declaration orders, direct calls, and ordinary-only or transparent aliases.

Each stage of a chained pipeline has its own argument comparison, even when
nested stages start at the same source position. Rejecting a later stage does
not reject the earlier stage's independent evaluation effects or reuse its
shared-row comparison as evidence against that earlier stage. For example, if
`input |> stage(callback)` is accepted and requires `fs`, appending a rejected
`|> consume(wrapper)` preserves `fs` without adding that consumer's `net`.
Binding the first stage's result to a local before the second stage preserves
the same effect requirements.

Callbacks nested in the parameter or result of another monomorphic function
follow this boundary too. Function inputs remain contravariant and results
covariant at every nesting depth. Acceptance at one callable position does not
widen the effect bound at another position. A rejected
higher-order callback reports the ordinary argument mismatch, not a compiler
failure; widening only its returned callback's effect bound can admit the
instance. This is rank-one monomorphic callback transport, not higher-rank
polymorphism. The admission-boundary
[`JSON`](../../examples/specification/check/generic-joint-public-admission-boundaries-json/)
and [`human`](../../examples/specification/check/generic-joint-public-admission-boundaries-human/)
examples retain nested-result provenance without publishing the rejected
invocation's effects. The
[`nested-callable semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/nested_callable_orbits.rs)
also check widening, independent effects, collateral recovery, and local
completion in both declaration orders.

Admitted same-type numeric arithmetic and supported refined or inline `Result`
propagation retain the enclosing invocation's effects. Semantic annotation rejection and
violations of an outer deferred computation's restrictions do not retain those
effects or provisional local completion. They still retain independent
argument-evaluation effects and effects from a later valid call. The
context-admission
[`JSON`](../../examples/specification/check/generic-joint-public-admission-contexts-json/)
and [`human`](../../examples/specification/check/generic-joint-public-admission-contexts-human/)
examples distinguish these outcomes through private wrappers for declarations,
public aliases, and transparent local aliases.

The [numeric operand rules](types.md#operators-and-diagnostics)
distinguish a fixed explicit instance from an omitted ordinary call selected by
the operator's context. An accepted fixed instance with the same numeric type
as its peer retains its concrete effects and inferred callback row, including
when returned from a `begin` block. In
contrast, if a `Float` operand context selects an ordinary generic instance
whose argument is incompatible, neither that invocation nor an enclosing
consumer contributes invocation effects. Independent argument evaluation and
later valid calls still contribute their effects. An independently known
`Float` shape supplies context to the sibling operand even when its producing
call is rejected; it does not authorize either invocation's effects. The
numeric-operand
[`JSON`](../../examples/specification/check/generic-joint-public-numeric-operand-calls-json/)
and [`human`](../../examples/specification/check/generic-joint-public-numeric-operand-calls-human/)
examples observe these distinctions through private wrappers. The
[`numeric-operand semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/numeric_operand_calls.rs)
also check preservation of inferred callback rows.

These effect distinctions also apply when the `Float` operand comes from legal
`Result` propagation with `?` or from an explicit call through a transparent
scheme created inside an operand block. A wrong value-argument count does not
erase a valid explicit result shape, but the rejected producer contributes no
invocation effects. Source-order local completion from a block prefix can
establish the tail's numeric context. Active match refinements of immutable
fields and module values apply to those prefix calls, including reads through
transparent aliases. The refinements remain local to the arm. Discovering that
context does not commit completion or invocation effects. If the enclosing call
is rejected, a later valid call can complete the local with another type.
Earlier accepted calls retain their effects. A rejected prefix call cannot
supply tentative completion that changes the sibling operand's acceptance or
effects. This also applies to monomorphic declarations and local callables,
including calls with a wrong value-argument count. Neither the rejected prefix
nor its rejected consumer contributes invocation effects. Independent argument
evaluation and a later accepted prefix call still contribute their own effects.
A legal replacement of an already `defer`-captured binding also preserves the
prefix's numeric context. If that context rejects a sibling omitted ordinary
call, neither the sibling nor the enclosing joint call contributes invocation
effects; independent argument evaluation still does. The captured-prefix
[`JSON`](../../examples/specification/check/generic-joint-public-numeric-defer-json/)
and [`human`](../../examples/specification/check/generic-joint-public-numeric-defer-human/)
examples distinguish that rejection from a valid explicit ordinary instance.
The scoped-prefix
[`JSON`](../../examples/specification/check/generic-joint-public-scoped-prefixes-json/)
and [`human`](../../examples/specification/check/generic-joint-public-scoped-prefixes-human/)
examples distinguish these outcomes from accepted explicit-call controls. The
numeric-shape
[`JSON`](../../examples/specification/check/generic-joint-public-numeric-shapes-json/)
and [`human`](../../examples/specification/check/generic-joint-public-numeric-shapes-human/)
examples observe these requirements through private wrappers, alongside accepted
explicit-call controls. The
[`numeric-shape semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/numeric_shape_evidence.rs)
also check retained call instances and independent later completion.
A type-changing recursive prefix follows the same effect separation under the
[recursive-group type rules](types.md#explicit-generic-direct-calls), including
through public and transparent local schemes. The
[`recursive-prefix semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/numeric_recursive_prefix.rs)
check preserved argument-evaluation and accepted sibling-invocation effects in
both operand orders, without a checked instance for the rejected recursive call.
These requirements also apply to `if` and `match` numeric peers inside
`defer`, including a match that obtains its numeric result from a fresh pattern
binding. A branch's known `Float` result can reject an omitted ordinary sibling
call without admitting that call or its enclosing consumer. Independent
argument-evaluation effects remain, and a later accepted call can complete the
same local with another type. An accepted explicit-instance sibling retains
its invocation effects.

Known numeric context also applies inside a block prefix's nested arithmetic,
negation, or comparison under the
[type rules](types.md#explicit-types-with-an-inferred-effect-row).
An accepted prefix can establish a `Float` context that rejects a later omitted
ordinary sibling call. Neither that sibling nor the enclosing consumer then
contributes invocation effects. Conversely, if the numeric context rejects a
prefix argument, that prefix supplies no tentative local completion to later
statements. A later accepted call in the operand block still contributes its
invocation effects, even though the earlier failure rejects the enclosing
consumer. The contextual-prefix
[`JSON`](../../examples/specification/check/generic-joint-public-contextual-prefix-json/)
and [`human`](../../examples/specification/check/generic-joint-public-contextual-prefix-human/)
examples distinguish these outcomes from accepted explicit-instance controls
and retain independent argument-evaluation effects in each rejected case.
The structured-peer
[`JSON`](../../examples/specification/check/generic-joint-public-structured-peers-json/)
and [`human`](../../examples/specification/check/generic-joint-public-structured-peers-human/)
examples observe the same effects when the known numeric result is nested
inside other expression forms.

Legal lexical bindings do not remove invocation effects. Constructor payload
locals, including nested record and constructor patterns, retain their types
for subsequent argument reads. A legal replacement of a `defer`-captured
binding preserves the deferred reference's old identity and later reads' new
identity. Neither operation rejects an otherwise valid call. Ordinary duplicate
bindings remain errors; replacing the captured binding does not grant permission
to replace the new, uncaptured binding again. The binding-admission
[`JSON`](../../examples/specification/check/generic-joint-public-admission-bindings-json/)
and [`human`](../../examples/specification/check/generic-joint-public-admission-bindings-human/)
examples observe the retained invocation-effect requirements through direct,
public-alias, and transparent local-alias calls.

Conversely, accepted module-data reads and top-level `match` literal-pattern
recovery retain invocation effects. That match recovery does not permit literals
in `let` patterns, including inside records or constructors. Valid incomplete
monomorphic locals remain eligible for later completion; an unknown recovery
type from a failed name lookup does not make that lookup valid.
The admission-recovery
[`JSON`](../../examples/specification/check/generic-joint-public-admission-recovery-json/)
and [`human`](../../examples/specification/check/generic-joint-public-admission-recovery-human/)
examples observe both directions through private wrappers, including `fs` from
argument evaluation and a later valid `db` instance after rejection. The repaired
`let` pattern control additionally requires the accepted consumer's `net`.

A monomorphic callback transported through such an instance retains its own
concrete invocation effects; transporting the callback does not perform them,
but invoking it does. Nested ordinary generic calls and ADT constructor
payloads preserve that callback type and its invocation effects, even without
a written result context. Selecting a function value in a branch or returning
it from a block preserves the same concrete callable type; neither operation
invokes it. A monomorphic lexical factory called inside a generic argument's
block or branch retains the full callable type of its result. Calling the
factory requires its own invocation effects, not those of the returned callback;
invoking the returned callback requires that callback's effects. This distinction
also holds when a private wrapper stores the inferred callback in a local
before invoking it. A public caller of that wrapper must declare the callback's
effects; a wrapper that only transports the callback adds no invocation effects.
A pending direct-call local initializer retains concrete declaration and
argument-evaluation effects from initialization. Later completion fixes its one
monomorphic instance; it does not defer execution or perform those effects again.
A returned callback retains its invocation effects through completion and
transparent monomorphic aliases. Ordinary type completion does not infer an
effect-row substitution.
A call with value arguments incompatible with the substituted parameters does
not contribute the callee's effects.
A generic declaration selected at a
[complete monomorphic function type](types.md#generic-declarations-as-monomorphic-function-values)
retains its concrete invocation effects. An annotated local or monomorphic
callback argument can select such a value without invoking the declaration.
A private factory that only returns the selected value remains pure; a wrapper
that invokes it requires its effects, and a public caller must declare them.
An effectful declaration cannot satisfy a pure expected function type.
Selection also retains an ordinary generic callee's concrete effects when a
complete callback parameter type selects the declaration in an inferred call.
A rejected callback selection adds no callee effects; independently evaluated
arguments still contribute their own effects.
Selection does not instantiate effect-row binders or infer a joint type/row
substitution.

A [transparent local scheme alias](types.md#local-generic-function-scheme-aliases)
or [public alias chain](types.md#public-generic-function-scheme-aliases) retains
the owning declaration's concrete invocation effects. Creating a direct
or transitive alias is pure, including for a joint type/row scheme. An accepted
joint alias call requires a complete ordinary type list and substitutes its
inferred row into callback types, results, and invocation effects under the
joint-call rules above. Private wrappers infer those accepted effects; public
callers must declare them. A rejected instance contributes no callee effects
or tentative local completion, but argument-evaluation effects remain required.
The checked
[`joint alias compiler example`](../../examples/specification/check/generic-joint-local-explicit-aliases/)
and [`boundary diagnostics`](../../examples/specification/check/generic-joint-local-explicit-aliases-json/)
corroborate pure alias creation, row preservation, and rejection-state behavior.

Calling a joint declaration, public scheme alias, or transparent local alias
without its ordinary type list is a rejection, even when its ordinary and row
binders do not appear in the value signature.
The rejected call does not add the declaration's concrete effects to a private
wrapper's inferred signature. Independently evaluated arguments still contribute
their effects. For example, if the declaration requires `stdio` and the argument
requires `fs`, a wrapper containing only that rejected call infers `fs`, not
`stdio`; with a pure argument it infers neither. A later accepted explicit call
still requires the declaration's effects. Bare imports, qualified paths, module
import aliases, and source-loaded dependency exports follow the same rule,
including through transparent local aliases.
The omitted-call [`JSON`](../../examples/specification/check/generic-joint-public-omitted-effects-json/)
and [`human`](../../examples/specification/check/generic-joint-public-omitted-effects-human/)
examples check public effect requirements through private wrappers for direct
declarations and dependency re-exports, with accepted explicit calls as controls.
The [`semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint.rs)
also check resolution routes and later accepted instances after rejection.

For an ordinary-only scheme, calling an alias or invoking a monotype selected
from it requires the owning declaration's effects. Explicit and inferred alias
calls contribute these effects to private-wrapper inference only after
successful argument checking. This includes a scheme alias selected inside a
record or list argument: independent sibling arguments or the available result context can
complete the member's monomorphic function type. Sibling argument order does
not change the accepted call's effects. The aggregate transports selected
callbacks without invoking them; the call still requires the callee's own
concrete effects. A rejected callback selection or conflicting sibling bounds
add no callee effects, while independently evaluated arguments retain their own
effects. An unresolved callback is also a rejected selection, even when every
unresolved callee binder occurs in the result. A later annotation on the call
result cannot select that callback or add the rejected callee's effects. In
contrast, a result-only pending call whose arguments already pass checking
retains the callee and argument effects at initialization; later type completion
does not repeat them. This differs from an argument that is still waiting for
an omitted private return: a [provisional result type](types.md#inference-rules)
can seed rechecking, but it does not by itself admit the invocation or add its
effects. These acceptance rules apply to direct declaration calls as well as
alias calls.

A [public scheme alias](types.md#public-generic-function-scheme-aliases) or
re-export chain also retains the terminal declaration's concrete invocation
effects, including when a private terminal function omits its own `effects`
clause and those effects are inferred from its body. Creating the alias does
not invoke that body. For an ordinary-only scheme, selecting a monomorphic
function value is also inert. Accepted explicit and inferred calls through bare
imports or qualified paths require those effects. The same requirement reaches
a public caller through an inferred private wrapper, including when the wrapper first creates a transparent local
alias or selects a monomorphic function value. Re-exporting an effectful
function does not make it compatible with a pure expected function type. This
inferred-call and monotype-selection boundary requires a source-loaded
ordinary-only scheme. Joint schemes instead require complete explicit ordinary
arguments under the joint-call rules above; they do not add omitted-argument
type/row inference. The
[`semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases.rs)
check private-wrapper inference and effect compatibility. The checked
[`execution example`](../../examples/specification/run/generic-public-scheme-aliases/)
observes alias creation before argument evaluation and body effects on invocation.

An instance selected by constructor patterns on a `match` scrutinee has the
same effect requirement as an explicitly instantiated or annotated call.
Likewise, a schema `encode` input uses the schema's declared input record to
select instances in its members. A block returning either input preserves
those invocation effects. The same input context reaches calls nested in
constructor payloads, including a block returning a payload. Constructing the
outer ADT is pure, but evaluating an effectful payload call still requires that
call's concrete effects. For example, a `With(Present(42))` pattern can select
an instance inside `With(call(id, []))`; a schema field of type `List<Int>`
can select an instance in the tail of `Cons(1, call(id))`.
The input context does not come from the match
arms' result type or the schema operation's result type. A public caller of a
private wrapper must declare the selected callee's concrete effects in all
these forms. An ambiguous or unresolved pattern does not supply a concrete
instance. A rejected input does not publish tentative local completion;
independently accepted evaluated expressions still contribute their effects.
The input-context [`human`](../../examples/specification/check/generic-input-context-effects-human/)
and [`JSON`](../../examples/specification/check/generic-input-context-effects-json/)
examples check the missing effect and wrapper-call provenance. The
[`declared control`](../../examples/specification/check/generic-input-context-effects-declared/)
checks that declaring the effect admits the same calls.

A monomorphic variadic consumer supplies its element context to every supplied
variadic argument, including after a fixed parameter prefix. An accepted
ordinary instance nested in any of those arguments retains its concrete effects,
even when the consumer is pure. Calling through a monomorphic alias of the
consumer or returning the argument from `begin` does not remove those effects.
For a row-polymorphic consumer, each argument uses the admitted row substitution;
concrete effects of the nested call remain required alongside the consumer's
solved row. This does not add ordinary-type generic variadic declarations or
joint ordinary-type/effect-row instantiation. The input-context examples above
also check missing effects and acceptance for variadic consumers.

Storing an independently known monomorphic argument does not remove these
invocation effects. For example, `let n = 42` followed by `call(n)` selects
`T = Int` just as `call(42)` does; neither an argument nor a result annotation
is required to retain the callee's effects. Transparent aliases and record
pattern destructuring preserve the stored value's type. These bindings do not
introduce function schemes or generalize unresolved types. The local-binding
[`human`](../../examples/specification/check/generic-local-binding-effects-human/)
and [`JSON`](../../examples/specification/check/generic-local-binding-effects-json/)
examples check the public caller's missing-effect diagnostic and wrapper-call
provenance.

The same rule applies after a later use completes a stored monotype. For
example, `let xs = []` followed by `let fixed: Vec<Int> = xs` makes a subsequent
`call(xs)` retain the callee's invocation effects. Completion through a known
parameter or a transparent monomorphic alias has the same effect. This includes
nullary constructor values such as `None` and pending ordinary generic call
results. Completion fixes the binding's one monotype, not the function scheme;
it neither repeats initializer effects nor executes a transported callback.
A rejected call does not complete those bindings from tentative argument
constraints. The completed binding [`human`](../../examples/specification/check/generic-completed-binding-effects-human/)
and [`JSON`](../../examples/specification/check/generic-completed-binding-effects-json/)
examples check the missing public effect and private-wrapper call provenance.

Completion in the current call has the same effect requirements. If
`choose<T>(fixed: Vec<Int>, value: T) -> T` is called with `choose(xs, xs)`
after `let xs = []`, the known first parameter completes `xs` for the second
argument. The accepted instance retains `choose`'s concrete invocation effects.
Using a transparent alias of `xs` as the second argument has the same result.
An unannotated local initialized by this call retains its completed `Vec<Int>`
type; passing that local to a later generic call retains the later callee's
effects too. No extra annotation or prior completing statement is required.
The same-call completion
[`human`](../../examples/specification/check/generic-same-call-completion-effects-human/)
and [`JSON`](../../examples/specification/check/generic-same-call-completion-effects-json/)
examples check both public boundaries and wrapper-call provenance. The
[`execution example`](../../examples/specification/run/generic-same-call-completion/)
declares the required effect and observes each initializer's body exactly once.

A row-only call used as an argument supplies its solved result type during
that same completion. For example, `noisy(xs, invoke(callback))` after
`let xs = []` retains both `noisy`'s concrete invocation effects and the effects
of evaluating `invoke(callback)`. If `let id = identity` retains an ordinary
scheme, `invoke(id(callback))` has the same requirement: `id` transports the
callback without invoking it, and `invoke` calls it with its concrete effects.
This composition also works without an outer call or pending local. Annotating
`xs` or supplying complete explicit type arguments to `id` does not change the
effect requirement. A row-only function that returns the callback without
calling it preserves that callback's type but does not require its invocation
effects. A row in the argument call's returned callback is also substituted
before that value reaches the outer call. Calling an effectful transport function
also requires that function's own invocation effects, even when the row-only
callee only returns the transported callback. A rejected argument call supplies
neither a partial row/result nor tentative local completion or callee effects; independent
argument-evaluation effects remain. These are separate declaration instances,
not joint ordinary-type/effect-row inference. The row-argument
[`human`](../../examples/specification/check/generic-row-argument-effects-human/)
and [`JSON`](../../examples/specification/check/generic-row-argument-effects-json/)
examples check the missing public effect and wrapper-call provenance; the
[`declared control`](../../examples/specification/check/generic-row-argument-effects-declared/)
accepts the same call with both effects declared. The
[`nominal-effect example`](../../examples/specification/check/generic-row-callback-nominal-json/)
checks the same invocation boundary for a callback that performs a user-defined
operation: the public caller must declare that nominal effect too.

Selecting a callback-bearing record through `if` or `match` preserves the same
boundary. For a row-only callee accepting
`{call: fn(Int) -> Int effects [...E]}`, a branch returning `{call: callback}`
contributes the callback's concrete effects to the row constraints. An ordinary
instance such as `id({call: callback})` in the branch preserves that contribution
and requires any effects of `id` itself. An incomplete expected field type is
not evidence that the callback is pure. The
[type rules](types.md#inference-rules) define the branch-result join; returning
the record without invoking its callback still does not perform the callback's
effects.

A list of such records retains the same concrete callback evidence under a
partial expected element type. For example,
`invoke(begin [id({call: callback})] end)` requires `id`'s own effects and the
solved row of `invoke`. Supplying a sibling `xs` after `let xs = []` does not
change that requirement when the sibling parameter completes `xs`. Nesting the
list in a record returned by `if` or `match` also preserves both effects.
Declaring the row requires it even when the callee's body does not call the
callback. A row-free relay that only returns the list still requires the
transport's effects, but not the callback's invocation effects. The list
[`human`](../../examples/specification/check/generic-row-list-effects-human/)
and [`JSON`](../../examples/specification/check/generic-row-list-effects-json/)
examples check both effects and wrapper-call provenance. The
[`declared control`](../../examples/specification/check/generic-row-list-effects-declared/)
and [`execution example`](../../examples/specification/run/generic-row-lists/)
accept those boundaries and observe each transport once, in source order.

A performed operation supplies its declared result type during the same
completion. For example, if `Supply::supply() -> Int`, then
`noisy(xs, perform Supply::supply())` selects `T = Int` for
`noisy<T>(xs: Vec<Int>, n: T) -> T` after `let xs = []`. The call requires
both `Supply` and any concrete invocation effects of `noisy`; annotating `xs`
does not change that requirement. Direct, explicit, and monomorphic calls
follow the same rule. A block or aggregate containing the performed value
retains its type evidence and argument-evaluation effects. The perform-argument
[`human`](../../examples/specification/check/generic-perform-argument-effects-human/)
and [`JSON`](../../examples/specification/check/generic-perform-argument-effects-json/)
examples check both effects and wrapper-call provenance; the
[`declared control`](../../examples/specification/check/generic-perform-argument-effects-declared/)
accepts the same calls with both effects declared.

In the other direction, operation parameters supply their declared argument
contexts. If `Consume::take(value: Vec<Int>) -> ()`, then
`perform Consume::take(call(id, []))` can select `T = Int` for an ordinary
scheme alias `call` with parameters `fn(T) -> T` and `Vec<T>` and result
`Vec<T>`, when `id` retains `identity`'s scheme. The accepted call still requires its concrete invocation
effects through a private wrapper. Returning the argument from a block has the
same requirement. Supplying explicit type arguments or an already selected
monomorphic callback does not change it. A handler for `Consume` discharges
only that nominal effect, not an argument call's unrelated `stdio` effect.
Operation resolution retains owner, import, and visibility boundaries. A
rejected operation argument or callback selection exports no tentative local
completion or rejected callee effects; independent argument-evaluation effects
remain. The operation-context
[`human`](../../examples/specification/check/generic-perform-context-effects-human/)
and [`JSON`](../../examples/specification/check/generic-perform-context-effects-json/)
examples check missing public `stdio` and wrapper-call provenance. The
[`declared control`](../../examples/specification/check/generic-perform-context-effects-declared/)
and [`execution example`](../../examples/specification/run/generic-perform-context/)
accept the required boundary, with each argument call executing once.

Handler construction parameters provide the same complete monotype contexts.
For example, `answer(values: Vec<Int>)` selects `T = Int` in
`handle body() with answer(call(id, []))`. The handled body's result type is
not the context for the construction arguments. A block argument and a direct
declaration call select the same instance as complete explicit type arguments
or a pre-annotated local. An accepted construction can complete a shared
monomorphic local for sibling arguments, subsequent handler entries, and the
handled body. A rejected construction exports no tentative completion or
contextual instance; independently evaluated argument effects remain required.
The [ordered effect calculation](#ordered-handler-applications) distinguishes
construction admission from recovery after construction errors.
Handler owner, import, visibility, and companion access rules still apply.
The handler is not yet active while evaluating its own construction arguments,
so it does not discharge their effects. The handler-context
[`human`](../../examples/specification/check/generic-handler-context-effects-human/)
and [`JSON`](../../examples/specification/check/generic-handler-context-effects-json/)
examples check missing public effects and private-wrapper provenance; the
[`declared control`](../../examples/specification/check/generic-handler-context-effects-declared/)
accepts the same calls with `stdio` declared.

### Refused effect arguments

An argument to `perform` or to a handler construction must be admitted,
not just have the expected parameter type. If an earlier statement or one
branch of the argument contains a [refused integer divisor](types.md#constant-integer-divisor-admission),
a clean block tail or another branch can still supply type context. The
operation or construction is nevertheless refused. A later handler entry
can complete a local that the refused construction tried to complete. This
also applies when the earlier entry used the local in a nested block.
Independent argument-evaluation effects remain required. A known `Vec<Int>`
parameter can complete `noisy([])` and retain `noisy`'s effects even if a
sibling has a refused divisor. This applies to calls, `perform`, source
constructor payloads, and handler construction. In an inferred ordinary call,
an independent `Int` bound on `T` can provide that context through a
`Vec<T>` parameter. The [generic bound rules](types.md#inferred-generic-direct-calls)
explain how later arguments and independent fields can supply such a bound
without admitting the invocation.

Context from a local completion is lexical: an earlier argument can complete
`xs` for `noisy(xs)` in a later argument, including within a block. Completing
`xs` later does not retroactively admit a rejected `noisy(xs)` or add its
invocation effects. If the enclosing argument list is refused, local
completions do not escape it, including to the next handler entry. Argument
context does not admit the enclosing invocation or publish its instance or
[dependent omitted return](types.md#inference-rules).

An ordinary refused call does not contribute its invocation effects. If its
fixed written result contains a [diagnostic-only callable](types.md#constant-integer-divisor-admission),
reading that field into a local and calling it does not contribute the
callable's effects either. Its written result can still support a divisor
diagnostic. Passing a pattern binding as a required argument to an ordinary
call does not admit that call or add its invocation effects if the binding's
type comes only from a refused call's written ADT result. This holds for
patterns after a field read, `Ok` success projection, or branch join.
Independent effects from evaluating the original call's arguments remain
required.

A resolved `perform` with a refused argument still contributes its nominal
effect to static checking. It does not supply an admitted result or constrain
an omitted private return. Its written operation result can still establish
an operand type for a
[divisor diagnostic](types.md#constant-integer-divisor-admission). A refused
handler entry follows the [ordered effect calculation](#ordered-handler-applications).
A public caller must declare the effects left after that calculation. The
example in `examples/specification/check/integer-zero-divisor-argument-contexts/`
checks retained `stdio` through private wrappers without requiring the refused
ordinary call's `net` effect. The check in
`examples/specification/check/integer-zero-divisor-ordered-generic-arguments/`
observes both boundaries: a later local completion does not admit the earlier
call, whereas an independent bound still supports an argument's effect when
another slot mismatches.

A function type annotation does not admit a local callable whose initializer
was refused. For example, if `make` returns `fn(Int) -> Int`, then
`let f: fn(Int) -> Int = make(x / 0)` does not make `f(x)` supply a value to a
handler construction. The refused entry neither discharges the body's effect
nor adds its own declaration effects. An earlier admitted entry can still
remove a matching effect from the refused entry's arguments or the body.

The check in `examples/specification/check/integer-zero-divisor-effect-arguments/`
observes the divisor errors without a derived caller mismatch. The human check
in `examples/specification/check/integer-zero-divisor-handler-effects-human/`
identifies the retained argument effect's origin. The check in
`examples/specification/check/integer-zero-divisor-handler-completion/`
observes local completion by the second entry without losing the first
entry's independent argument effect.

### Schema expressions

Admitted schema expressions supply their declared result types during the
same completion. For a binary `Packet` schema with `length: UInt8`,
`noisy(xs, encode Packet from {length: 1})` selects
`T = Result<ByteChunk, EncodeError>` after `let xs = []`. The accepted call
requires `noisy`'s invocation effects whether or not `xs` has an annotation.
`decode` and format-neutral `validate` supply their own declared result types
under the same rule, including inside a block or aggregate argument. Direct,
explicit, and monomorphic calls follow the same rule as local alias calls.
Schema references retain their normal owner, import, and visibility boundaries.
A schema operand must pass the [required-input rule](types.md#inference-rules);
a clean tail or branch does not restore a refused operand. An invalid schema
input or an incompatible later argument adds no rejected callee effects and
commits no tentative local completion. Independently evaluated arguments
retain their effects. The schema-argument
[`human`](../../examples/specification/check/generic-schema-argument-effects-human/)
and [`JSON`](../../examples/specification/check/generic-schema-argument-effects-json/)
examples check the missing public effect and wrapper-call provenance. The
[`declared control`](../../examples/specification/check/generic-schema-argument-effects-declared/)
accepts the same calls with the invocation effect declared.

Completion also reaches lexical regions in later arguments of the accepted call.
For example, in `choose(xs, begin ... end)`, the first parameter's `Vec<Int>`
context completes `xs` before an unannotated initializer `let n = call(xs)`
inside the block is checked for effects. The block need not return that call
directly. Matching `Some(xs)` in the later argument supplies the same completed
payload type to `Some(n)`, including inside an arm-local block. The inner
accepted `call` requires its concrete invocation effects through a private
wrapper; no prior completing statement or explicit type argument is required.
A rejected enclosing call or callback selection exports no tentative completion
or rejected callee effects. Independently evaluated arguments retain their effects,
and arm-local bindings do not escape their region. The region-completion
[`human`](../../examples/specification/check/generic-same-call-region-effects-human/)
and [`JSON`](../../examples/specification/check/generic-same-call-region-effects-json/)
examples check missing public effects and wrapper-call provenance. The
[`execution example`](../../examples/specification/run/generic-same-call-regions/)
checks the declared-effect counterpart with each inner body running once.

Known parameter types supply the same completion for an explicit ordinary-type
call, such as `choose<Vec<Int>>(xs, begin ... end)`, and for a monomorphic
function with `Vec<Int>` parameters. Direct declarations and their local aliases
have the same effect requirements. In particular, a non-tail `let n = call(xs)`
in a later argument's block still requires `call`'s concrete effects, even when
the outer callee is pure. Rejection discards tentative completion for these call
forms too; a later independent context can still complete `xs` at another type.
The known-parameter
[`human`](../../examples/specification/check/generic-known-call-region-effects-human/)
and [`JSON`](../../examples/specification/check/generic-known-call-region-effects-json/)
examples check the public effect diagnostic and wrapper-call provenance. The
[`execution example`](../../examples/specification/run/generic-known-call-regions/)
checks the declared-effect counterpart for explicit and monomorphic calls.

[Empty dictionary completion](types.md#inference-rules) follows the same effect
rule. With `let xs = {}` and `let ys = xs`, a concrete `Dict<String, Int>`
annotation or known parameter context on either binding lets subsequent direct
or local-scheme-alias calls use that dictionary type. Such accepted calls retain
the callee's concrete invocation effects through private wrappers. A concrete
dictionary parameter or explicit type argument also supplies context directly
to a `{}` argument. Without dictionary context, `{}` remains an empty record;
an accepted generic call with that record still requires its callee's effects.
A rejected enclosing call discards tentative dictionary completion and adds no
rejected callee effects, while independently evaluated arguments retain their
own effects. The dictionary argument
[`human`](../../examples/specification/check/generic-dictionary-argument-effects-human/)
and [`JSON`](../../examples/specification/check/generic-dictionary-argument-effects-json/)
examples check the public diagnostic after completion through an alias. The
[`semantic tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/dictionary_effects.rs)
also cover direct literals, explicit type arguments, context-free records, and
rejection recovery.

A match arm uses the monomorphic payload types of its scrutinee. Thus `Some(n)`
matched against `Some(42)` supplies `n: Int` to a direct or alias call, including
inside an arm's `begin` block. The accepted call retains its concrete invocation
effects. Pattern bindings remain local to their arm; they do not replace bindings
in neighboring arms or after the match. The pattern-binding
[`human`](../../examples/specification/check/generic-pattern-binding-effects-human/)
and [`JSON`](../../examples/specification/check/generic-pattern-binding-effects-json/)
examples check the same public effect boundary. Declaring `stdio` on the public
caller satisfies that boundary in both examples. Payload types use the resolved
ADT owner and its instantiated arguments, including for a scrutinee supplied by
a parameter; an unrelated same-named ADT in another module does not change the
call's instance or effects. The
[`binding inference tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/binding_effects.rs)
corroborate stored initializer types, direct and alias calls, arm-scope
restoration, and module-owned payload types.

A complete callee parameter type also supplies the result context of an
argument's `begin` block or `if` branches. For example, passing a block ending
in `call(id, argument())` to a `Vec<Int>` parameter selects the inner callback
just as passing `call(id, argument())` directly does. The accepted
inner call retains its invocation effects; the block transports a monomorphic
result, not a function scheme. Conversely, a nested call whose callback remains
unselected cannot authorize an outer callee's effects merely because its
written result is a fixed type such as `Int`. Explicitly completing that inner
selection restores the accepted inner and outer calls' effects. Independently
evaluated arguments retain their effects in either case. The argument-region
[`human`](../../examples/specification/check/generic-callback-region-effects-human/)
and [`JSON`](../../examples/specification/check/generic-callback-region-effects-json/)
examples check contextual selection across those lexical regions; the nested-call
[`human`](../../examples/specification/check/generic-callback-nested-effects-human/)
and [`JSON`](../../examples/specification/check/generic-callback-nested-effects-json/)
examples distinguish rejected calls from explicit selection, including public
boundary diagnostics and wrapper-call provenance.

Pipelines use the same contextual selection as ordinary calls. The piped
expression receives the first parameter's context, and written arguments
receive the remaining contexts, including through `begin` and `if`. An accepted
inner call retains its concrete effects in either position. A list whose
elements independently determine its type also permits accepted callee effects
without a written annotation; explicit type arguments and inferred list types
have the same effect requirements. An empty list still needs an element context.

A rejected call remains rejected inside a branch or a block initializer even
when another branch or the block's tail has a concrete type. Neither the inner
nor the enclosing generic call contributes callee effects. Independently
evaluated argument effects remain required, and later independent scheme uses
and pending-local completion remain available. Explicitly selecting the inner
callback restores the accepted calls' effects. The argument-context
[`human`](../../examples/specification/check/generic-argument-context-effects-human/)
and [`JSON`](../../examples/specification/check/generic-argument-context-effects-json/)
examples check these distinctions and public wrapper-call provenance. The
[`scoped inference tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/fallback_acceptance.rs)
corroborate non-tail rejection and state preservation as well as list inference.

The
[`local-alias semantic tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases.rs)
check private factories, invocation wrappers, contextual callback selection,
and rejected-call effect preservation. The checked
[`execution example`](../../examples/specification/run/generic-local-scheme-aliases/)
observes alias creation before body effects and left-to-right argument effects.
The aggregate-selection
[`human`](../../examples/specification/check/generic-local-scheme-aggregate-effects-human/)
and [`JSON`](../../examples/specification/check/generic-local-scheme-aggregate-effects-json/)
companions check the public effect requirement and private-wrapper provenance
when a sibling completes a callback member's type. The callback-rejection
[`human`](../../examples/specification/check/generic-scheme-callback-effect-rejection-human/)
and [`JSON`](../../examples/specification/check/generic-scheme-callback-effect-rejection-json/)
companions distinguish an ambiguous callback from a selected callback through
private wrappers: the former retains only independent argument effects, while
the latter also requires the callee's effects. The
[`callback effect tests`](../../crates/veln-sema/src/tests/generic_local_scheme_aliases/callback_effect_acceptance.rs)
also check that valid result-only pending initializers retain both sets of
effects and that rejected selections publish no tentative instances.

The [explicit](types.md#explicit-generic-direct-calls),
[inferred](types.md#inferred-generic-direct-calls), and
[monotype selection](types.md#generic-declarations-as-monomorphic-function-values)
type rules define the supported ordinary instantiation boundary. The checked
[`human`](../../examples/specification/check/generic-inferred-private-callback-effects-human/)
and [`JSON`](../../examples/specification/check/generic-inferred-private-callback-effects-json/)
diagnostics corroborate the private-wrapper distinction for both call forms.
The branch-selected callback
[`human`](../../examples/specification/check/generic-inferred-branch-callback-effects-human/)
and [`JSON`](../../examples/specification/check/generic-inferred-branch-callback-effects-json/)
companions check that the same distinction and wrapper-call provenance hold
when a branch selects a function name rather than an annotated local. The
lexical-factory
[`human`](../../examples/specification/check/generic-inferred-lexical-call-effects-human/)
and [`JSON`](../../examples/specification/check/generic-inferred-lexical-call-effects-json/)
companions compare inferred, explicit, typed-local, and ordinary-call forms,
including a pure transport-only control. The
[`pending-local semantic tests`](../../crates/veln-sema/src/tests/generic_inferred_direct_calls/pending_local.rs)
check declaration, argument, and returned-callback effects through completion
and a private wrapper. The
[`pending-local execution example`](../../examples/specification/run/generic-pending-local-completion/)
observes initializer effects before later completing contexts and callback
effects only on invocation. The
[`monotype-selection semantic tests`](../../crates/veln-sema/src/tests/generic_monotype_function_values.rs)
check pure factories, private invocation wrappers, and effect compatibility;
the checked [`execution example`](../../examples/specification/run/generic-monotype-function-values/)
observes value creation before an effectful body runs on invocation. The
contextual-callback [`human`](../../examples/specification/check/generic-monotype-callback-effects-human/)
and [`JSON`](../../examples/specification/check/generic-monotype-callback-effects-json/)
companions check the public effect boundary and wrapper-call provenance for
inferred, parenthesized, explicit, and typed-local argument forms.

One user-defined function declaration may bind one effect row. An effect-only
declaration uses `<effect E>`. When ordinary type binders are present, the
effect binder is the final entry, as in `<T, effect E>`. The
[source-surface specification](source-surface.md#function-declaration-binders)
owns the accepted declaration-list forms. A declaration with both binder kinds
supports a complete explicit ordinary type list and an inferred row under the
[explicit joint-call rules](types.md#explicit-types-with-an-inferred-effect-row).
A [transparent local scheme alias](types.md#local-generic-function-scheme-aliases)
also retains both binder lists for a fixed-arity source-loaded declaration and
supports calls with the complete explicit ordinary type list and an inferred
row. [Public aliases](types.md#public-generic-function-scheme-aliases) retain
these same binders and accept the same complete explicit ordinary lists.
Omitted joint ordinary arguments remain unsupported. The bound row may appear as the final
`...E` entry in that function's declared effect set and in nested function type
effect sets inside the function signature. An unbound row tail, more than one
row tail in one effect set, or a row tail before a later effect entry is
rejected. When a row-polymorphic function is called, argument compatibility
determines one substitution for `E` across all nested occurrences in the call
signature. The
[type compatibility rules](types.md#compatibility-and-limits) define the
structural constraint directions, least-set solution, retained rigid enclosing
row tails, and rejected bounds. The finite solver's
[Lean least-solution proof](typing/proofs/Rows.lean) assumes already-derived
bounds and proves when they admit a solution. A call with no lower bound uses
an empty substitution, including when the row occurs only in the result type. An
accepted call instantiates both its result and its effects, then unions the row
with concrete effects written beside `...E`. An accepted call keeps that
instantiated row when another argument is a prefix, `perform`, or pipeline
expression, or an accepted schema `decode`, `encode`, or `validate` expression.
A pipeline into a row-polymorphic call contributes its left expression as the
first argument before the row is solved. The performed effect also contributes
through the ordinary expression-effect rule. A rejected call exposes neither
the tentative result row nor its effects, including through a local function
binding, an incompatible operator operand, an invalid `if` condition or branch,
a value propagated with `?`, or a constructor payload whose fixed field is
incompatible beside a row-bearing field. Public boundary diagnostics for a
fully concrete accepted call use the concrete instantiated effects. The checked
[`argument-consistency`](../../examples/specification/check/effect-row-call-argument-consistency/),
[`constructor-record`](../../examples/specification/check/effect-row-call-constructor-record-payload/),
and
[`schema-argument`](../../examples/specification/check/effect-row-call-schema-arguments/)
cases cover those accepted-expression and rejection boundaries.

Context-free aggregation of function types does not solve a row tail as a call
substitution. When every contributed function effect set is concrete, type
inference can form their set union. If any contributed effect set contains a
row tail, every contributed effect set must be identical for the structural
function join to resolve. Inference preserves that exact set and does not
synthesize a row-bearing set from different contributions. The
[bounded join and meet rules](types.md#bounded-joins-and-meets) define the remaining
bounded join and meet behavior.

Source modules may also declare nominal operation effects with `effect Name`
or `pub effect Name`. Each operation declares ordinary parameter types and one
result type. Effect-operation parameter and result annotations and handler
context parameter annotations use the same variant-refinement validity rules
as other type positions. An ineligible base reports its base failure. A union
whose successfully instantiated alternatives have different resolved ADT
identities or canonical generic arguments reports `type.variant_union_base`.
If one operation parameter or result has either failure, every parameter and
the result of that operation is unknown to
`perform` expressions and handler clauses. If one handler context parameter
has either failure, every context parameter is unknown in handler clauses and
at handler application sites. These boundaries preserve independently
provable declaration diagnostics and suppress mismatches derived only from a
sibling annotation, as specified by [Types](types.md#compatibility-and-limits)
and the
[diagnostic contract](diagnostics-json.md#diagnostic-families). The effect name
is owned by its module. Same-module declarations may use the short name in
`effects [...]` lists and `perform` expressions. Imported declarations may use
an exact written module path or an eligible local import qualifier. For
example, both `transport::DuplexStream` after `use transport` and
`wire::DuplexStream` after `use transport as wire` retain the
`std::transport::DuplexStream` identity. An explicitly aliased import supplies
no bare effect candidate or implicit `transport` qualifier. The
[name-resolution contract](name-resolution.md#explicit-import-aliases) owns
exact-path precedence, qualifier collisions, and import quarantine. Function
type annotations use the same effect-list spelling. Unknown nominal effects in
function type annotations are rejected at the effect path inside the
annotation.
A function type nested in a module `let` annotation receives the same label
validation. A module value has no effect row binder, so a row tail in that
annotation reports `effect.row_unbound`; an unknown label reports
`effect.unknown`.
Nominal labels in declaration effect lists and function type annotations
resolve through the imports owned by that declaration's package and module.
Same-spelled modules in different packages may therefore bind the same local
qualifier to distinct nominal effects. Parameter, result, and local-binding
annotations retain the selected package identity through checking and
lowering, independent of source loading order.
Nominal effect paths that use an import with an invalid module path segment or
invalid explicit alias follow that name-resolution quarantine boundary. One
visible public effect export can suppress the derivative `effect.unknown`
diagnostic, but private targets, wrong-kind targets, missing targets, and
missing modules remain independently reported.

`perform E::operation(arguments)` resolves `E` as a nominal effect and resolves
`operation` in that effect declaration. The checker validates the argument
count and types against the declared operation parameters
([`synth_perform`, `perform_result`](typing/README.md#effect-operation-calls)). A wrong count
reports `core.call_arity_mismatch` at the perform expression, with expected and
actual counts in `details.facts` and the operation declaration in `related`.
The argument-error
[`human`](../../examples/specification/check/generic-perform-argument-errors-human/)
and [`JSON`](../../examples/specification/check/generic-perform-argument-errors-json/)
examples check these failures without admitting the enclosing callee's effects
or committing tentative local completion. The expression type is
the declared operation result type. The expression contributes the nominal
effect to the containing function's inferred effect set. A public function must
declare each non-empty inferred effect; a pure public declaration omits its
effect clause. Private functions use the existing private effect inference
rule. Duplicate operation declarations are reported at the duplicate
operation name span and include the first declaration as related context. An
unknown operation is reported at the operation name span. An unknown performed
effect is reported at the performed effect path. Runnable `veln run` and
`veln test` entry boundaries reject a retained user-defined effect before JVM
execution, including effects inferred for a private run entry. Exported
library functions may retain user-defined effects in their signatures.

The runnable-entry gate checks the selected declaration's own retained effects,
not another declaration in an imported source. A dependency's unrelated user
effect cannot block a host-only entry, and a host-only dependency cannot hide a
user effect still retained by the entry.

When a `.test.veln` companion writes an explicit `use` for its exact target,
the same qualified target path can name a private target nominal effect in
`perform`, declaration effect lists, function type annotation effect lists,
companion-local handler `for` targets, and declared handler effect lists.
The permission is exact and
non-transitive. Bare names, missing imports, wrong-target companions,
`_test.veln` integration modules, and external packages do not receive this
private effect access.

### Ordered handler applications

Lexical handlers provide all operations of one nominal effect for the dynamic
evaluation of a handled expression or block. The short
`handle Body with Handler(arguments)` form applies one handler. The terminated
forms apply an ordered, nonempty list. The first listed entry is outermost and
the last entry is innermost. A handler
declaration names context parameters, the handled effect, an optional
`effects [...]` list, and one operation clause per handled operation. An
operation clause binds the operation arguments and evaluates an ordinary
expression. Handler context parameters are in lexical scope for each clause.
The [executable local read rule `synth_local`](typing/README.md#observing-a-checked-function-body)
compares context and operation argument reads by their selected declaration.
A handler declaration is rejected when an operation clause is missing,
repeated, names an operation absent from the handled effect, binds the wrong
number of operation parameters, or repeats a clause binding. A clause body
must [return the operation result type (`check_synth`)](typing/README.md#local-expression-certificates)
and must not retain the handled effect.
A public handler must declare every other effect retained by its clauses. A
private handler infers retained effects from its clauses. Declared handler
effect lists are canonical, unordered, and duplicate-free.
Handler paths may use the same exact written paths and explicit import
qualifiers as effect paths. A selected imported handler keeps its declaration
module as the lookup scope for private functions called by its operation
clauses; the local qualifier does not become runtime identity. An import selects
effects and handlers from both the target module and target package. An effect
or handler in a same-spelled module owned by another package is not a candidate
and cannot replace a missing declaration in the selected package. Effect
inference, handler discharge, and private handler dependency inference retain
that selected package identity; a namesake effect or private dependency from
another package does not enter the inferred effect set. A path that
uses an import with an invalid module path segment or invalid explicit alias
follows the same name-resolution quarantine boundary: one visible public
handler export can suppress the derivative `handler.unknown` diagnostic, but
private targets, wrong-kind targets, missing targets, and missing modules remain
independently reported.

A handler application must supply exactly the declared number of construction
arguments. A wrong count reports `core.call_arity_mismatch` at the handler path,
with the handler declaration in a related note. The argument-error
[`human`](../../examples/specification/check/generic-handler-argument-errors-human/)
and [`JSON`](../../examples/specification/check/generic-handler-argument-errors-json/)
examples check this rejection without exporting a contextual instance.

For a list, let `A_i` be the effects retained from entry `i`'s context
arguments. For a resolved handler, `M_i` contains its handled effect and
`D_i` contains its handler declaration effects. A supplied argument is
required here if its position corresponds to a declared construction
parameter. Compute the sets for static checking as follows:

| Construction outcome | Handled-effect mask `M_i` and declaration effects `D_i` |
| --- | --- |
| Handler lookup fails | Both sets are empty. |
| A required argument is refused because of a constant zero divisor | Both sets are empty, even if the argument count is also wrong. |
| The handler resolves and no required argument has that refusal | Retain both sets, including after an ordinary arity or type error or a divisor refusal confined to surplus arguments. |

Retaining these sets does not admit a rejected construction. A surplus
expression has no parameter context of its own. Its diagnostics and
independent evaluation effects still contribute to checking. A required
argument can contain a refused divisor inside an unresolved call (with or
without explicit type arguments) or a generic call that does not support
omitting its type arguments. Even without parameter context for the inner
call, the refusal removes the mask and declaration effects, including when
checked through a private wrapper. For example, `answer(unknown<Int>(x / 0))`
leaves the handled effect required and does not add `answer`'s declaration
effects. With `x / 1` instead, or with that refused call in a surplus
position, the resolved handler's mask and declaration effects remain. The
inner lookup error remains in all three cases.

If a required argument has a refused divisor, its refusal does not discard
parameter context for [independent argument effects](#refused-effect-arguments),
even when the argument count is also wrong. Later arguments, including surplus
ones, can use a local completed by an earlier argument in that list. A divisor
refusal in either a required or a surplus argument prevents construction and
does not publish tentative local types outside the argument list. The human
check in
`examples/specification/check/integer-zero-divisor-handler-recovery-context-human/`
contrasts an ordinary type mismatch with required and surplus divisor
refusals, both directly and through a private wrapper.
The semantic tests in
`crates/veln-sema/src/tests/integer_divisor_recovery/handler_arity_completion.rs`
also check a refused required input with wrong arity, including a surplus
argument that uses a completion from an earlier argument. These divisor rules
do not specify how either check selects contextual argument effects during
ordinary type-error recovery.

Starting with the body effects `R_(n+1)`, the remaining effects are `R_1`,
where `R_i = A_i union (R_(i+1) minus M_i) union D_i`. An earlier entry can
still discharge matching effects in a refused entry's arguments. No entry
discharges its own argument effects.
For an already admitted call or `perform` within the handled body, only the
body-removal part applies to that invocation's contribution. This includes
an invocation in the scrutinee or arm body of a `match` inside a resolved
handled body. The operation
certificate starts from the declared row (`synth_perform`, `perform_result`). The invocation-attributed
[residual row (`residual_empty`, `residual_covered`, `residual_needed`)](typing/README.md#fixed-calls-inside-a-resolved-handler-body)
does not include effects contributed by handler construction or declarations.
Outside a handler, ordinary admitted calls do not discharge the effects of
accepted arguments. The [`perform_result` certificate](typing/README.md#effect-operation-calls)
compares the nominal operation contribution along such argument paths, not
through a rejected transaction or a pipeline.
For an operation directly used as a construction argument, only the masks
`M_i` of enclosing handled-body scopes and strictly earlier entries of the
same list can reduce its contribution. A static mask does not by itself imply
that construction was admitted. Neither the entry taking that argument nor a
later entry removes the operation's effect. The
[`perform_result` comparison](typing/README.md#effect-operation-calls) checks
this contribution for supported admitted construction paths. The executable
comparison also checks the closed retained row for resolved subtrees. A
selected nongeneric source variant
with no payload contributes the empty row in the
[`synth_source_constructor` comparison](typing/README.md#ordered-handler-applications).
An immutable parameter read contributes
no effects; the [`synth_local` comparison](typing/README.md#ordered-handler-applications)
uses its written declaration, or the independently derived type of an
unannotated initializer earlier in the same modeled block or function body.
The read adds no effect from that initializer. This comparison excludes match arms and
deferred computations.
For a supported `if`/`else` subtree,
[`handler_conditional`](typing/README.md#ordered-handler-applications)
combines the static requirements of the condition and both branches before
discharging the handled effect. The application rules
([`handler_context_arguments`, `handle_preserves_result`, `handler_row_entry`,
`handler_row_body`](typing/README.md#ordered-handler-applications))
compare that discharge. For an inner application,
[`residual_empty`, `residual_covered`, and `residual_needed`](typing/README.md#ordered-handler-applications)
remove labels handled by a statically known enclosing application. The rule reduces
to the single-handler rule for one entry. The checked
[`multiple-handler-retained-effect-order`](../../examples/specification/check/multiple-handler-retained-effect-order/)
case compares flat lists with nested single-handler expressions at public-body
and inferred-private-helper call boundaries. It covers an outer entry
discharging an inner handler dependency, the reversed order retaining that
dependency, and an outer entry retaining its own argument effect.

For an application that passes static checking, the runtime evaluates entries
from first to last. It evaluates each entry's arguments once from left to
right before entering that handler, then evaluates the next entry. All
entries are active for the body. Repeated effects are allowed, and the last
matching entry shadows earlier entries during the body.
The handled block has the binding, result, and cleanup boundary of
`begin Body end`; its bindings are unavailable to handler arguments and to
code after the expression. Both body forms preserve the body's result type and
value. Handling is deep for calls made during the body. Handler state is
lexical to the current task. Task
creation expressions expose their job effect rows at the call expression, so a
lexical handler around the task creation expression can discharge a handled
nominal job effect before the runnable entry boundary is checked.

Postfix `?` propagation and contract or runtime failure restore handler frames
as they leave handled
expressions. A cleanup registered inside a handled expression runs before that
expression's handler frame is restored. If cleanup registered outside an inner
handled expression performs the same effect, the cleanup observes the outer
handler. If a later entry's context exits through `?` propagation or an abrupt
failure, every earlier frame entered for that list is restored. No later entry
context or handled body runs, and the surrounding handler is active after the
list unwinds. Cleanup registrations and handler frames unwind in reverse
lexical nesting order. If restoring a handler frame fails while `?` is
propagating an ordinary `Err` result, the cleanup failure interrupts that result
propagation; enclosing cleanup registrations and handler frames still unwind.
Cleanup failure precedence and task-cancellation behavior are specified by
[execution.md](execution.md#runtime-readiness-and-host-boundaries).
When a child task is created inside an ordered handler list, it inherits every
active frame in the same outermost-first order. Operations for distinct nominal
effects can reach both an inherited outer frame and an inherited inner frame;
when frames handle the same effect, the inherited innermost frame remains the
dispatch target. A handler installed only by the child shadows matching
inherited frames until cancellation unwinds the child scope. Cleanup
registered inside the child-local handled body observes that local frame.
After the local frame is restored, cleanup registered outside it can still
reach both distinct inherited frames and observes the inherited innermost
frame for the repeated effect. The parent retains its own active frame, and
leaving the parent list restores the handler that surrounded the list. The
checked
[`multiple-handler-child-cancellation-restoration`](../../examples/specification/test/multiple-handler-child-cancellation-restoration/)
case compares these observations with nested single-handler expressions. The
JVM effect-injection checks also expose the child's shadowed repeated-effect
frame after withdrawing only the child's inherited innermost frame. The child
then dispatches to the inherited outer frame while the parent continues to
dispatch to its innermost frame.

Effects in a direct conditional body, a `begin` body, and every deferred
computation contribute to the
enclosing function, test, or handler operation clause. `defer Expr` infers the
same effects as a deferred block containing that expression; those effects
occur at cleanup, not registration. A cleanup-region boundary does not
discharge or hide an effect. The [`perform_result` comparison](typing/README.md#effect-operation-calls)
checks this contribution for a direct accepted argument of an ordinary
selected call in a deferred computation outside a handler. The executable
comparison for a supported handled block uses [`handler_block_union`, `handler_block_result`, `handler_block_statement`,
and `handler_block_empty`](typing/README.md#ordered-handler-applications).
Each selected conditional body is such a boundary:
its deferred operations run after evaluating its result and before subsequent
outer work. Non-selected branches register nothing, although all branch bodies
participate in static effect inference. An inner handled expression restores
its handler before subsequent branch lines and branch cleanup; a handler
surrounding the conditional stays active throughout branch cleanup. A `begin` used as a handler operation clause
expression therefore contributes both its direct effects and
the effects of calls made from its body and deferred blocks to that handler's
retained effect set.

The exported standard `observe` module declares the public nominal
`observe::Observe` effect. Handling a body with `observe::noop()` removes that
effect without adding another effect. Handling it with
`observe::recording(recording)` removes `observe::Observe` and adds `time` and
`concurrency` from the handler clauses. Handling it with
`observe::production(policy)` removes `observe::Observe` and adds
`concurrency`; constructing the policy and reading its health snapshot also
require `concurrency`. Handling with `observe::json_lines(exporter)` removes
`observe::Observe` and adds `time` and `concurrency`. Its host write boundary
uses real configured destinations unless a scoped
`host_effects::ObservationExporter` handler is installed by test support; no
environment variable or system property selects that substitution.
`observe::new_buffered_json_lines` adds `concurrency` and creates a worker that
inherits the active observation-exporter adapter. Direct admission of buffered
observations and spans adds `time` and `concurrency`; buffered health and
shutdown add `concurrency`. Concurrent shutdown callers join one shared
transition. Cancellation of a caller that is waiting for that transition
preserves the caller's cancellation and interrupts the shared transition, as
specified by
[standard-library observability](standard-library-observability.md#buffered-json-lines-export).
Handling with
`observe::buffered_json_lines(exporter)` removes
`observe::Observe` and adds `time` and `concurrency`. The inherited adapter
remains attached to the worker after the constructing handler scope exits. The
`trace::in_span<effect E>` helper
retains `observe::Observe` together with the effect row `E` of its callback
until an enclosing handler discharges the observation effect. The
[standard-library observability specification](standard-library-observability.md)
defines the operations, recording behavior, and scoped span lifecycle.

The exported standard `transport` module declares this public nominal effect:

```veln
pub effect DuplexStream
	read_chunk() -> Result<Option<ByteChunk>, net::NetError>
	write_chunks(chunks: List<ByteChunk>) -> Result<(), net::NetError>
end
```

The exported `transport::net` module declares
`net_stream(stream: net::Stream)` as a public lexical handler for
`transport::DuplexStream`. Handling a body with `transport::net::net_stream`
removes `std::transport::DuplexStream` from the inferred effect set and adds
`std::net::IO` from the handler clauses. A public function
that performs a duplex-stream operation without a handler must declare the
duplex-stream effect. A public function that wraps that body with the
`net_stream` handler must declare `net::IO` and does not retain the handled
duplex-stream effect.
`http2::connection::drive_server` and `http2::connection::drive_client` expose
only `std::transport::DuplexStream`; handling either driver with `net_stream`
therefore replaces that nominal effect with `std::net::IO` and does not expose
HTTP/2-internal effects.
`http2::connection::drive_server_application<effect E>` exposes
`std::transport::DuplexStream` plus the effect row of its application
callback. The callback type is
`fn(Http2ApplicationEvent) -> Result<List<Http2ApplicationAction>, String>
effects [...E]`, and the driver requires
`[std::transport::DuplexStream, ...E]`. Handling that driver with
`transport::net::net_stream` removes only the duplex-stream effect and leaves
callback effects such as `db` on the handled expression.

`http2::connection::serve_tcp<effect E>` composes this driver with listener,
stream, and task ownership. Its public effect set is
`[std::net::IO, concurrency, ...E]`. Each spawned connection task inherits the
caller's active `std::net::IO` handler. Its internal
`transport::net::net_stream` handler removes only
`std::transport::DuplexStream`; it does not remove the inherited network
effect or a callback effect. The [HTTP/2 specification](http2.md#connection-drivers-and-services)
defines the service result and cleanup behavior.

`http2::connection::request_endpoint_sequence<effect E>` has the same public
effect set, `[std::net::IO, concurrency, ...E]`, for the TCP client. Its
spawned request tasks inherit the active `std::net::IO` handler. Their
`transport::net::net_stream` handlers adapt owned streams without
installing a host provider or consuming callback effects.
`http2::connection::request_endpoint_sequence_tcp<effect E>` installs
`net::system()` around that service. Its public effect set is
`[net, time, concurrency, ...E]`; the handler removes `std::net::IO`, exposes
the two host effects, and leaves task and callback effects unchanged.

## Stdio Calls

The implemented compiler-known stdio calls are registered in the standard
symbol table. The current stdio entries are:

```veln
stdio::print(text: String) -> () effects [stdio]
stdio::println(text: String) -> () effects [stdio]
stdio::eprint(text: String) -> () effects [stdio]
stdio::eprintln(text: String) -> () effects [stdio]
```

The [rules `runtime_stdio_print`, `runtime_stdio_println`,
`runtime_stdio_eprint` and `runtime_stdio_eprintln`](typing/README.md#fixed-stdio-invocations)
check direct invocation against these signatures. Direct calls to these
functions infer the `stdio` effect. Function signatures
also carry effects inferred from their bodies, so a public function or test that
calls a private helper whose body reaches `stdio` must declare `stdio` even when
the helper omitted its own `effects` clause. Pure public functions and tests
omit the clause; an explicit empty declaration is rejected. Function-body effect inference
follows direct bare function calls and `use` alias qualified function calls
until a fixed point. Public function aliases carry the referenced function's
signature and effects. Calls through a local binding with a function type infer
the effects written in that function type.
Calls to the exported `std::net` facade through an explicit `net` import
contribute the declared nominal `net::IO` effect. The compiler does not supply
a source-less `net::` fallback.

## File System Calls

The explicitly imported standard `fs` module also declares nominal
`fs::Host`, `fs::Read`, and `fs::Mutate` effects for the static filesystem IO
prototype. Those names and their capability operands are specified by
[Standard-library filesystem and byte IO](standard-library-filesystem-io.md).
They do not replace the compiler-known calls below. The prototype supports
bounded five-family provider registration and projection through the required
active operation handlers. Its namespace factories capture active `fs::Read`
and, for mutable tokens, `fs::Mutate` handlers without invoking them. It also
exposes the `std` package's compiler-backed
`io_provider::state` and `io_provider::update`; both contribute only
`concurrency`, and `update` requires a pure callback. The
[`provider_state_context`, `provider_state_inferred` and `provider_update_callback` certificates](typing/README.md#standard-provider-state-allocations)
check that a refused allocation or update contributes no invocation effect.
Same-spelled declarations
owned by another package remain ordinary functions with their own declared
signatures and effect rows. Generated cancellation checkpoints inside the
standard callback remain active. A `state` call in a nominal handler operation
clause preserves the same concrete initializer and `State<T>` types through
checked core and typed IR as a call in an ordinary function body. The
[type rules](types.md#inference-rules) own the join, variance, and compatibility
contract. The standard `fs` facades dispatch operations to the handlers
captured by their opaque tokens. Sequential and positional byte IO calls do the
same through their opaque capabilities with two request exceptions. A negative
`io::read` or `io::read_at` maximum fails before handler dispatch. An empty
sequential `io::read` or `io::write` call validates the capability and
provider-owner state, then returns its empty success without invoking the
captured handler, as specified by the
[provider-bound dispatch contract](standard-library-filesystem-io.md#provider-bound-dispatch).
All facade calls retain their declared nominal effects for static checking,
including calls whose request is rejected before handler dispatch. A direct
`perform` keeps lexical handler selection. If its standard filesystem or byte
operand belongs to another provider, the operation returns an
`InvalidResource` outcome before either handler runs. Ordinary provider tokens
do not fall back to the host filesystem. The bounded JVM `fs::system_handler()`
path explicitly creates a rooted real-host token for bounded existing-file
read-only opens with sequential and native positional reads, and writable opens
with sequential and positional writes, including beyond-end extension, and
truncation through the captured `fs::Truncater`. A later lexical `fs::Mutate`
handler does not redirect that truncation to another provider. These remain
prototype paths; their outcomes and limits are specified by the
[filesystem and byte IO runtime prototype](standard-library-filesystem-io.md#provider-bound-dispatch).
Leaving an `io_provider::scope()` handled body
closes its provider owner before the scope invokes captured resource-close
handlers. Owner closure also rejects facade and lexical dispatch before their
providers run. Cleanup permits exact-resource slot inspection but no ordinary
dispatch through the closing owner's resources or capabilities, including
recursive close. The
[filesystem and byte IO specification](standard-library-filesystem-io.md#owner-closure-and-restricted-release)
owns the publication, restricted release, failure-retention, and remaining
cleanup limits of that boundary. The bare coarse `fs` effect remains the host
effect retained by the prototype's `fs::system_handler()` declaration.

The checker recognizes these file-system call targets through the standard
symbol table:

```veln
fs::read_to_string(path: Path) -> Result<String, FsError> effects [fs]
fs::write_string(path: Path, text: String) -> Result<(), FsError> effects [fs]
fs::exists(path: Path) -> Result<Bool, FsError> effects [fs]
fs::read_dir(path: Path) -> Result<Vec<Path>, FsError> effects [fs]
```

Direct calls to these functions infer the `fs` effect. A public function or
test that calls one of them directly or through a private helper must declare
`fs` in its `effects [...]` list.

`fs::path(text: String) -> Path` constructs a path value from host path text
without reading or writing the file system. It is pure and does not infer
`fs`. Host-invalid path text can fail at runtime. Relative paths are resolved
by the file-system operation against the current working directory.

`Path` is a source-visible named type at this boundary. Runtime path values are
backend-owned values that can be passed between implemented `fs` and `process`
calls, but assignment compatibility does not allow `String` and `Path` to cross
this boundary. The source-defined portable `path::Path` is also a distinct type;
its pure API does not replace or acquire the `fs` effect of this host boundary.
The language does not expose a public host path layout, encoding, or
normalization guarantee. See
[Standard-library Portable Paths](standard-library-paths.md) for the portable
lexical contract.

File-system calls return `Result` values instead of throwing host I/O
exceptions into Veln execution. `Ok` carries the successful value. `Err`
carries an implementation-provided `FsError` value represented by the current
runtime error text.

## Network And Time Boundary Calls

Source must import the exported network module with `use net from "std"`.
Network operations retain the nominal `net::IO` effect until a lexical handler
discharges it. The exported `net::system()` handler discharges `net::IO` and
retains the coarse host `net` and `time` effects. Its frame owns the resources
created within the handled scope and closes remaining resources before the
frame is restored. Expected host failures become typed `net::NetError` values;
failed `listen` and `connect` results retain command-diagnostic provenance
through ordinary result propagation. The complete source API and its limits
are specified by
[Standard Library Networking](standard-library-networking.md).

The compiler-known time boundary remains source-less:

```veln
time::monotonic_ms() -> Int effects [time]
time::wall_time() -> WallTime effects [time]
time::timeout_ms(milliseconds: Int) -> () effects [time]
time::deadline_after_ms(milliseconds: Int) -> Deadline effects [time]
time::deadline_at_ms(target_ms: Int) -> Deadline effects [time]
time::wait_until(deadline: Deadline) -> () effects [time]
time::cancel_owner() -> CancelOwner effects [time]
time::cancel_token_from(owner: CancelOwner) -> CancelToken effects [time]
time::cancel(owner: CancelOwner) -> () effects [time]
time::is_cancelled(token: CancelToken) -> Bool effects [time]
time::wait_until_cancellable(deadline: Deadline, token: CancelToken) -> CancellableWaitOutcome effects [time]
```

The [executable invocation rules `runtime_time_monotonic`, `runtime_time_wall`,
`runtime_time_timeout`, `runtime_time_deadline_after`, `runtime_time_deadline_at`,
`runtime_time_wait`, `runtime_time_wait_cancellable`, `runtime_time_owner`,
`runtime_time_token`, `runtime_time_cancel`, and `runtime_time_cancelled`](typing/README.md#fixed-time-invocations)
check the signatures above without executing the time operations.

These calls infer `time`. `time::wall_time` returns a normalized structural
`WallTime` record whose `unix_seconds` counts UTC seconds relative to the Unix
epoch and whose `nanosecond` is in `0..999999999`; host clock resolution and
clock correction remain observable. `Deadline` and `time::monotonic_ms` own
duration and ordering behavior.

`time::timeout_ms` waits for a relative duration; it does not create a
`Deadline` or install a timeout on another operation. Without a clock
handler, a positive duration requests a host sleep, and zero or a negative
duration returns without sleeping. With a scoped clock handler, the call
sends a `sleep` request with the supplied duration, including zero or negative
values. A successful request returns `()`; a failed request raises a runtime
failure. The `examples/specification/run/transport-timeout-expired-json/`
case checks that the failure prevents later statements from running.

Cancellation separates authority from observation. Create a `CancelOwner`,
retain it in the code that may request cancellation, and pass projected
`CancelToken` values to waits and IO consumers:

```veln
let owner = time::cancel_owner()
let token = time::cancel_token_from(owner)
time::cancel(owner)
let cancelled = time::is_cancelled(token)
```

Every token is observation-only. `time::cancel(token)` is a static type error
at the token argument, not a runtime permission failure. No public conversion
or implicit coercion recovers an owner from a token. An owner is a shareable
bearer capability; copying it or passing it to another task delegates authority
without introducing linearity or unique ownership. Wait, network IO, and
cancellable channel selection continue to accept tokens, not owners.

A fresh owner and all its tokens start active. Cancellation is monotonic and
idempotent, including repeated or concurrent requests. All tokens projected
from one owner observe the same state, including tokens projected after
cancellation. Cancelling one owner leaves other owners' tokens unchanged.
`time::cancel` requests cancellation without waiting for work or cleanup to
finish. Query an owner's state through
`time::is_cancelled(time::cancel_token_from(owner))`. Task cancellation remains
a separate lifetime operation. Host-value validation still rejects malformed
owner or token values; it does not replace the static capability boundary.
The scoped Clock adapter's cancellation simulation remains unchanged.

The legacy `time::cancel_token`, `time::cancel_owned`, and
`time::is_cancelled_owner` names are unavailable; there are no compatibility
aliases. Create an owner and project its token instead of creating a token
directly. Use `time::cancel(owner)` for a cancellation request and the projected
token for a status query.

The checked `examples/specification/check/cancellation-token-authority-human/`
and `examples/specification/check/cancellation-token-authority-json/` examples
check the token argument diagnostic. State sharing, independence,
repeated requests, delegated authority, and token-only waiting are checked in
[`host_effects.test.veln`](../../crates/veln-stdlib/veln/host_effects.test.veln).
The JVM
[`CancellationCapabilityHarness.java`](../../crates/veln-backend-jvm/test-support/CancellationCapabilityHarness.java)
checks cross-thread publication and defensive host-value validation.

The cancellable wait outcome reports `Completed`, `Cancelled`, or
`Interrupted` as an ordinary value. Reaching the timer target is completion;
it is not a timeout failure.

| State or event | Outcome and preserved state |
| --- | --- |
| The token is already cancelled, including when the target is already reached. | `Cancelled`; the call does not suspend. |
| The token is active and the target is already reached. | `Completed`; the call does not suspend. |
| The target is reached while waiting. | `Completed`. |
| Cancellation is observed before completion. | `Cancelled`. |
| The host wait is interrupted without task cancellation. | `Interrupted`; the host thread remains interrupted and the runtime leaves the token's cancellation state unchanged. |
| The containing task is cancelled. | The task unwinds through registered cleanup; the call does not return an ordinary outcome. |

When completion and cancellation race, either event can commit the outcome.
One call returns at most one outcome. A scoped clock failure remains an abrupt
runtime failure rather than a cancellation outcome.

## Scoped host adapters

The standard `host_effects` module exposes nominal `Network`, `Clock`,
`TaskJoin`, and `ObservationExporter` effects for substituting or observing
host boundaries. Install an ordinary Veln lexical handler around the calls
that need controlled results:

```veln
use host_effects from "std"

handler fake_clock() for host_effects::Clock
	request(operation, milliseconds) => Ok(42)
	wall_time() => Ok({ unix_seconds: 0, nanosecond: 0 })
end

fn controlled_reading() -> Int effects [time]
	handle time::monotonic_ms() with fake_clock()
end
```

The clock handler supplies the monotonic millisecond reading in this example.
The underlying call still contributes the coarse `time` effect. Host adapter
injection does not remove coarse `net` or `time` requirements from callers.
Without a handler, clock operations use the real host clock and waits, and
socket operations use real host sockets, and chunk-only receive/send operations
use host standard input/output. Environment variables and system
properties do not select fake results.

`TaskJoin::waiting()` is called immediately before `task::join` waits for a
task that is incomplete at the join boundary. An installed handler may record
or synchronize that boundary; its result does not replace the join outcome.
No operation is performed when the task is already complete, and without a
handler the join waits with no observation callback. This hook makes task
waiting observable without changing production task scheduling or selecting
test behavior through process state.

`ObservationExporter::write(destination, line, diagnostic)` receives the
resolved `stderr` or `file:<path>` target, the exact newline-terminated
payload, and whether the payload is a diagnostic summary. Its Boolean result
reports whether the destination accepted the write. A record that the JSON
Lines export boundary rejects during validation does not perform this
operation. An ordinary runtime failure from a scoped handler reports a rejected
write. Task cancellation and contract failure remain abrupt task outcomes; the
effect boundary does not translate either outcome into a rejected write.
`ObservationExporter::identity(kind, sequence)` supplies the identity used for
an exported span. These operations let scoped Veln test support capture writes
and provide deterministic identities. Without a handler, the runtime uses the
real destination and host-generated identities described by
[Execution Boundary](execution.md#runtime-readiness-and-host-boundaries). The
public handler, record, and failure contracts belong to
[Standard-library Observability](standard-library-observability.md#synchronous-json-lines-export).

`Clock::request(operation, milliseconds)` returns `Result<Int, String>`.
The bridge uses these requests:

| Operation | Input | Meaning of `Ok(value)` |
| --- | --- | --- |
| `now` | `0` | Monotonic milliseconds. |
| `sleep` | Requested timeout milliseconds. | The wait completed; the integer is ignored. |
| `wait` | Remaining deadline milliseconds. | The wait completed; the integer is ignored. |
| `cancelled` | `0` | Nonzero requests token cancellation. |
| `wait_cancellable` | Remaining deadline milliseconds. | `0` reports ordinary completion, `1` reports injected clock expiry and also maps to timer `Completed`, and `2` reports cancellation. |

An `Err(message)` becomes a runtime failure. Clock handlers must keep their
readings and deadline calculations in the same clock domain.

`Clock::wall_time()` returns one atomic
`Result<{unix_seconds: Int, nanosecond: Int}, String>` reading. The bridge
normalizes the returned nanosecond field into the public range and adjusts the
seconds field with floor arithmetic. If that adjustment would move
`unix_seconds` outside the `Int` range, the read fails at runtime with
`wall-clock seconds exceed Int range`; it does not return a wrapped instant.
The operation's `Err(message)` also becomes a runtime failure. This operation
is independent of the monotonic domain used by `Clock::request`.

`Network::request(operation, subject, bytes, remaining_ms, cancelled)` receives
the network operation name and its address or adapter-owned resource identity.
Write operations supply the outgoing bytes. `remaining_ms` is `-1` without a
deadline and otherwise the remaining duration; `cancelled` reports the supplied
token state. The reply is an ordinary record with these fields:

| Fields | Bridge interpretation |
| --- | --- |
| `status` | `ok` supplies a successful result; `end`, `deadline`, and `cancelled` select the corresponding accept or read outcome, or deadline/cancellation write outcome. `error` raises a transport failure at the direct bridge. When `net::system()` consumes the request, it translates that failure into the operation's typed `NetError` result. |
| `value` | Created resource identity or endpoint/state query text. Boolean queries use `true` or `false`. |
| `bytes` | Received bytes for a successful read. |
| `resolved_endpoints` | Ordered resolver results. Each item names `tcp4` or `tcp6` and one numeric host address. The system handler preserves this order and removes only exact network-and-address duplicates. Other operations use an empty list. |
| `bytes_committed` | Exact prefix length committed by a system-handler write, including deadline, cancellation, shutdown, and other failure replies. Other operations use zero. |
| `local`, `peer` | Endpoint text; empty text means unavailable failure context. |
| `category`, `phase`, `cause` | Failure category, lifecycle phase, and related cause. |
| `input_committed`, `output_committed`, `ownership_committed` | Failure commit facts: `0` means false, `1` means true, and a negative value means unknown. |

Handlers supply the complete typed reply record declared by the standard
module. `bytes_committed` is independent of the three commit facts and never
changes their tri-state interpretation. A failed `shutdown_read` consumes
`input_committed`, a failed `shutdown_write` consumes `output_committed`, and a
failed listener or stream close consumes `ownership_committed`. A false fact
preserves the affected prior state and leaves it retryable. A true fact commits
the closed state. An unknown fact makes the affected resource or half
unavailable while retaining the cleanup obligation and permitting an explicit
retry. The resource-state transitions, including retries after an unknown fact,
are specified by
[standard-library-networking.md](standard-library-networking.md#network-operation-boundary).

A scoped network handler receives `resolve_tcp`, `resolve_tcp4`, or
`resolve_tcp6` for system-handler resolution; the request carries the remaining
deadline and cancellation state supplied to `connect_with`. Therefore
deterministic resolution does not consult ambient
DNS, and it observes the same controls as the later connection attempts. This
adapter boundary does not expose host sockets or remove caller responsibility
for resource lifecycle. The supported operation and outcome combinations are
those of the network calls described above.

Nested handlers shadow the corresponding outer handler during their body.
Leaving a handled body restores the outer handler, including after failure.
Spawned tasks inherit the handlers active when they are created. Independent
executions must construct independent fake state. Network handles retain the
adapter that created them, so operations through those handles continue to use
that adapter rather than changing resource identity when a scope ends.

Repository deterministic tests keep fake behavior in separate Veln support
sources and pass those sources with the fixture to the compiler. The default
runtime contains the host adapter bridge; fake input sequences and failure
plans belong to the injected Veln handler.

## Process Calls

The checker recognizes these current-process call targets through the standard
symbol table:

```veln
process::args() -> Vec<String> effects [process]
process::env(name: String) -> Option<String> effects [process]
process::cwd() -> Result<Path, ProcessError> effects [process]
process::exit(status: Int) -> () effects [process]
```

Direct calls to these functions infer the `process` effect. A public function
or test that calls one of them directly or through a private helper must
declare `process` in its `effects [...]` list. The
[`runtime_process_args`, `runtime_process_env`, `runtime_process_cwd`, and `runtime_process_exit` rules](typing/README.md#fixed-process-invocations)
compare those signatures and their invocation effect without executing them.

`process::env` returns `None` for unavailable environment keys.
`process::cwd` returns `Ok(path)` for the current working directory or
`Err(ProcessError)` when the runtime cannot produce one. `process::exit`
terminates the selected program through the host runtime after clamping the
status into the implemented backend status range.

## Concurrency Calls

The checker recognizes these channel-operation call targets through the
standard symbol table for effect metadata, and through the existing
concurrency signature rules for static type checking:

```veln
channel::bounded(capacity: Int) -> {tx: Sender<T>, rx: Receiver<T>} effects [concurrency]
channel::bounded<T>(capacity: Int) -> {tx: Sender<T>, rx: Receiver<T>} effects [concurrency]
channel::clone(tx: Sender<T>) -> Sender<T> effects [concurrency]
channel::send(tx: Sender<T>, value: T) -> Result<(), SendError> effects [concurrency]
channel::recv(rx: Receiver<T>) -> Option<T> effects [concurrency]
channel::select(left: Receiver<T>, right: Receiver<T>) -> Option<{index: Int, value: T}> effects [concurrency]
channel::select_priority(left: Receiver<T>, right: Receiver<T>) -> Option<{index: Int, value: T}> effects [concurrency]
channel::select_many_priority(receivers: List<Receiver<T>>) -> Option<{index: Int, value: T}> effects [concurrency]
channel::select_many_timeout(receivers: List<Receiver<T>>, timeout_ms: Int) -> Option<{index: Int, value: T}> effects [concurrency]
channel::select_many_timeout_result(receivers: List<Receiver<T>>, timeout_ms: Int) -> Result<Option<{index: Int, value: T}>, SelectError> effects [concurrency]
channel::select_many_timeout_cancellable(receivers: List<Receiver<T>>, timeout_ms: Int, token: CancelToken) -> Result<Option<{index: Int, value: T}>, SelectError> effects [time, concurrency]
channel::select_timeout(left: Receiver<T>, right: Receiver<T>, timeout_ms: Int) -> Option<{index: Int, value: T}> effects [concurrency]
channel::select_timeout_cancellable(left: Receiver<T>, right: Receiver<T>, timeout_ms: Int, token: CancelToken) -> Result<Option<{index: Int, value: T}>, SelectError> effects [time, concurrency]
channel::select_result(left: Receiver<T>, right: Receiver<T>) -> Result<Option<{index: Int, value: T}>, SelectError> effects [concurrency]
channel::select_priority_result(left: Receiver<T>, right: Receiver<T>) -> Result<Option<{index: Int, value: T}>, SelectError> effects [concurrency]
channel::select_timeout_result(left: Receiver<T>, right: Receiver<T>, timeout_ms: Int) -> Result<Option<{index: Int, value: T}>, SelectError> effects [concurrency]
channel::close(tx: Sender<T>) -> () effects [concurrency]
```

Direct calls to these functions infer their listed effects. A public function
or test that calls one of them must declare those non-empty effects in its
`effects [...]` list. The cancellable receiver-list timeout helper is the
only channel helper in this set that also infers `time`, because observing its
`CancelToken` is a time-boundary operation.

`channel::bounded(capacity)` creates a bounded channel pair. Its item type is
inferred from the expected record type, such as
`{tx: Sender<String>, rx: Receiver<String>}`. `channel::bounded<T>(capacity)`
uses the explicit item type when no expected record type is present.
Explicit concurrency type arguments resolve in the caller's owning package and
module, including imported type paths and aliases. For example, with an imported
`api::Report` ADT, `channel::bounded<api::Report>(2)` retains that nominal
identity in both endpoints and in each `channel::recv(pair.rx)` result.
Reading the endpoint through a record field does not create a different
payload identity. These compiler-known calls retain their separate typing
rules; their type arguments do not enable joint ordinary-type/effect-row
inference for user-defined generic functions. The
[`bounded_signature` rule](typing/README.md#channel-construction-and-receive-invocations)
checks the capacity and paired endpoint types for a complete item input.

For `channel::recv` and the `channel::select` family, a known receiver item
fixes `T`. For pair selection the first known receiver supplies the item;
for list selection it comes from the receiver list. A result expectation
supplies an item only when the operands do not determine one. An incomplete
expectation alone cannot complete a receiver type.

The inferred result is checked by ordinary assignment. For example,
`channel::recv(rx)` with `rx: Receiver<State::Ready>` can supply an
`Option<State>` without converting `rx` to `Receiver<State>`. If the
expected result would instead require an incompatible item, the diagnostic
reports the conflicting receiver argument, like an inferred generic call,
and identifies the expected result in a related note when its source span is
available. The independent
[`recv_receiver_item` and `recv_context_item` rules](typing/README.md#channel-construction-and-receive-invocations)
check receive signatures, and `channel_result_assignment` checks their
results against any expectation.

`channel::clone` returns another sender endpoint for the same channel and
preserves the sender item type. The
[`sender_clone_signature` and `sender_close_signature` rules](typing/README.md#channel-sender-endpoint-invocations)
use the complete sender operand for both signatures. The [`send_signature` rule](typing/README.md#channel-send-invocations)
uses that item type to check the value passed to `channel::send`.
`channel::send` waits while a positive-capacity
channel is full, returns `Ok(())` when the value is queued or transferred
through a zero-capacity rendezvous, and returns `Err(SendError)` when the
sender cannot accept the value. `channel::recv` waits for a queued value, a
rendezvous value, or sender close, returns `Some(value)` for a received value,
and returns `None` after the channel is closed and drained. A zero-capacity
channel has no queue storage; a send waits until a receiver is ready and then
transfers the value directly.
`channel::select(left, right)` waits for either receiver to produce a value or
close. If a value is available, it returns `Some({index, value})`; `index` is
`0` for the left receiver and `1` for the right receiver. When both receivers
are closed and drained, it returns `None`. When both receivers are ready in the
same poll, repeated selections rotate the first polled receiver so ties
alternate between index `0` and index `1`.
`channel::select_priority(left, right)` has the same receiver and return typing
as `channel::select`, but when both receivers are ready in the same poll the
left receiver wins.
`channel::select_many_priority(receivers)` accepts a non-empty
`List<Receiver<T>>` and returns `Some({index, value})` with the zero-based
receiver index from that list. When multiple receivers are ready in the same
poll, the earliest receiver in the supplied list wins. It returns `None` after
all supplied receivers are closed and drained.
`channel::select_many_timeout(receivers, timeout_ms)` has the same receiver
list and return typing as `channel::select_many_priority`, plus an `Int`
millisecond timeout. It preserves supplied list order as priority order and
returns `None` when no supplied receiver has a ready value before the timeout
elapses. Negative timeouts wait without a timeout.
`channel::select_many_timeout_result(receivers, timeout_ms)` has the same
receiver list, priority order, and timeout behavior as
`channel::select_many_timeout`, but returns `Ok(Some(selected))` for a
selected value, `Ok(None)` for closed or timed-out selection, and
`Err(SelectError)` when cooperative cancellation interrupts the waiting
selection.
`channel::select_many_timeout_cancellable(receivers, timeout_ms, token)` has
the same receiver list, priority order, timeout behavior, and selected value
shape as `channel::select_many_timeout_result`. It returns
`Ok(Some(selected))` for the first ready receiver in supplied list order,
`Ok(None)` when the timeout elapses or all supplied receivers close before a
value is selected, and `Err(SelectError)` when the supplied `CancelToken`
is already cancelled or becomes cancelled before a ready receiver wins. The
cancellable channel-first adapter maps that result into an ordinary source
route outcome so cancellation is a visible adapter completion state.
The [`select_many_priority_signature`, `select_many_timeout_signature`,
`select_many_timeout_result_signature`, and `select_many_timeout_cancellable_signature`
rules](typing/README.md#channel-receiver-list-selection-invocations) compare
the parameters, result and invocation effects of these four calls.
`channel::select_timeout(left, right, timeout_ms)` has the same receiver and
return typing as `channel::select`, plus an `Int` millisecond timeout. It
returns `None` when the timeout elapses before a value is selected. Negative
timeouts wait without a timeout.
`channel::select_timeout_cancellable(left, right, timeout_ms, token)` has the
same receiver order, rotating tie behavior, timeout behavior, and selected
result shape as `channel::select_timeout_result`. It returns
`Ok(Some(selected))` for a selected value, `Ok(None)` when the timeout elapses
or both receivers close before a value is selected, and `Err(SelectError)`
when the supplied `CancelToken` is already cancelled or becomes cancelled
before a ready receiver wins.
`channel::select_result`, `channel::select_priority_result`, and
`channel::select_timeout_result` use the same selection rules as their
non-result counterparts with the same result boundary.
The [`select_signature`, `select_priority_signature`, `select_timeout_signature`,
`select_result_signature`, `select_priority_result_signature`,
`select_timeout_result_signature`, and `select_timeout_cancellable_signature`
rules](typing/README.md#channel-receiver-pair-selection-invocations) compare
these seven two-receiver invocation signatures.
`channel::close` closes the sender endpoint, wakes waiting receivers, and
returns `()`.

The checker also recognizes these task-operation call targets:

```veln
task::spawn<T, effect E>(job: fn() -> T effects [...E]) -> Task<T> effects [concurrency, ...E]
task::spawn_with<T, C, effect E>(job: fn(C) -> T effects [...E], context: C) -> Task<T> effects [concurrency, ...E]
task::join(task: Task<T>) -> Result<T, JoinError> effects [concurrency]
task::join_error_is_cancelled(error: JoinError) -> Bool
task::cancel(task: Task<T>) -> () effects [concurrency]
```

`task::spawn` starts a zero-argument callable in a concurrent task and returns
its task handle. `task::spawn_with` starts a one-argument callable with one
ordinary source context value. A pure job substitutes the empty effect set for
`E`, so the task creation expression infers only `concurrency`. An effectful
job substitutes its concrete effect set for `E`, so the task creation
expression infers `concurrency` plus each job effect once. A job that handles
`transport::DuplexStream` with `transport::net::net_stream(stream)` substitutes
the handled expression's remaining effects plus `std::net::IO`; the task creation
expression does not retain `transport::DuplexStream` after handler
replacement. Pure, effectful, and context jobs retain these declared effect
rows. The [`task_spawn_signature` and `task_spawn_with_signature` rules](typing/README.md#task-creation-invocations)
compare omitted applications with complete jobs and closed builtin rows.

The optional first explicit type argument fixes the task item type, and the
optional second explicit type argument fixes the context parameter type for
`task::spawn_with<T, C>(job, context)`.
The [`task_spawn_explicit_item`, `task_spawn_with_explicit_item`, and `task_spawn_with_explicit_context` rules](typing/README.md#task-creation-invocations)
compare those slots for compact primitive and immutable written types with
complete jobs and closed builtin rows. Written type arguments do not admit a
rejected context expression. For example, if `x` is `Int`,
`task::spawn_with<Int, Int>(job, x / 0)` with a pure `job` still requires
`concurrency` during effect inference, but supplies neither an admitted
`Task<Int>` argument to a handler nor
[result evidence for an omitted return](types.md#inference-rules).
With `x / 1` instead, an otherwise compatible call can supply both. The context
value may be an anonymous record or any existing named type accepted by the job.
Numbered multi-argument task spawn calls are not standard task operations;
callers carry multiple values through one context argument. Arguments are frozen
before crossing into the task, and the result value is frozen before it
crosses back through the task handle.
The [`task_join_signature` rule](typing/README.md#task-join-invocations)
checks the result item from the supplied handle and the invocation row
independently of the result context. The [`task_cancel_signature` and
`runtime_task_join_error_is_cancelled` rules](typing/README.md#task-cancellation-invocations)
check cancellation and error classification from the task operand and the
fixed error signature, respectively.

`task::join` waits for completion and returns `Ok(value)` when the task returns
normally. Cancellation, interruption, contract failure, and another
non-runtime task failure return `Err(JoinError)`. An ordinary runtime failure
from the task crosses the join boundary as that runtime failure instead of
becoming a join error. Failure message text does not change this
classification. An `Int` division-by-zero failure discovered at runtime is a
host arithmetic failure at this boundary and returns `Err(JoinError)`. This
also holds for a JVM division failure that carries source locations for the
divisor and the operation. The task still runs its registered cleanup. The
returned join error does not carry cleanup failures attached to the arithmetic
exception. Returning that `Err` from the entry therefore does not project the
task's cleanup failures as related notes. Remainder-by-zero and invalid-shift
failures use the ordinary runtime-failure boundary. The JVM regressions in
`crates/veln-backend-jvm/src/tests/constant_folding.rs` check that the caller
receives `Err(JoinError)` and continues both for a zero read from a binding and
for a located division failure.

`task::join_error_is_cancelled` takes the `JoinError` value, not the task
handle. It returns `true` for a cancelled join outcome and `false` for other
join errors. It does not wait, dispatch to a handler, or change the error or
any task. A pure function can classify an error it receives; an expression
that obtains the error still contributes its own effects. The
companion tests in `crates/veln-stdlib/veln/host_effects.test.veln` exercise
this distinction with cancellation and contract failure.

`task::cancel` requests cancellation by interrupting the task and returns
`()`. The first call that observes an incomplete task claims cancellation
atomically. Concurrent or later calls do not send another interruption,
including while the task is running deferred cleanup. A call that observes an already completed
task has no effect. Cancellation is cooperative at the JVM runtime boundary,
and [execution](execution.md#runtime-readiness-and-host-boundaries) specifies
cleanup completion before `task::join` reports cancellation.

Executable-command reachability also follows bare and `use`-alias qualified
function declaration values in reachable expressions, public function aliases,
pure helper calls used in reachable contract predicates, and function
declaration values passed as contract call arguments. Calls through
function-typed local bindings and parameters conservatively include visible
same-arity function declarations when the surface graph does not identify one
concrete target, so blockers inside possible helpers are reported before the
selected entry runs.

A public function whose declared effects omit an inferred effect reports
`effect.missing_public` with related provenance pointing at bounded call sites.
Effect diagnostics include bounded structured provenance paths. Each path
records the boundary entry, the effect-causing call entry, whether the path set
was truncated, how many frames were hidden, and how many equivalent paths were
omitted. For the current direct-call, signature-based, and body-inferred helper
inference, hidden frame counts are zero.

## Limits

Effect inference is conservative at source boundaries: compiler-known calls and
reachable helpers contribute only the coarse labels listed above, while unknown
or user-defined effects remain in exported signatures and are rejected at
`veln run` or `veln test` entry points. Runtime transport, deadline,
cancellation, channel, and task failures remain runtime outcomes; they do not
become schema or codec diagnostics. The public effect surface does not promise
TLS, ALPN, or an application protocol, and source-visible handles must follow
the close and cancellation ownership rules described in the network and time
sections.

## References

- Effect inference and handlers: `crates/veln-sema/src/effects.rs` and
  `crates/veln-sema/src/effect_rows.rs`.
- Callback-dependent private inference and recursive rejection:
  [`private-publication semantic tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/private_effect_publication.rs)
  check declared and inferred callbacks, declaration-order independence,
  invocation-effect removal, collateral-comparison recovery, and valid cycles.
  The [`aggregate-admission tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/aggregate_cyclic_admission.rs)
  extend these checks to record and list callbacks, accepted widening, and
  rollback or commit of argument-local completion. The
  [`aggregate-value tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/aggregate_cyclic_values.rs)
  check transport through locals and fields without mixing source occurrences
  or callable shapes. The
  [`shared-row tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/shared_row_orbits.rs)
  compare whole-call row bounds across declaration orders and distinguish chained
  pipeline stages from an equivalent local-bound form. The
  [`comparison-evidence tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/shared_row_witnesses.rs)
  check that separate accepted comparisons cannot be combined into a synthetic
  failure, and that changed row, owner, source occurrence, or type context cannot
  reuse incompatible rejection evidence.
  [`cyclic_admission.rs`](../../crates/veln-sema/src/types/effect_inference/cyclic_admission.rs)
  separates recursive comparison evidence from published effects and rechecks
  comparisons that may recover after a rejected invocation is removed.
  [`callable_inference.rs`](../../crates/veln-sema/src/types/environment/facts/callable_inference.rs)
  revalidates omitted private results and parameter constraints when effect or
  call-admission facts change, while preserving written types.
- Bounded effect-inference work:
  [`work-bound semantic tests`](../../crates/veln-sema/src/tests/channel_effects_and_contract_predicates/effect_inference/work_bounds.rs)
  check logical work across adjacent input sizes for unrelated annotated modules,
  nested handlers, argument signature copies, same-leaf module calls, and
  recursive dependency cycles. Ordinary growing rings also check that no orbit
  snapshots are copied, hashed, or retained. Callback rings measure checkpoint
  copies, hashing, exact comparisons, and retained checkpoint entries at adjacent
  sizes, alongside accepted and rejected effect outcomes. Checkpoint entries
  are logical counts, not heap measurements; they exclude comparison
  observations and the separate backup used to recheck collateral comparisons.
  The [`factory-release tests`](../../crates/veln-sema/src/tests/generic_public_scheme_aliases/joint/local_release_replay.rs)
  additionally measure total coupled private reinference, release-probe bodies,
  prepared dependency and admission-group work, signature copies, and replayed witness entries for
  independent factory/wrapper pairs at adjacent sizes, including monomorphic
  calls with no alias or an unused source alias, explicit joint public calls,
  and source-loaded dependency re-export chains, with accepted widening controls.
  These include work outside a recursive effect component.
  These checks constrain their named workloads. They do not establish a general
  complexity, total-memory, or wall-clock guarantee.
- Context-free structural function effect inference:
  `crates/veln-sema/src/aggregate_type_join.rs` and
  `crates/veln-sema/src/tests/bounded_function_inference.rs`.
- Runnable-entry effect identity:
  [`runnable_entry_tests.rs`](../../crates/veln-cli/src/commands/runnable_entry_tests.rs)
  checks that source-local node ID collisions cannot substitute a dependency's
  retained effects for the selected entry's, including declarations with equal
  source ranges. Test preflight and preparation gates are checked in
  [`execution.rs`](../../crates/veln-cli/src/commands/test/tests/execution.rs).
- Explicit generic instance ownership in private wrappers and handler clauses:
  [`source-owner semantic tests`](../../crates/veln-sema/src/tests/generic_explicit_direct_calls/cross_package_source_identity.rs).
  Checked [`undeclared effect`](../../examples/specification/check/generic-cross-package-source-identity-effect-missing/)
  and [`declared effect`](../../examples/specification/check/generic-cross-package-source-identity-effect-declared/)
  cases verify public effect requirements through real dependency loading with
  equal package-relative source names and call positions.
- Compiler-known signatures: `crates/veln-sema/src/standard_symbols/`.
- Imported nominal payload identity through channel endpoint fields:
  [`inferred-call import tests`](../../crates/veln-sema/src/tests/generic_inferred_direct_calls/imports.rs)
  check semantic analysis and checked lowering of repeated receives.
- Wall-clock record type boundaries:
  `examples/specification/check/transport-wall-clock-record-type/` and
  `examples/specification/check/transport-wall-clock-name-shadowing/`.
- Qualified, aliased, and user-effect wall-clock type positions:
  `examples/specification/check/transport-wall-clock-type-resolution/`.
- Explicit-import effect and handler identity:
  `examples/specification/check/explicit-import-alias-carriers/`,
  `examples/specification/run/explicit-import-alias-handler/`, and
  `examples/specification/run/explicit-import-alias-handler-identity/`.
