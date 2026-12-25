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

Extend `task::join`'s existing propagation of ordinary runtime failures to
`Int` division by zero, contract failures, and other non-cancellation host
failures that currently return `Err(JoinError)`.
Preserve the original failure category, available source locations, and
cleanup-related context. Do not replace the failure with `Err(JoinError)` or
reclassify a contract or host failure as an arithmetic failure. Message text
does not determine the category.
This rule also applies when a task fails while joining another failed task.

Preserve the classification of returned worker values, including
`Ok(Err(error))` for a worker that completes with an application error unless
a recorded cancellation request takes precedence. Preserve the existing
outcomes for worker cancellation and interrupted waits, including unwind when
cancellation is delivered to the waiting task. A cancellation request alone
must not relabel an observed non-cancellation worker failure as cancellation.

Typed application errors remain task values; callers that need recoverable
computation outcomes should return those values.

### Cleanup at callers of join

The [HTTP/2 services](../specification/http2.md#propagated-worker-failures)
already attempt to close owned resources for worker failures that propagate
today. The server closes its accepted stream and listener in order, and the
client closes its current stream, while the worker failure stays primary.
Typed close errors do not stop the remaining cleanup, and abrupt close
failures are retained in attempt order. The private HTTP/2 join adapter and
public `task::join` remain separate classification boundaries.
Apply the proposed classification to both. Verify that newly propagated
failures take the existing HTTP/2 cleanup path, retain their category and
available locations, and preserve cleanup-note order. Audit other
standard-library join callers for resources they release only on returned
outcomes. Nested joins and cancellation classification remain part of that
future work, not the completed HTTP/2 cleanup slice.

## Planned acceptance

| Case | Required observation | Evidence |
| --- | --- | --- |
| Join a job that divides by zero read from a binding; use remainder by zero as an already-propagating control | Propagate the original located failure through `task::join`; do not return `Err(JoinError)`. Joining a normally completed or cancelled job keeps its existing outcome. | JVM task integration with prior output and cleanup controls |
| Join a job with a contract failure or another non-cancellation host failure; use invalid shift as an already-propagating control | Propagate the failure with its original category and available location and cleanup context; do not return a join error. Failure-message spelling cannot change the outcome. | Contract/runtime execution examples and focused JVM host-boundary tests |
| A task joins a failed child, and its caller joins that task | Preserve the original failure across both joins; preserve cleanup context and do not execute user code following either failed join. | JVM nested-task integration with cleanup and prior-output controls |
| An HTTP/2 server worker fails a contract after accepting a stream | Observe the original contract failure at command exit. The owning provider observes one stream close followed by one listener close, with no later accept. Repeat with a stream close that returns `Err(NetError)`; the listener close still runs and the contract failure stays primary. | Migrate the existing `http2-service-join-failure-json` case to assert the abrupt diagnostic and scoped fake provider trace |
| An HTTP/2 client worker fails with a newly propagated failure while reusing a stream | Observe the original failure and one close through the owning provider, with no later request or reconnect. | Extend the existing JVM join/unwind evidence for the reused client stream |
| A task returns an application `Err`, completes normally, is cancelled, or its join wait is interrupted | Preserve the existing value, cancellation, and interruption outcomes. An observed non-cancellation failure is not relabeled solely because cancellation was requested. | Task outcome and controlled cancellation/interruption integration cases |
| `1.0 / 0.0`, and zero in contract and schema arithmetic | Preserve arithmetic admission and evaluation rules; failures crossing join follow the task failure boundary above. | Float, contract, and schema controls |

The task result signature is unchanged; the changed join failure projection
is a runtime boundary, not a new typing rule. Require independent JVM evidence
for contract and host failures, nested joins, cancellation/interruption
controls, and cleanup preservation. Check each newly propagated failure
category at both join boundaries. Update existing task companions that
currently expect a contract failure to become a join error. Companion coverage
does not replace the independently identified host-boundary cases above.
Use a binding-sourced zero for the JVM division-through-join regression so
it passes the current static divisor check and reaches the runtime boundary.
Update the current execution, effect, HTTP/2, and diagnostic specifications
to reflect the new classification and its effect on resource-owning callers.

## Readiness and completion

The remaining join outcome changes and caller audit are Ready.

To complete the proposal, pass the runtime acceptance checks and update the
current specifications. Verify that the
[existing located diagnostic](../specification/run-json.md#runtime-failures)
survives a join with a binding-sourced divisor, independently of static
admission.

## Related work

[Veln #2155](https://github.com/oakcask/veln/pull/2155) preserves the
arithmetic exception category when folding leaves a located division
executable. That is evidence that changing join behavior is a contract change,
not just an emitter correction. Preserve the original failure category and
available locations regardless of whether the backend receives an immediate
or a binding-sourced zero. Converting every failure to a join error is rejected
because it would make panic-like failures recoverable task outcomes.
