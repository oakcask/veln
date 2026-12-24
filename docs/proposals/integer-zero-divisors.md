---
role: proposal
update-when: The proposed task failure propagation, remaining caller audit, cancellation distinction, or verification boundary changes, or the current Int zero-divisor admission, runtime diagnostics, or preservation evidence changes.
---

# Propagate Task Failures Through Join

The [current join boundary](../specification/effects.md#concurrency-calls)
returns `Err(JoinError)` for `Int` division by zero and propagates remainder
by zero as a runtime failure. Propagate both failures under the same rule for
non-cancellation failures. This work adds no public panic operation. Ordinary
`Int` expressions already reject
[constant-zero divisors](../specification/types.md#constant-integer-divisors)
before execution. Zero from a binding can still reach either runtime operation.
Do not change `Float` division or arithmetic admission inside contracts,
`satisfy`, or schemas.

## Task failure boundary

Extend the existing propagation of ordinary runtime failures to failures
that join currently returns as non-cancelled `Err(JoinError)`: `Int` division
by zero, contract failures, and other non-cancellation host failures. All
propagated failures retain their original category, available source
locations, and cleanup-related context. Message text does not determine the
category. This rule also applies when a task fails while joining another
failed task.

Preserve the classification of returned worker values. When join classifies
a value, a recorded worker cancellation request takes priority and produces a
cancelled `Err(JoinError)` even if the worker returned normally. Without such a
request, join returns `Ok(value)`, including `Ok(Err(error))` when the worker's
value is itself a `Result::Err`. A worker that unwinds on cancellation and an
interrupted wait that returns retain their distinct `Err(JoinError)` outcomes. Cancellation
of the task performing the join still unwinds that task when delivered; it is
not a returned join error. When join observes a non-cancellation worker
failure, a cancellation request alone must not relabel it as cancellation.
This does not require a task that has already reached a cancellation outcome
to execute further user code.

Contract failures currently become join errors, as do host failures outside
the ordinary runtime-failure class. Their propagation is part of this target,
not an unspecified follow-up. Typed application errors remain task values;
callers that need recoverable computation outcomes should return those values.

### Cleanup at callers of join

The standard [HTTP/2 services](../specification/http2.md#connection-drivers-and-services)
already attempt to close owned resources on worker failures that propagate
today and keep close diagnostics separate from stored task failures. When the
failure classification changes, extend the HTTP/2 join boundary to run those
same close attempts for the newly propagated worker failures. Preserve each
failure's category and available location through cleanup. Verify that the
[cleanup notes remain local to each propagation](../specification/execution.md#runtime-readiness-and-host-boundaries).
Keep the current controls for already-propagating failures. Cancellation of the
waiting service before it observes the worker outcome and failure in its wait
observer remain outside that cleanup boundary. Audit other standard-library
callers for resources they release only on returned outcomes.

## Planned acceptance

| Case | Required observation | Evidence |
| --- | --- | --- |
| Join a job that divides by zero read from a binding; retain remainder by zero as an already-propagating control | Propagate the original located failure through `task::join`; do not return `Err(JoinError)`. Joining a normally completed or cancelled job keeps its existing outcome. | JVM task integration with prior output and cleanup controls |
| Join a job with a contract failure or a non-cancellation host failure; retain invalid shift as an already-propagating runtime control | Propagate the failure with its original category and available location and cleanup context; do not return a join error. Failure-message spelling cannot change the outcome. | Contract/runtime execution examples and focused JVM host-boundary tests |
| A task joins a failed child, and its caller joins that task | Preserve the original failure across both joins; preserve cleanup context and do not execute user code following either failed join. | JVM nested-task integration with cleanup and prior-output controls |
| Two joiners observe the same worker that fails on a binding-sourced zero divisor; the first joiner adds a failing defer | The first joiner propagates the located division diagnostic with the new cleanup note. Joining the original worker again reports the same located diagnostic and only the worker's own notes. | JVM join integration with a failing defer and a separate join of the original worker |
| An HTTP/2 server worker fails a contract after accepting a stream | Observe the original contract failure at command exit instead of a typed `JoinFailure`. It takes the existing abrupt cleanup path, so the server attempts to close the stream, then the listener, and does not accept again. | Change the classification control in `http2-service-join-failure-json` when contracts propagate and retain the current abrupt cleanup evidence |
| A task returns an application `Err` or another value | Preserve `Ok(Err(error))` or `Ok(value)` without a recorded worker cancellation request. If a request was recorded when join classifies the value, preserve a cancelled `Err(JoinError)` even though the worker returned normally. | JVM returned-value controls with a cancellation request before the worker publishes `7` |
| The worker is cancelled, a host interrupt wakes the wait without delivering task cancellation, or cancellation is delivered to the waiting task | Preserve the cancelled worker's join error, the non-cancelled interrupted join error, and the waiting task's unwind, respectively. Do not relabel an observed non-cancellation worker failure solely because cancellation was requested. | Controlled cancellation and interruption integration cases |
| `1.0 / 0.0`, and zero in contract and schema arithmetic | Preserve arithmetic admission and evaluation rules; failures crossing join follow the task failure boundary above. | Float, contract, and schema controls |

The task result signature is unchanged; the changed join failure projection
is a runtime boundary, not a new typing rule. Require independent JVM evidence
for contract and host failures, nested joins, cancellation/interruption
controls, and cleanup preservation. Update existing task companions that
currently expect a contract failure to become a join error. Companion coverage
does not replace the independently identified host-boundary cases above.
Use a binding-sourced zero for the JVM division-through-join regression so
it passes the current static divisor check and reaches the runtime boundary.
Update the current execution, effect, and diagnostic specifications with
the implemented runtime boundary, and align the HTTP/2 join outcome reference.

## Readiness and completion

The remaining join outcome rules and caller audit are Ready. Verify that the
[existing located diagnostic](../specification/run-json.md#runtime-failures)
survives a join with a binding-sourced divisor, independently of static
admission. Passing the runtime acceptance checks and updating the current
specifications are completion conditions.

## Related work

[Veln #2155](https://github.com/oakcask/veln/pull/2155) preserves the
arithmetic exception category when folding leaves a located division
executable. That is evidence that changing join behavior is a contract change,
not just an emitter correction. Preserve the original failure category and
available locations regardless of whether the backend receives an immediate
or a binding-sourced zero. Converting every failure to a join error is rejected
because it would make panic-like failures recoverable task outcomes.
