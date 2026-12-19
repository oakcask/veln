---
role: proposal
update-when: The planned static Int zero-divisor rule, its diagnostic type evidence, or its typing and runtime preservation checks change.
---

# Reject Constant-Zero Integer Divisors

Ordinary executable `Int` expressions currently reject a literal zero for
`%`, but not for `/`. Reject a divisor of either operator when it evaluates
to zero in the constant-expression domain below. This target changes static
admission only. Located dynamic division failures, task failure propagation,
and caller cleanup belong to the separate
[task failure proposal](integer-zero-divisors.md).

## Admission rule

An integer constant expression consists of integer literals, parentheses,
unary `-` or `~`, and binary arithmetic, remainder, bitwise, or shift
operations whose operands are themselves integer constant expressions.
Evaluate it using the existing
[executable integer rules](../specification/types.md#executable-integer-evaluation),
including signed 64-bit wrapping. Binding reads and calls are outside this
domain. An evaluation that fails, for example on an invalid shift count,
does not produce a constant value.

When both operand types are established as `Int`, reject `/` or `%` if the
divisor has constant value zero. The dividend need not be constant. Report
`type.division_by_zero` or `type.remainder_by_zero` at the divisor, with a
related note on the complete operation. Check unexecuted branches and nested
operations. For example, `x / (1 / (1 - 1))` reports the inner zero divisor,
not the outer one. Do not depend on the optimizer for admission.

A recovery type alone does not establish an operand type. Distinguish a
well-typed operator whose evaluation is refused from an operator whose
operands fail its type rule. The first can still supply independently
established type evidence for another diagnostic. The second cannot supply
its recovery result type as evidence. Neither makes a refused evaluation
admissible or publishes a successful call or private-signature constraint
from a refused evaluation. A conflict at the selected field of a branch result
can prevent a divisor diagnostic. A conflict in the input of an ill-typed
operator does not itself establish a conflict at the operator's result.

Preserve the existing rules for `Float`, shift admission and execution,
contracts, `satisfy`, schemas, and module immutable value initializers.

## Static acceptance

| Case | Required observation | Evidence |
| --- | --- | --- |
| `x / 0`, `x % 0`, `x / (1 - 1)`, `x % (1 - 1)` with `x: Int`; wrapping to zero; an unexecuted branch | Refuse at the divisor with the corresponding diagnostic ID and related operation span. | Rejected typing fixtures and human and JSON checker cases |
| A nested operation with its own zero divisor, or a divisor that cannot evaluate because of an invalid computed shift | Report the inner zero divisor when present; do not report an outer zero from failed evaluation. Keep the shift's existing rule. | Typing fixtures and checker cases |
| Nonzero constants, such as `x / 1`, `x % -1`, `x / (2 - 1)`; a binding read or call that returns zero | Do not refuse on the basis of the constant-zero rule. | Accepted typing fixtures and checker cases |
| Two branches with a selected `Int` field and a competing expression at that field | An ill-typed computation, such as `1.0 + 1` or a `+` with conflicting input types, supplies no competing result. Directly selecting the conflicting branch result still blocks the outer diagnostic. A well-typed `Bool` result, such as `(x / 0) == 1` with `x: Int`, competes with `Int`; keep the inner refusal but do not report a second refusal from the selected field. | Paired checker cases and independent comparisons on the same sources; detect both missing and forged refusal observations |
| `Float` division, shift counts, and arithmetic in contracts, `satisfy`, schemas, and module initializers | Keep their admission and execution boundaries. | Boundary controls in the checker and existing execution suites |

Extend the [executable typing model](../specification/typing/README.md) with
constant integer evaluation and the divisor-admission judgement for `Divide`
and `Remainder`. Replace the literal-only ordinary remainder premise. Keep
`op_arithmetic` and the literal shift rules. Review the generated rule diff
and compare accepted and rejected cases with the compiler. Do not count an
unsupported result or an incomplete comparison as evidence for a covered
case. Include new evaluator dependencies in the independent comparison's
change triggers.

If the implementation changes private-inference revalidation, check that a
fixed call does not cause repeated whole-body rechecks solely because its
name is qualified. Compare validation work as a dependent helper chain grows,
with and without a fixed call or pipeline in the body. Retain the inferred
signatures and constraint order, and use a possible refusal or untracked read
as a control that still requires revalidation.

## Runtime preservation checks

| Boundary | Required observation | Evidence |
| --- | --- | --- |
| Former source cases with a constant-zero divisor | Reject before executing the operation. | Checker and `run` launch diagnostic cases |
| `/` and `%` with zero read from a binding | Preserve prior output and cleanup. Division keeps the unlocated JVM arithmetic failure. Remainder keeps its located `runtime.remainder_by_zero`, divisor and operation spans, and related note. | Source-to-JVM `run --json` cases |
| A task dividing by zero read from a binding | Preserve the existing `Err(JoinError)` and the caller's ability to continue. | JVM task regression |
| JVM division with an immediate zero in residual typed IR | Preserve `runtime.division_by_zero`, the divisor and operation spans, related context, and cleanup. | JVM execution with an immediate zero introduced after source checking, and CLI projection of the corresponding trace format |

The runtime rows give the pre-runtime-change baseline. If the runtime target
lands first, preserve its specified diagnostic, join, and cleanup contract
instead of requiring the old fallback or join error.

The last row preserves the remaining backend and CLI trace contracts. It does
not require a source-admitted binding read to produce an immediate-zero trace.
A source-to-JSON test for **located dynamic division** is acceptance for the
[separate runtime target](integer-zero-divisors.md#located-runtime-division-failure).
Do not alter constant propagation, division dispatch, join classification, or
caller cleanup to satisfy the static checks.

## Readiness and completion

The constant-expression domain and observable checks above define a Ready
implementation target. It does not depend on the runtime target. At completion,
update the current type, typing-model, execution, and diagnostic specifications
and their checked evidence. Remove this proposal and its Ready entry. Retain
the runtime proposal until its own completion conditions pass. Update its
baseline and replace its proposal link with the current type specification.

## Related work

[Veln #2624](https://github.com/oakcask/veln/pull/2624) selected the closed
integer expression domain and excluded bindings from static admission. Keep
that boundary so optimizer improvements do not change which source is accepted.
[Veln #2155](https://github.com/oakcask/veln/pull/2155) retains a failing folded
operation and its spans. It does not propagate a value through a local binding.
The [implementation attempt in Veln #2639](https://github.com/oakcask/veln/pull/2639)
exposed the consequence: replacing `x / (1 - 1)` with a binding read preserves
runtime failure and cleanup, not the located division report. Preserve the
remaining trace contract at the IR and reporting boundaries instead of
requiring a new runtime diagnostic for this target.
