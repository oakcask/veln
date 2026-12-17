---
role: proposal
update-when: The proposed Int zero-divisor admission, task failure propagation, ownership cleanup, cancellation distinction, or verification boundary changes.
---

# Align Integer Zero-Divisors and Task Failure Propagation

A zero divisor has different consequences depending on whether the programmer
uses `/` or `%`. A caller can check a `task::join` result and recover from a
zero divisor in division but not in remainder. Align that boundary for
ordinary executable `Int` expressions, and make task failure propagation
consistent for panic-like failures generally. Do not change `Float` division
or arithmetic admission inside contracts, `satisfy`, or schema-specific
expressions. This proposal adds no public panic operation.

## Current behavior and decision

[Operator diagnostics](../specification/types.md#operators-and-diagnostics)
reject an integer literal zero for `%`, not for `/`. The
[task join boundary](../specification/effects.md#concurrency-calls) returns
`Err(JoinError)` for `Int` division by zero and propagates remainder by zero
as a runtime failure. Both can already produce located diagnostics at the
program entry boundary.

Reject either operator when its `Int` divisor is a constant expression that
evaluates to zero. For a zero that is only known at runtime, propagate a
located runtime failure for both operators, including through `task::join`.
Keep the two failure identifiers distinct. The selected task boundary below
applies to failures generally, rather than adding an arithmetic-only exception.
Existing callers that recover from failed division jobs through
`Err(JoinError)` must change.

## Task failure boundary

`task::join` does not catch panic-like task failures as recoverable join
results. When it observes an ordinary runtime failure, a contract failure, or
another non-cancellation host failure from the task, propagate that failure.
Preserve its original category, available source locations, and cleanup-related
context. Do not replace it with `Err(JoinError)` or reclassify a contract or host
failure as an arithmetic failure. Message text does not determine the category.
This rule also applies when a task fails while joining another failed task.

Normal completion returns `Ok(value)`, including `Ok(Err(error))` when the
task's value is itself a `Result::Err`. Task cancellation and interruption of
the join wait retain their existing `Err(JoinError)` outcomes and cancellation
classification. The existing cooperative cancellation and cleanup rules still
apply. When join observes a non-cancellation failure, a cancellation request
alone must not relabel it as cancellation; this does not require a task that
has already reached a cancellation outcome to execute further user code.

Contract failures currently become join errors, as do host failures outside
the ordinary runtime-failure class. Their propagation is part of this target,
not an unspecified follow-up. Typed application errors remain task values;
callers that need recoverable computation outcomes should return those values.

### Cleanup at callers of join

A caller that owns a resource across a join must not rely on a returned
`JoinError` to release it on a propagated failure. The standard HTTP/2
[server and client](../specification/http2.md#connection-drivers-and-services)
currently release their streams in the returned-result path. On a propagated
worker failure, the server attempts to close the accepted stream and then the
listener, once each, through the provider that owns them. It does not accept
another stream. The client attempts to close its current stream once, including
when it reused that stream. It does not dispatch another request. Neither
service returns a typed `JoinFailure` for a propagated worker failure.

The worker failure remains primary even if a close fails. A returned
`Err(NetError)` from a close cannot turn the abrupt path into a returned
`NetworkFailure` or prevent remaining cleanup. An abrupt cleanup failure
follows the existing [deferred-cleanup failure ordering](../specification/execution.md#runtime-readiness-and-host-boundaries).
This does not change the precedence of typed close errors when the service
returns a result, including when join returns a cancellation error.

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

## Planned acceptance

| Case | Required observation | Evidence |
| --- | --- | --- |
| `x / 0`, `x % 0`, `x / (1 - 1)`, `x % (1 - 1)`, where `x: Int` | Reject at the zero divisor, with the operation as related context. Division uses `type.division_by_zero`; remainder keeps `type.remainder_by_zero`. | Executable typing fixtures and human/JSON checker cases |
| `x / 1`, `x % -1`, `x / (2 - 1)` with `x: Int` | Accept statically; a nonzero constant divisor remains valid. | Accepted typing fixtures and checker cases |
| `x / z`, `x % z`, with a local binding `z = 1 - 1` | Accept statically; binding references are outside the constant-expression domain. Execution with zero fails at runtime. | Checker and JVM cases |
| Zero constant divisor in an unexecuted branch; nested zero division; wrapping arithmetic that yields a zero divisor | Reject the zero constant divisor at its expression span, including nested operations. | Human/JSON checker cases and executable typing fixtures |
| Direct `Int` computation with a zero divisor known only at evaluation | Raise `runtime.division_by_zero` or `runtime.remainder_by_zero`; retain operation/divisor location and existing unwind and cleanup behavior. | JVM execution and diagnostic cases, including a zero obtained through a binding |
| Join a job that encounters the same computed zero | Propagate the same runtime failure through `task::join`; do not return `Err(JoinError)`. Joining a normally completed or cancelled job keeps its existing outcome. | JVM task integration with prior output and cleanup controls |
| Join a job with a contract failure, another ordinary runtime failure such as an invalid shift, or a non-cancellation host failure | Propagate the failure with its original category and available location and cleanup context; do not return a join error. Failure-message spelling cannot change the outcome. | Contract/runtime execution examples and focused JVM host-boundary tests |
| A task joins a failed child, and its caller joins that task | Preserve the original failure across both joins; preserve cleanup context and do not execute user code following either failed join. | JVM nested-task integration with cleanup and prior-output controls |
| An HTTP/2 server worker fails a contract after accepting a stream | Observe the original contract failure at command exit. The owning provider observes one stream close followed by one listener close, with no later accept. Repeat with a stream close that returns `Err(NetError)`; the listener close still runs and the contract failure stays primary. | Migrate the [existing HTTP/2 JVM join case](../../examples/specification/run/http2-service-join-failure-json/case.toml) to assert the abrupt diagnostic and scoped fake provider trace |
| An HTTP/2 client worker fails abruptly with a stream retained from an earlier request | The owning provider observes one close for that stream and no later request or reconnect; the worker failure stays primary even if close returns `Err(NetError)`. A returned task outcome still uses the existing typed error contract. | JVM join integration with scoped fake provider, a reused stream, and a pending later request |
| A task returns an application `Err`, completes normally, is cancelled, or its join wait is interrupted | Preserve `Ok(Err(error))`, `Ok(value)`, and the existing cancellation/interruption join errors, respectively. An observed non-cancellation failure is not relabeled solely because cancellation was requested. | Task outcome and controlled cancellation/interruption integration cases |
| `1.0 / 0.0`, and zero in contract and schema arithmetic | Preserve arithmetic admission and evaluation rules; failures crossing join follow the task failure boundary above. | Float, contract, and schema controls |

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

The task result signature is unchanged; the changed join failure projection
is a runtime boundary, not a new typing rule. Require independent JVM evidence
for contract and host failures, nested joins, cancellation/interruption
controls, and cleanup preservation. Update existing task companions that
currently expect a contract failure to become a join error. Companion coverage
does not replace the independently identified host-boundary cases above.
Use a binding-sourced zero in the existing JVM division-through-join
regression so it still reaches the runtime boundary instead of being rejected
by the new admission rule. Audit other standard-library joins for cleanup that
previously depended on receiving a result.

## Readiness and completion

The runtime choice is resolved: panic-like failures propagate through join;
`JoinError` retains cancellation and wait interruption. The constant-expression
domain, diagnostics, and acceptance routes above define a Ready implementation
target. Passing those checks and updating current specifications are completion
conditions. This proposal does not change current behavior until implemented.

## Related work

[Veln #1800](https://github.com/oakcask/veln/pull/1800) preserves signed
remainder and gives predicate arithmetic its own failure classification.
This proposal retains that separate boundary rather than applying ordinary
expression admission to predicates. [Veln #2155](https://github.com/oakcask/veln/pull/2155)
preserves the arithmetic exception category when folding leaves a located
division executable. That is evidence that changing join behavior is a
contract change, not just an emitter correction. The selected propagation
contract must agree for folded and dynamic inputs. Converting every failure
to a join error is rejected because it makes panic-like failures recoverable
task outcomes; a checker-only change would leave dynamic zero divisors
asymmetric. No new operator spelling or formatter rule is needed.
