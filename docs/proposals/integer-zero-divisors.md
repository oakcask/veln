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

Recommend rejecting an `Int` zero literal for either operator. For a zero
that is only known at runtime, recommend propagating a located runtime
failure for both operators, including through `task::join`. Keep the two
failure identifiers distinct. This preserves the remainder policy and
avoids treating an arithmetic fault as cancellation or a recoverable task
outcome. Approval of the join change is still open: existing callers can
branch on `Err(JoinError)` for a failed division job. An alternative is to
keep that recovery and convert remainder faults into join errors as well.
A checker-only change would catch the literal case, but would leave computed
zeros asymmetric. Select the runtime contract before marking this Ready.

## Planned acceptance for the recommended contract

| Case | Required observation | Evidence |
| --- | --- | --- |
| `x / 0`, `x % 0`, where `x: Int` | Reject at the zero divisor, with the operation as related context. Division uses `type.division_by_zero`; remainder keeps `type.remainder_by_zero`. | Executable typing fixtures and human/JSON checker cases |
| `x / 1`, `x % -1`, `x / (1 - 1)` with `x: Int` | Accept statically. Closed and dynamic computation do not become literal-only checks. | Accepted typing fixtures and checker cases |
| Direct `Int` computation with a zero divisor known only at evaluation | Raise `runtime.division_by_zero` or `runtime.remainder_by_zero`; retain operation/divisor location and existing unwind and cleanup behavior. | JVM execution and diagnostic cases, including a foldable zero expression |
| Join a job that encounters the same computed zero | Propagate the same runtime failure through `task::join`; do not return `Err(JoinError)`. Joining a normally completed or cancelled job keeps its existing outcome. | JVM task integration with prior output and cleanup controls |
| `1.0 / 0.0`, and zero in contract and schema arithmetic | No change to their respective static and runtime rules. | Float, contract, and schema controls |

At completion, extend the `literal_operator_operand` judgment for `Divide`
with a nonzero-integer premise. Keep `op_arithmetic` as the result rule for
completed same-type operands. Compare the generated rule view and add
accepted and rejected fixtures that distinguish literal zero from a valid
literal. Use source checks for computed and `Float` zeros and checked runtime
examples for failure projection; the literal judgment does not evaluate
expressions. Update the typing README and the current type, execution,
effect, and diagnostic specifications with the implemented contract.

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
