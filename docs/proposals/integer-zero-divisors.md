---
role: proposal
update-when: Located runtime diagnostics for source-admitted Int division, failure propagation through task::join, caller ownership cleanup, cancellation distinction, or acceptance evidence for those boundaries changes.
---

# Propagate Task Failures Through Join

When a task fails without cancellation, its caller cannot uniformly tell
whether `task::join` propagates the failure or returns `Err(JoinError)`.
The [current join boundary](../specification/effects.md#concurrency-calls)
returns `Err(JoinError)` for `Int` division by a runtime zero divisor and
propagates remainder by a runtime zero divisor. Propagate both original
failures as part of a general rule for non-cancellation failures, not as
an arithmetic exception. Callers that currently recover from such failures
through `Err(JoinError)` must change.

This work does not change [constant integer divisor admission](../specification/types.md#constant-integer-divisor-admission),
`Float` division, or arithmetic in contracts, `satisfy`, or schemas. It adds
no public panic operation.

## Located runtime division failure

Source-admitted `Int` division by a zero discovered at runtime, such as a
zero read from a binding, currently produces an
[unlocated JVM arithmetic failure](../specification/run-json.md#runtime-failures).
The [JVM backend trace for an immediate zero in residual typed IR](../specification/execution.md#runtime-readiness-and-host-boundaries)
does not cover that source case. Report `runtime.division_by_zero` for the
source-admitted division at the divisor expression and identify the complete
operation in a related note. Retain prior output and registered cleanup.
Keep remainder's existing diagnostic identifier and location behavior.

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
| Evaluate an ordinary `Int` division by a zero read from a binding | Report `runtime.division_by_zero` at the divisor expression with the operation as related context, retain earlier and cleanup output, and do not run later statements. | Update the existing binding-sourced division CLI case and add human diagnostic coverage |
| Join a job that divides or takes the remainder by a zero read from a binding | Propagate the original located `runtime.division_by_zero` or `runtime.remainder_by_zero` through `task::join`; do not return `Err(JoinError)`. Joining a normally completed or cancelled job keeps its existing outcome. | JVM task integration with prior output and cleanup controls |
| Join a job with a contract failure, another ordinary runtime failure such as an invalid shift, or a non-cancellation host failure | Propagate the failure with its original category and available location and cleanup context; do not return a join error. Failure-message spelling cannot change the outcome. | Contract/runtime execution examples and focused JVM host-boundary tests |
| A task joins a failed child, and its caller joins that task | Preserve the original failure across both joins; preserve cleanup context and do not execute user code following either failed join. | JVM nested-task integration with cleanup and prior-output controls |
| An HTTP/2 server worker fails a contract after accepting a stream | Observe the original contract failure at command exit. The owning provider observes one stream close followed by one listener close, with no later accept. Repeat with a stream close that returns `Err(NetError)`; the listener close still runs and the contract failure stays primary. | Migrate the existing `http2-service-join-failure-json` case to assert the abrupt diagnostic and scoped fake provider trace |
| An HTTP/2 client worker fails abruptly with a stream retained from an earlier request | The owning provider observes one close for that stream and no later request or reconnect; the worker failure stays primary even if close returns `Err(NetError)`. A returned task outcome still uses the existing typed error contract. | JVM join integration with scoped fake provider, a reused stream, and a pending later request |
| A task returns an application `Err`, completes normally, is cancelled, or its join wait is interrupted | Preserve `Ok(Err(error))`, `Ok(value)`, and the existing cancellation/interruption join errors, respectively. An observed non-cancellation failure is not relabeled solely because cancellation was requested. | Task outcome and controlled cancellation/interruption integration cases |

The task result signature is unchanged; the changed join failure projection
is a runtime boundary, not a new typing rule. Require independent JVM evidence
for contract and host failures, nested joins, cancellation/interruption
controls, and cleanup preservation. Update existing task companions that
currently expect a contract failure to become a join error. Companion coverage
does not replace the independently identified host-boundary cases above.
Update both JVM division-through-join regressions to expect propagation
instead of a join error: one uses a zero read from a binding, and the other
injects an immediate zero into the worker's typed IR after source checking.
When the second failure propagates, the join must preserve both source
locations. Audit other standard-library joins for cleanup that previously
depended on receiving a result. Update the current effect, execution, HTTP/2,
and diagnostic specifications with the resulting runtime boundary.

## Readiness and completion

The choice is resolved: non-cancellation failures propagate through join;
`JoinError` retains cancellation and wait interruption. The runtime division
diagnostic, propagation, and caller cleanup changes above are Ready. Passing
their acceptance checks and updating current specifications are completion
conditions.

## Related work

[Veln #2155](https://github.com/oakcask/veln/pull/2155) preserves the host
arithmetic exception category for a located division failure. That is
evidence that changing how join handles it is a contract change, not an
emitter correction. Converting every failure to a join error is rejected
because it makes non-cancellation failures recoverable task outcomes. Callers
can return typed errors for outcomes that should remain recoverable.
