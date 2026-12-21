---
role: specification
authority: normative
specification-coverage: usage=#predicate-usage-and-validation; behavior=#runtime-obligations; limits=#static-classification
update-when: Contract predicate syntax, validation, runtime checks, static classification, result bindings, or contract examples change.
---

# Contracts

Contracts attach `require`, `ensure`, or `invariant` clauses to a function.
They are validated before they become runtime obligations.

## Predicate usage and validation

The source predicate grammar accepts literals, visible names and qualified
names, grouping, field access, plain or qualified calls, prefix operators,
arithmetic, comparisons, equality, and `and`/`or`. A valid predicate must be a
pure boolean expression. The checker can use visible parameters and bindings,
record fields, discovered pure functions, qualified imports, and pure prelude
helpers. Call arguments use the same typed pure subset, including a function
value where the declared parameter expects a function type.

```veln
fn accepted(value: Int, ready: Bool) -> ()
	require value >= 0
	require ready
	ensure true
	()
end
```

For an ordinary generic function, predicate validation resolves parameter and
named-result annotations with the same declaration-owned rigid type parameters
as the function body. Binder uses in a contract remain local to the owning
declaration. A predicate that compares two values of the same rigid type can
validate without choosing a concrete instance. A concrete-only predicate
operation, such as integer remainder on `T`, reports a type mismatch at the
rigid operand. The [diagnostic contract](diagnostics-json.md#diagnostic-families)
defines the related note that identifies the compared rigid parameter's owning
function and binder span without changing that primary failure. Concrete
callers cannot specialize the enclosing declaration
to make that contract valid, and a binder does not grant capabilities beyond
the operations that already accept its rigid operand. The
[type specification](types.md#usage-and-annotations) defines binder scope and
the [explicit instantiation boundary](types.md#explicit-generic-direct-calls)
and [immediate inferred calls](types.md#inferred-generic-direct-calls) for
ordinary function-body calls. Those facilities do not extend the separate
textual contract-predicate call checker. Contract grammar, purity, and runtime
timing are unchanged. Checked scope and validation evidence is in
[`generic-function-semantic-binders-human`](../../examples/specification/check/generic-function-semantic-binders-human/)
and
[`generic-function-semantic-binders-json`](../../examples/specification/check/generic-function-semantic-binders-json/).
The [`rigid-body human`](../../examples/specification/check/generic-rigid-body-context-human/)
and [`rigid-body JSON`](../../examples/specification/check/generic-rigid-body-context-json/)
cases also check the rejected contract operand and its binder provenance.

Function references in executable contracts also participate in the
[recursive declaration-group rules](types.md#explicit-generic-direct-calls).
For example, a grouped qualified callback in
`require invoke(((cycle::bounce)))` can close a cycle through `bounce` and
subject the group to rigid recursion checking. An acyclic callback does not
by itself make the declarations recursive. The linked type rules define which
references create dependencies and how grouping and contract scope affect
the selected identity.

Pure calls returning numbers may occur inside comparisons, and pure calls
returning records may feed field access. A numeric expression alone is not a
predicate: `require value + 1` is a non-boolean diagnostic. Text inside a
string literal is literal data and is never resolved as a name. Parentheses
and commas inside a string literal do not close a grouped predicate or split a
call's argument list.

An accepted dotted-decimal, decimal-exponent, or hexadecimal-exponent Float
literal contributes its once-rounded binary64 value to contract classification
and runtime emission. A clause is classified
from the operations and values in that clause; a `Float` parameter or result
type does not make an unrelated clause runtime-required. Direct comparisons
between Float literals use their admitted binary64 values and the same scalar
operators as runtime evaluation. Positive and negative zero therefore compare
equal. Unsupported Float arithmetic, mixed numeric comparisons, and
symbol-dependent Float comparisons whose truth depends on the operand values
remain runtime-required. The classifier can prove `not (value < value)` and
`not (value > value)` for a `Float` value because strict self-ordering is false
for every binary64 value, including NaN.
That runtime-required boundary includes `Float` fields selected from parameters
or from record-returning pure calls. Repeating the same field or call expression
on both sides of equality does not prove the predicate, because the value can
be NaN and NaN does not equal itself.
Top-level `and` and `or` can combine directly proven Float-literal
comparisons. A predicate that contains both a Float literal and an integer
remainder remains runtime-required; the classifier does not combine the
Float-literal path with remainder folding. Runtime equality keeps `Int` and
`Float` values distinct. When both operands are `Float`, runtime equality
follows the scalar [operator contract](types.md#operators-and-diagnostics), so
positive and negative zero compare equal and NaN does not equal itself.
Float-literal patterns retain their separate bitwise matching behavior and
distinguish the two zero bit patterns. A
nonzero literal that would round to infinity or zero fails during parsing and
never becomes a contract obligation. The shared source admission and
diagnostic boundary is specified under
[Float literals](source-surface.md#float-literals).

Integer remainder has the same typing and precedence in predicates as in
[ordinary expressions](types.md#operators-and-diagnostics): `%` has
multiply-level precedence and left associativity, and both operands and the
result are `Int`. A `Float` context does not widen either operand or the
result. A non-`Int` operand reports `type.mismatch`. A literal integer zero
divisor reports `type.remainder_by_zero` at the divisor, with the operation
as related context, and the invalid predicate does not become a runtime
obligation. A non-`Int` zero such as `0.0` reports only the operand
`type.mismatch`; it does not also report `type.remainder_by_zero`.
The [ordinary constant-divisor rule](types.md#constant-integer-divisors) does
not apply to predicate expressions. For example, `value / 0` and
`value % (1 - 1)` with `value: Int` pass the divisor admission check in a
predicate. If reached in a runtime obligation, they can fail during
[predicate evaluation](#runtime-obligations).

Grouping, numeric prefix operators, comparisons, Boolean composition, and pure
call arguments preserve this typing. They do not reassociate or reject an
otherwise valid remainder chain. One predicate can contain independent
remainder chains on both sides of a comparison, in separate Boolean branches,
or inside pure call arguments. Each chain keeps its own source occurrence, so
repeated spellings and whitespace variants in distinct call arguments do not
make validation reuse another chain's type.

Each operand keeps the most specific diagnostic available for its expression.
For example, a missing record field reports `contract.field_missing`, and a
prefixed `Bool` operand reports `type.mismatch` for the required `Int`. When a
composite arithmetic operand contains a non-`Int` leaf, the diagnostic selects
that leaf instead of the complete operand. A surrounding remainder comparison
does not replace any of these diagnostics. When a remainder occurs inside a
pure call argument, its invalid operand is diagnosed before the enclosing call
result is checked as the Boolean predicate. Neither context replaces the
specific failure with `contract.type_mismatch` or
`contract.unsupported_construct`.

The parser rejects holes, `?`, pipelines, `match`, records, and lists in
contract predicates. `perform Effect::operation(...)` can parse as a candidate
predicate but fails the effect-free checker. Unsupported syntax reports
`parse.contract_predicate`; unsupported syntax in a hole's `satisfy` predicate
reports `parse.satisfy_predicate`.

A contract or `satisfy` predicate that uses the `%` operator supports at
most 128 simultaneously nested parenthesized expressions, including call
argument parentheses. Such a predicate at that boundary is accepted. The
next opening parenthesis reports the applicable predicate parse diagnostic
instead of entering unbounded parser, checker, or backend recursion. Predicates
that do not use `%` are not subject to this remainder-specific limit. The
checked boundary is exercised by
[`contract-predicate-nesting`](../../examples/specification/check/contract-predicate-nesting/).

Validation fails for effectful calls, `stdio::` calls, unresolved names,
unsupported call targets, missing fields, incompatible arguments, empty
predicates, and non-boolean results. Invalid predicates never become
runtime-only checks and never contribute repair constraints.

## Runtime obligations

Valid obligations run on executable `run` and `test` paths. `require` runs when
the function is entered. `ensure` runs before normal return and before a `?`
error return. `invariant` runs at entry and before normal or `?` return.
`satisfy` is a hole repair constraint, not a runtime contract obligation; its
nonliteral remainder expressions are not executed.

Runtime-required obligations in a call-site-aware function can read the same
hidden `callsite` value as the function body. A direct call from such an
obligation to another call-site-aware function forwards that value without an
explicit source argument. The forwarding behavior is specified by
[Call-site Declarations](call-site-declarations.md#declaration-behavior).
A call-site-aware callee can use fixed and variadic source parameters. The
call must supply every fixed argument, and each variadic tail argument must
match the declared element type. A variadic contract call to an ordinary
function remains rejected until its runtime ABI is supported. A contract on
an ordinary function does not construct call-site context and cannot call a
call-site-aware function because it has no hidden context to forward. This
deliberate call-site boundary is specified under
[Limits and diagnostics](call-site-declarations.md#limits-and-diagnostics).
A statically proven obligation emits no runtime call. Direct calls in ordinary
function bodies remain executable.

Runtime-required predicates evaluate `not` before `and`, and `and` before
`or`, as in ordinary source expressions. Parentheses can override that
precedence.

For a nonzero divisor, runtime integer remainder computes `q = trunc(a / b)`
and `r = a - q * b` over mathematical integers, then returns `r`. Minimum
`Int` remainder by `-1` is `0`. A computed zero divisor reports
`runtime.remainder_by_zero` at the divisor instead of reporting a violated
contract or exposing a host exception. If an `Int` division written directly
in a runtime-required predicate evaluates a zero divisor, it fails before the
predicate returns a Boolean result. On the JVM this is a host arithmetic
failure, not a failed contract check. An ordinary function called from a
predicate still uses the
[located division behavior](execution.md#runtime-readiness-and-host-boundaries)
for divisions written in its body.

The shared multiply-level precedence and left associativity also determine the
numeric type of a mixed expression. For example, `1 % 2 / 2` groups as
`(1 % 2) / 2`. Both operands of `/` are `Int`, so the expression evaluates to
`0`, not `0.5`. Therefore, `require 1 % 2 / 2 == 0.5` fails at runtime.

| Clause | Entry failure blames | Return failure blames |
| --- | --- | --- |
| `require` | caller | — |
| `ensure` | — | implementation |
| `invariant` | caller | implementation |

## Static classification

After validation, a valid obligation is either `statically_proven` or
`runtime_required`. A statically proven true predicate emits no runtime check.
The implementation does not classify a contract as statically disproven; a
predicate that cannot be proven true remains runtime-required.

The classifier combines these rule classes:

| Class | Supported rule |
| --- | --- |
| Literal values | Boolean and string equality/disequality; `Int` equality, disequality, and ordering; direct Float-literal comparison between admitted binary64 values using scalar comparison semantics. Parentheses do not change the result. A function signature does not affect classification of an unrelated clause. |
| Literal arithmetic | Literal-only `+`, `-`, `*`, and comparison-only `/` expressions without Float literals use exact integer or rational reasoning. Bitwise and shift expressions use signed 64-bit values; shift counts outside `0..63` are not folded as valid operations. |
| Integer remainder | A literal-only `%` subexpression is folded when both signed 64-bit operands are known and the divisor is nonzero. The `%` node and an ancestor arithmetic node whose normal operand types select `Int` use runtime `Int` behavior, including truncating division and wrapping arithmetic. A surrounding ordinary arithmetic node follows its normal inferred type, so a `Float` operand selects `Float` for that node without widening either remainder operand. Boolean branches and the two sides of a comparison remain independent expressions. Remainder uses the runtime signed result, including `0` for minimum `Int` remainder by `-1`. A nonliteral remainder subexpression remains `runtime_required`. |
| Boolean identities | Literal folding, `not`, complementary predicates, boolean equality/disequality, same-shape comparisons, and tautological `and`/`or` forms. Whitespace, redundant atom parentheses, and commuted ordering are normalized where the rule says so. |
| Truth tables | Truth-table evaluation is bounded at 13 unknown predicates after folding and is skipped for 512 or more top-level disjuncts. Partial case-split search is bounded at 10 predicates; a separate exhaustive disjunction rule handles 7–11 predicates. Other specialized rules may still prove larger formulas. |
| Order reasoning | Complementary equality/order pairs, trichotomy, inclusive totality, strict splits from disequality, and transitive implications over `<`, `<=`, `==`, and their commuted forms. Non-strict paths can prove equality; strict paths do not. |
| Literal bounds | Contradictory bounds prove a negated conjunction; covering lower/upper bounds prove a disjunction. Equality aliases may connect bounds. An inclusive bound does not prove a strict consequent. |

Flat remainder-bearing conjunctions and disjunctions preserve these literal
folding, precedence, and Boolean-identity rules when their width exceeds the
generic truth-table cutoff. A literal-only composition is `statically_proven`
when these rules establish that it is true. A false composition and a
composition with an unresolved nonliteral remainder remain `runtime_required`
unless another bounded rule proves the complete predicate.

Each independent flat remainder chain follows its source left associativity
during classification. A literal-only chain folds from left to right while
all operations have a value. A computed zero divisor prevents folding the
remainder. For example, `require 1 % (1 - 1) == 0` remains `runtime_required`
and fails during evaluation. If any chain contains a nonliteral operand, the
complete obligation remains `runtime_required`; classification does not use a
partially folded predicate to prove it.

Representative proven predicates include:

```text
(5 / 2) % 2 == 0
5 % (3 / 2) == 0
(5 % 3) / 2 == 1
2 / (5 % 3) == 1
flag or not flag
value == limit or value != limit
not (low <= mid and mid < high) or low < high
not (value > 10 and value < 5)
```

Same-shape expressions such as `value + 1 == value + 1` are proven after
normalization. Literal aliases and commuted forms participate only where the
corresponding comparison rule applies; arbitrary equivalent expressions do not
become proven. Static classification does not reinterpret an `Int` division
node in a remainder-containing arithmetic expression as exact rational
division. An outer arithmetic node with a `Float` operand keeps its normal
`Float` type after the remainder is folded. False literal predicates such as
`1 % 2 / 2 == 0.5`, `(5 % 2) / 2.0 == 0`, and
`(5 % 2) + (1 / 2) == 1.5` remain `runtime_required`, because the classifier
does not reject statically false contracts. A valid predicate
outside these classes also remains `runtime_required`.

## Result binding

An `ensure` clause can refer to the returned value only when the return
annotation names it: `-> result: Type`. The binding is visible to `ensure` only,
not to `require`, `invariant`, or the function body. `result` is an ordinary
identifier when no explicit result binding exists, so an unbound use reports an
unresolved-name diagnostic. If an ordinary function parameter or its result
annotation has an invalid variant-refinement base, or if successfully
instantiated alternatives in one refinement union have different resolved ADT
identities or canonical generic arguments, the named result binding remains
visible to `ensure` but has no usable type.
Contract validation treats that binding and the function's parameters as
`unknown`, including valid sibling annotations. Their written types therefore
cannot produce derivative contract type mismatches. Independently provable
predicate failures remain: selecting a missing field from the unknown result
reports `contract.field_missing`. The
[type specification](types.md#compatibility-and-limits) owns the annotation
failure and declaration quarantine rules.

## References

- Predicate parsing: `crates/veln-syntax/src/parser/contract_predicates.rs`.
- Validation and classification: `crates/veln-sema/src/contracts/`.
- Remainder validation and classification regression coverage:
  `crates/veln-sema/src/tests/remainder.rs`.
- Runtime contract examples and diagnostics: `examples/specification/test/` and
  `examples/specification/run/` contract cases.
- Grouped qualified callback dependencies and acyclic acceptance:
  [`checked success`](../../examples/specification/check/generic-explicit-recovery-and-contract-groups/),
  [`human diagnostics`](../../examples/specification/check/generic-explicit-recovery-and-contract-groups-human/),
  and [`JSON diagnostics`](../../examples/specification/check/generic-explicit-recovery-and-contract-groups-json/).
- Contract callback identity, parameter and result shadowing, and literal
  exclusion: `crates/veln-sema/src/tests/generic_explicit_direct_calls.rs`.
