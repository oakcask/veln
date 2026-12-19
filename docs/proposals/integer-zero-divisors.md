---
role: proposal
update-when: The proposed located runtime Int division failure, task failure propagation, ownership cleanup, cancellation distinction, or verification boundary changes.
---

# Locate Runtime Division Failures and Propagate Task Failures

The [current join boundary](../specification/effects.md#concurrency-calls)
returns `Err(JoinError)` for `Int` division by zero and propagates remainder
by zero as a runtime failure. Propagate both failures under the same rule for
non-cancellation failures. This work adds no public panic operation. Static
admission belongs to the separate
[constant divisor proposal](constant-integer-divisor-admission.md). Do not
change `Float` division or arithmetic admission inside contracts, `satisfy`,
or schemas.

## Located runtime division failure

An executable `Int` division by zero read from a binding currently reports an
unlocated JVM arithmetic failure. The located report for a
[closed divisor that folds to immediate zero](../specification/execution.md#runtime-readiness-and-host-boundaries)
does not cover a binding read. For a zero established only at execution,
report `runtime.division_by_zero` at the divisor and identify the complete
operation in a related note. Preserve earlier output and registered cleanup.
Keep remainder's existing identifier and location behavior.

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

## Planned acceptance

| Case | Required observation | Evidence |
| --- | --- | --- |
| Run ordinary `Int` division with a zero read from a binding | Fail with `runtime.division_by_zero` at the divisor and a related note on the operation. Preserve earlier output and cleanup; do not run later statements. | Human and JSON source-to-JVM cases; an injected immediate-zero IR test does not cover this case |
| Join a job that divides or takes the remainder by zero read from a binding | Propagate the original located failure through `task::join`; do not return `Err(JoinError)`. Joining a normally completed or cancelled job keeps its existing outcome. | JVM task integration with prior output and cleanup controls |
| Join a job with a contract failure, another ordinary runtime failure such as an invalid shift, or a non-cancellation host failure | Propagate the failure with its original category and available location and cleanup context; do not return a join error. Failure-message spelling cannot change the outcome. | Contract/runtime execution examples and focused JVM host-boundary tests |
| A task joins a failed child, and its caller joins that task | Preserve the original failure across both joins; preserve cleanup context and do not execute user code following either failed join. | JVM nested-task integration with cleanup and prior-output controls |
| An HTTP/2 server worker fails a contract after accepting a stream | Observe the original contract failure at command exit. The owning provider observes one stream close followed by one listener close, with no later accept. Repeat with a stream close that returns `Err(NetError)`; the listener close still runs and the contract failure stays primary. | Migrate the existing `http2-service-join-failure-json` case to assert the abrupt diagnostic and scoped fake provider trace |
| An HTTP/2 client worker fails abruptly with a stream retained from an earlier request | The owning provider observes one close for that stream and no later request or reconnect; the worker failure stays primary even if close returns `Err(NetError)`. A returned task outcome still uses the existing typed error contract. | JVM join integration with scoped fake provider, a reused stream, and a pending later request |
| A task returns an application `Err`, completes normally, is cancelled, or its join wait is interrupted | Preserve `Ok(Err(error))`, `Ok(value)`, and the existing cancellation/interruption join errors, respectively. An observed non-cancellation failure is not relabeled solely because cancellation was requested. | Task outcome and controlled cancellation/interruption integration cases |
| `1.0 / 0.0`, and zero in contract and schema arithmetic | Preserve arithmetic admission and evaluation rules; failures crossing join follow the task failure boundary above. | Float, contract, and schema controls |

The task result signature is unchanged; the changed join failure projection
is a runtime boundary, not a new typing rule. Require independent JVM evidence
for contract and host failures, nested joins, cancellation/interruption
controls, and cleanup preservation. Update existing task companions that
currently expect a contract failure to become a join error. Companion coverage
does not replace the independently identified host-boundary cases above.
Use a binding-sourced zero for the JVM division-through-join regression so
it reaches the runtime boundary regardless of the separate static target.
Audit other standard-library joins for cleanup that previously depended on
receiving a result. Update the current execution, effect, HTTP/2, and
diagnostic specifications with the implemented runtime boundary.

## Readiness and completion

The located dynamic diagnostic and the join outcome rules are Ready. Verify
location preservation with a binding-sourced divisor, independently of static
admission. Passing the runtime acceptance checks and updating the current
specifications are completion conditions. If the static proposal is still
open at that point, update its runtime preservation baseline and replace its
links to this proposal with current specifications.

## Related work

[Veln #2155](https://github.com/oakcask/veln/pull/2155) preserves the
arithmetic exception category when folding leaves a located division
executable. That is evidence that changing join behavior is a contract change,
not just an emitter correction. Preserve the original failure category and
available locations regardless of whether the backend receives an immediate
or a binding-sourced zero. Converting every failure to a join error is rejected
because it makes panic-like failures recoverable task outcomes. A checker-only
change would leave the dynamic zero-divisor cases asymmetric.
