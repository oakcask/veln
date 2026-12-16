---
role: proposal
update-when: The proposed Int zero-divisor admission, task failure classification, or arithmetic verification boundary changes.
---

# Align Integer Zero-Divisor Handling

A zero divisor has different consequences depending on whether the programmer
uses `/` or `%`. A caller can check a `task::join` result and recover from a
zero divisor in division but not in remainder. Align that boundary for
ordinary executable `Int` expressions. Do not change `Float` division or
arithmetic inside contracts, `satisfy`, or schema-specific expressions.

## Current behavior and decision

[Operator diagnostics](../specification/types.md#operators-and-diagnostics)
reject an integer literal zero for `%`, not for `/`. The
[task join boundary](../specification/effects.md#concurrency-calls) returns
`Err(JoinError)` for `Int` division by zero and propagates remainder by zero
as a runtime failure. Both can already produce located diagnostics at the
program entry boundary.

Reject either operator when its `Int` divisor is a constant expression that
evaluates to zero. For a zero that is only known at runtime, recommend
propagating a located runtime failure for both operators, including through
`task::join`. Keep the two failure identifiers distinct. This preserves the remainder policy and
avoids treating an arithmetic fault as cancellation or a recoverable task
outcome. Approval of the join change is still open: existing callers can
branch on `Err(JoinError)` for a failed division job. An alternative is to
keep that recovery and convert remainder faults into join errors as well.
A checker-only change would catch constant zero divisors, but would leave
dynamic zeros asymmetric. Select the runtime contract before marking this Ready.

## Constant-expression admission

For this proposal, an integer constant expression consists of `Int` literals,
parentheses, unary `-` or `~`, and binary arithmetic, remainder, bitwise, or
shift operations whose operands are themselves integer constant expressions.
Evaluate these expressions using the existing
[executable integer rules](../specification/types.md#executable-integer-evaluation),
including signed 64-bit wrapping. A reference to a binding, a call, or another
dynamic expression is outside this domain. Constant propagation through
bindings and function evaluation are not part of this proposal.

After operand types are established, reject `/` and `%` when the divisor is
in this domain and successfully evaluates to zero. The dividend need not be
constant. Report the divisor expression as the primary span and the enclosing
operation as related context. This admission rule is independent of optimizer
settings or later improvements to constant propagation. It applies even in a
branch that will not execute, consistent with existing source checking.

A failed constant evaluation does not produce a value. Check nested division
and remainder for their own zero divisors; for example, `x / (1 / (1 - 1))`
reports the inner zero divisor. A computed invalid shift retains its existing
runtime failure policy. This proposal does not extend the static rejection
rules for shifts.

## Planned acceptance for the recommended contract

| Case | Required observation | Evidence |
| --- | --- | --- |
| `x / 0`, `x % 0`, `x / (1 - 1)`, `x % (1 - 1)`, where `x: Int` | Reject at the zero divisor, with the operation as related context. Division uses `type.division_by_zero`; remainder keeps `type.remainder_by_zero`. | Executable typing fixtures and human/JSON checker cases |
| `x / 1`, `x % -1`, `x / (2 - 1)` with `x: Int` | Accept statically; a nonzero constant divisor remains valid. | Accepted typing fixtures and checker cases |
| `x / z`, `x % z`, with a local binding `z = 1 - 1` | Accept statically; binding references are outside the constant-expression domain. Execution with zero fails at runtime. | Checker and JVM cases |
| Zero constant divisor in an unexecuted branch; nested zero division; wrapping arithmetic that yields a zero divisor | Reject the zero constant divisor at its expression span, including nested operations. | Human/JSON checker cases and executable typing fixtures |
| Direct `Int` computation with a zero divisor known only at evaluation | Raise `runtime.division_by_zero` or `runtime.remainder_by_zero`; retain operation/divisor location and existing unwind and cleanup behavior. | JVM execution and diagnostic cases, including a zero obtained through a binding |
| Join a job that encounters the same computed zero | Propagate the same runtime failure through `task::join`; do not return `Err(JoinError)`. Joining a normally completed or cancelled job keeps its existing outcome. | JVM task integration with prior output and cleanup controls |
| `1.0 / 0.0`, and zero in contract and schema arithmetic | No change to their respective static and runtime rules. | Float, contract, and schema controls |

At completion, extend the executable typing model with a constant-integer
expression judgment and a divisor-admission judgment for `Divide` and
`Remainder`. Replace the literal-only remainder premise with the new boundary;
retain literal checks for shift counts. Keep `op_arithmetic` as the result
rule for completed same-type operands. Compare the generated rule view and
add accepted and rejected fixtures that distinguish zero constant expressions,
nonzero constants, and dynamic expressions. Extend the model inputs as needed
rather than counting computed divisors as covered by a literal judgment.
Use source checks for `Float`, invalid-shift, and branch controls, and checked
runtime examples for dynamic failure projection. Update the typing README and
the current type, execution, effect, and diagnostic specifications with the
implemented contract.

## Related work

[Veln #1800](https://github.com/oakcask/veln/pull/1800) preserves signed
remainder and gives predicate arithmetic its own failure classification.
This proposal retains that separate boundary rather than applying ordinary
expression admission to predicates. [Veln #2155](https://github.com/oakcask/veln/pull/2155)
preserves the arithmetic exception category when folding leaves a located
division executable. That is evidence that changing join behavior is a
contract change, not just an emitter correction. Either runtime option must
continue to agree for folded and dynamic inputs. No new operator spelling or
formatter rule is needed.
