---
role: proposal
update-when: The proposed task join-error classifier effect, accepted error identity, or classification evidence changes.
---

# Make Join Error Classification Pure

Make `task::join_error_is_cancelled(error: JoinError) -> Bool` callable
without `concurrency`. This operation observes an already returned value,
not a live task or cancellation token. Code that receives a join error can
therefore classify it in a pure function. Keep the
same qualified name and opaque argument type.

## Proposed contract

The classifier returns `true` exactly for cancellation as represented by the
existing `JoinError` value. It returns `false` for other `JoinError` values.
It contributes no invocation effect, even when evaluating the expression
that supplies `error` contributes an effect. It does not join, interrupt,
mutate a task, or dispatch to a handler. `task::join` and `task::cancel` keep
their existing `concurrency` effect and runtime behavior. This is not a
redesign of `JoinError` into a source ADT or a change to failure categories.

| Case | Required observation | Evidence |
| --- | --- | --- |
| Classify a `JoinError` parameter in a public pure function | Admit and return `Bool` with an empty invocation row. | Accepted typing fixture and compiler comparison |
| Pass an unrelated nominal or a String, or supply the wrong argument count | Refuse; do not add invocation effects. | Rejected typing fixtures and compiler comparison |
| Evaluate an effectful expression to obtain the `JoinError` | Preserve the operand's effects; the classifier itself is pure. | Compiler effect observation |
| Pass a cancelled and a non-cancelled failed join result | Observe `true` and `false`, respectively; repeating the call reports the same classification. | Standard-library companion with scoped Veln support for ordering |

At completion, change the row in `runtime_task_join_error_is_cancelled`,
add accepted and rejected fixtures that distinguish the new row from the old,
and independently compare selected calls with the compiler. Audit public
effect declarations and the compiler-known descriptor without changing host
join or cancellation behavior. Update the typing README and the current
[effects specification](../specification/effects.md#concurrency-calls).
No call syntax or formatter change is needed.

## Related work

[Veln #2610](https://github.com/oakcask/veln/pull/2610) added an independent
comparison for the existing classifier. Its separate fixed `JoinError`
signature models neither task state nor waiting; use that same separation
for the pure invocation. The current JVM implementation reads the stored
classification from the error. The public API should describe that value
observation rather than inherit the producing operation's effect. Retaining
`concurrency` on the classifier would make sense only if it consulted a
live task; that behavior is explicitly out of scope.
