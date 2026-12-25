---
role: proposal
update-when: The proposed task failure propagation, remaining caller audit, cancellation distinction, or verification boundary changes, or the current Int zero-divisor admission, runtime diagnostics, or preservation evidence changes.
---

# Propagate Task Failures Through Join

The [public join boundary](../specification/effects.md#concurrency-calls) now
propagates every observed non-cancellation worker failure with its original
category, available source location, and cleanup context. The remaining work
applies that classification to the private HTTP/2 join adapter and audits
other resource-owning standard-library callers. This work adds no public panic
operation and does not change the `task::join` signature.

## Remaining cleanup at callers of join

The [HTTP/2 services](../specification/http2.md#propagated-worker-failures)
already attempt to close owned resources for worker failures that propagate
today. The server closes its accepted stream and listener in order, and the
client closes its current stream, while the worker failure stays primary.
Typed close errors do not stop the remaining cleanup, and abrupt close
failures are retained in attempt order. The private HTTP/2 join adapter still
returns `Err(JoinError)` for worker contract failures and `Int` division by
zero even though public `task::join` now propagates them.
Apply the public classification to the private adapter. Verify that newly propagated
failures take the existing HTTP/2 cleanup path, retain their category and
available locations, and preserve cleanup-note order. Audit other
standard-library join callers for resources they release only on returned
outcomes.

## Planned acceptance

| Case | Required observation | Evidence |
| --- | --- | --- |
| An HTTP/2 server worker fails a contract after accepting a stream | Observe the original contract failure at command exit. The owning provider observes one stream close followed by one listener close, with no later accept. Repeat with a stream close that returns `Err(NetError)`; the listener close still runs and the contract failure stays primary. | Migrate the existing `http2-service-join-failure-json` case to assert the abrupt diagnostic and scoped fake provider trace |
| An HTTP/2 client worker fails with a newly propagated failure while reusing a stream | Observe the original failure and one close through the owning provider, with no later request or reconnect. | Extend the existing JVM join/unwind evidence for the reused client stream |
| Another standard-library join caller owns a resource that is released only after a returned outcome | Propagated worker failures do not skip required release, and the original failure remains primary. | Focused caller companion or integration evidence selected by the owning boundary |

The private adapter must preserve public join's failure classification while
adding only the cleanup attempts it owns. Check contract and located division
failures independently at this adapter. Companion coverage does not replace
the host boundary or resource-owner evidence.

## Readiness and completion

The private HTTP/2 adapter change and caller audit are Ready.

To complete the proposal, pass the remaining cleanup acceptance checks and
update the HTTP/2 and affected caller specifications. Remove this page and its
catalog entry after no resource-owning join caller remains unaudited.

## Related work

[Veln #2155](https://github.com/oakcask/veln/pull/2155) preserves the
arithmetic exception category when folding leaves a located division
executable. The current public boundary follows that classification. The
private adapter must not convert panic-like failures into recoverable task
outcomes while adding its cleanup context.
