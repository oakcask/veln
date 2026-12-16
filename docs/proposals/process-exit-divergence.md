---
role: proposal
update-when: The proposed process exit typing, divergence scope, effect preservation, or lowering acceptance changes.
---

# Use Process Termination in a Value Position

A branch that terminates the process cannot supply a value to its caller.
Nevertheless, `process::exit` currently has the
[static result `()`](../specification/effects.md#process-calls). Thus a
program cannot use it as the final expression of a function returning `Int`,
or as the non-returning arm of a branch producing an `Int`. This proposal
seeks admission without substituting a dummy result.

## Design decision

Prefer divergence for a selected `process::exit` invocation: after checking
the `Int` argument and the `process` effect, the expression may occupy a
value position without contributing a value type to branch inference. A
reachable sibling still supplies its ordinary type. This must not make a
function that reaches `()` assignable to a function returning `Int`.
Process termination and status clamping must remain unchanged. This typing
change does not create a handleable process effect or guarantee cleanup on
host termination.

The choice between a selected-call judgment and a general bottom type is
open. A selected-call judgment limits the change and needs no new type
syntax, but cannot capture a diverging callback or describe an inferred
wrapper's signature without special rules. A general `Never` would express
those cases but needs rules for function types, pure and effectful callables,
structural assignability, artifacts, and unreachable branch inference.
Before Ready, choose the scope (including aliases and inferred functions
with only diverging tails). If a surface type is chosen, specify its spelling,
resolution, canonical formatting and preservation rules in this proposal
before implementation. Do not make an all-diverging expression silently
infer an arbitrary concrete result.

## Planned acceptance for either design

| Case | Required observation | Evidence |
| --- | --- | --- |
| `fn abort() -> Int effects [process]` with tail `process::exit(7)` | Accept; do not synthesize or execute a dummy `Int`. | Accepted typing fixture and checker/lowering evidence |
| `if` in an `Int`-returning function, with one branch returning `1` and the other exiting | Accept with an `Int` result; on the terminating path, preserve the process status and do not evaluate following user code. | Typing fixture and subprocess execution example |
| Wrong exit argument, or a public function with no `process` declaration | Refuse at the normal argument or effect boundary. | Rejected typing fixtures and checker evidence |
| Replace the terminating branch with `()` | Incompatible result type still fails. | Rejected typing fixture and checker evidence |

At completion, update the resolved `runtime_process_exit` signature and/or
add a selected-invocation divergence judgment, according to the chosen
scope. Include exact accepted and rejected expressions that distinguish
divergence from Unit, check effect retention and branch type selection, and
review the rule projection diff. Test actual status in a subprocess; typed
admission does not establish termination. Update the typing README and the
current prose on result checking, effects, and execution.

## Related work

[Veln #2613](https://github.com/oakcask/veln/pull/2613) deliberately compares
the selected fixed process signatures without executing anything. It supplies
the current selection, argument and effect evidence, but does not model
termination across a value boundary. The existing
`examples/specification/run/process-exit-status/` case
executes a Unit-typed entry and observes status 7. Reuse that subprocess
boundary for status, and add value-position evidence under the new judgment.
