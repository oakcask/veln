---
role: proposal
update-when: The proposed Never type, process exit signature, bottom compatibility, divergence inference, canonical source, effect preservation, or publication and lowering acceptance changes.
---

# Never Results and Process Termination

A branch that terminates the process cannot supply a value to its caller.
Nevertheless, `process::exit` currently has the
[static result `()`](../specification/effects.md#process-calls). Introduce
`Never` so termination can occupy a value position and retain its meaning
through wrappers, function values, and public interfaces. This is proposed
behavior, not the current language contract.

## Selected contract

`Never` is a compiler-owned type with no normally produced values. Change the
selected process signature to:

```veln
process::exit(status: Int) -> Never effects [process]
```

A function returning `Never` cannot complete normally. It may terminate the
process, fail, or continue running without returning. Other result types make
no termination guarantee: `fn() -> Int` means that a normal return supplies an
`Int`, not that a normal return must occur. This target adds no termination
analysis and does not infer divergence from arbitrary recursion or loop
conditions. It introduces neither a panic operation nor a new failure effect.

Process status clamping, the unhandleable process effect, and host termination
remain unchanged. `Never` does not guarantee cleanup when the host terminates.
A result type does not select whether a failure is recoverable. The
[current `task::join` rules](../specification/effects.md#concurrency-calls)
classify observed worker failures independently of the result type. The
[task failure proposal](integer-zero-divisors.md) covers the remaining
changes to that classification.

## Type identity and compatibility

Use the bare, zero-argument type name `Never` without an import. It has one
compiler-owned identity in every module and package. Reserve that name in type
positions: a source type, imported type, or generic type binder must not replace
it. There is no `!` alias, qualified built-in spelling, constructor, literal,
or implicit conversion that produces a `Never` value. `Never<Int>` is invalid.
Ordinary expression identifiers retain their existing namespace rules.

An actual `Never` is assignable to every well-formed expected type, including
an ordinary rigid generic parameter. A concrete non-`Never` type is not
assignable to `Never`. In particular, reaching `()` cannot satisfy a declared
`Never` result. Expected types do not change an independently synthesized
`Never` into an unknown type or create a normal result value.

Apply existing structural variance recursively. A callable returning `Never`
can satisfy the same callable returning `Int` when parameters and effects are
compatible; the reverse assignment fails. Input contravariance remains in
force: a function accepting only `Never` cannot serve callers that supply an
`Int`. Effect checking is independent of bottom compatibility, so widening an
exit result cannot erase `process` or make an effectful callback pure.

Existing checked covariance permits `Option<Never>` to widen to `Option<Int>`;
invariant arguments still require equality. Do not collapse containers,
records, or callable types containing `Never` into `Never`. `None`, an empty
container, and a function value returning `Never` can exist normally. This
target adds no empty-match syntax, uninhabited-variant pruning, or recursive
inhabitation analysis.

## Inference and normal completion

Use these rules for independently synthesized results:

| Inputs | Result |
| --- | --- |
| `let x = process::exit(1)` | Infer `x: Never`; the binding never completes at runtime. |
| `let x: Int = process::exit(1)` | Accept by bottom compatibility; do not synthesize an `Int` at runtime. |
| Branch results `Never` and `T` | Join to `T`, independently of branch order. |
| All branch results `Never` | Infer `Never`, including when no expected result exists. |
| Bounded join of `Never` and `T` | `T`; existing structural rules compose this result. |
| Bounded meet of `Never` and `T` | `Never`; do not add new meets for unrelated non-bottom types. |
| Private function with an omitted result and an independently known non-returning body | Infer `Never`; retain inferred effects. |
| Recursive group with no independently determined result | Keep the existing incomplete-inference rule; do not assume `Never`. |
| Generic call with an otherwise unresolved result parameter | Keep existing inference rules; do not use `Never` as an ambiguity fallback. An independently supplied `Never` remains valid type evidence. |

A sequence with an unconditionally non-returning evaluated body line cannot
complete normally, even if later text has a concrete tail. The same applies
to strict evaluation of a callee, argument, operand, condition, or aggregate
component that cannot complete normally. Preserve left-to-right evaluation;
do not execute later operands or user code. A conditional path contributes
non-returning behavior only on that path. Creating a callback does not execute
its body. Preserve this normal-completion information even when a `Never`
result was accepted under a concrete annotation.

Unreachable text is still resolved and type/effect checked under the existing
source rules. Non-returning behavior does not excuse a wrong exit argument,
unbound name, invalid call shape, or incompatible ordinary operand. Existing
expected operand types and overload selection still apply; bottom does not
invent an otherwise ambiguous operation or supply a missing member. Lowering
must not emit a dummy value or allow a checked non-returning path to fall
through to later user code.

Declared results remain the callable interface. A wrapper explicitly declared
`-> Int` is called as returning `Int`, even when its current body always exits.
Use `-> Never` to retain non-returning behavior across that boundary. Local
function-value aliases, imports, re-exports, and artifact-only consumers retain
the selected signature and effects, including nested `Never` occurrences.
Existing command-entry and host-adapter result restrictions remain in force;
this proposal does not broaden entry signatures merely because `Never` exists.

## Source form and formatting

`Never` is an atomic type form using existing identifier token boundaries. It
introduces no expression, block, lexical scope, or cleanup scope. Existing
function, branch, and block delimiters remain unchanged; indentation does not
change their ownership. The canonical spelling is `Never` in simple, nested,
and multiline annotations. `!` in a type position is rejected, not reformatted.

Representative planned input/output pairs:

| Accepted input | Canonical output |
| --- | --- |
| `let stop:fn( Int )->Never effects[process]=process::exit` | `let stop: fn(Int) -> Never effects [process] = process::exit` |
| `let pending:Option< Never > = None` | `let pending: Option<Never> = None` |
| `let callbacks:Vec<fn(Int)->Never effects[process]> = []` | `let callbacks: Vec<fn(Int) -> Never effects [process]> = []` |

A planned canonical multiline example is:

```veln
fn abort(status: Int) -> Never effects [process]
	process::exit(status)
end

fn choose(ok: Bool) -> Int effects [process]
	if ok
		42
	else
		abort(7)
	end
end
```

Existing [source-surface rules](../specification/source-surface.md) govern
formatter wrapping, nested types, and comments;
there is no new width-dependent layout. Preserve type and binder identities,
comment attachment, expression evaluation order, explicit scope delimiters,
and cleanup timing. A second format produces identical output. Ordinary
formatting leaves existing `-> ()` and `-> Int` declarations unchanged:
changing a declared interface to `Never` requires an explicit semantic edit.
Formatting cannot infer that a wrapper should advertise non-returning behavior.

## Planned acceptance and completion

All evidence below is planned, not a claim that the proposed forms pass today.

| Case | Required observation | Verification route |
| --- | --- | --- |
| An `Int` function ends in `process::exit(7)` or a declared `Never` wrapper | Accept without a dummy result; subprocess status is 7. | Typing fixtures, checker/lowering cases, subprocess example |
| One branch exits; both branches exit; branch order reversed | Infer `Int` for the mixed case and `Never` for the all-exit case; no order dependence. | Accepted typing fixtures and checker comparisons |
| Annotated/unannotated exit locals, and an exit before a later concrete tail | Retain the specified local types and non-returning body behavior; do not execute later code. | Typing and JVM execution cases |
| Wrong exit argument, missing public `process`, a Unit-returning `Never` body, or a Unit arm in an `Int` result | Reject at the existing argument, effect, or result boundary. | Rejected typing fixtures and human/JSON cases |
| Pure/effectful callable widening, reversed result assignment, and a `Never` parameter | Preserve covariance, contravariance, and independent effect admission. | Accepted/rejected compatibility fixtures |
| `None: Option<Never>`, empty containers, nested callable results, and invariant source arguments | Preserve ordinary values and checked variance; no blanket uninhabited-container rule. | Typing fixtures and source checker cases |
| An unconstrained generic result, an unanchored recursive result, or an invalid operation after exit | Do not hide ambiguity or ordinary source errors with bottom. | Rejected inference and checker controls |
| Local aliases, source imports, public re-exports, and artifact-only consumers | Retain `Never` identity and effects; public metadata does not widen to Unit or unknown. | Publication/artifact integration and generated documentation cases |
| Bare, nested, multiline and commented types; invalid `!` and `Never<Int>`; conflicting type declarations | Accept only the chosen surface; preserve comments, convergence and idempotence without semantic interface rewrites. | Grammar and formatter fixtures, checker resolution cases |
| Direct process termination through an alias or callback | Preserve exit status and effect checking; do not evaluate subsequent user code. | Focused subprocess and backend callable-integration cases |

At completion, extend the executable typing domain with `never` and change
`runtime_process_exit` from a Unit result to a Never result. Add bottom
assignment and bounded join/meet rules, including recursive structural
compatibility. Model normal-completion propagation for the supported body and
strict-expression forms; name any unmodeled boundary and require independent
compiler/backend evidence there. Compare generated rule projections with
accepted and rejected fixtures; unsupported model nodes are not verification.

Keep existing generic ambiguity controls rather than adding a Never fallback.
Update semantic/core/typed-IR and artifact type retention together, and require
decoding to reject an unsupported artifact representation rather than silently
losing the type. Update current type, source-surface, effect, execution, and
artifact specifications with checked examples only when implementation lands.
Reuse the existing `examples/specification/run/process-exit-status/` subprocess
boundary; signature comparison alone does not establish termination behavior.

## Related work and alternatives

| Inspected primary source | Finding and limits | Design consequence |
| --- | --- | --- |
| Rust project, [The Rust Reference: Never type](https://doc.rust-lang.org/reference/types/never.html) | Defines a type with no values and permits expressions of that type to coerce to any type. This does not establish Veln's variance, inference, or host behavior. | Adopt an explicit bottom type and expected-type compatibility, using `Never` rather than `!`. Do not import Rust inference defaults. |
| Haskell project, [Report: Expressions, Errors](https://www.haskell.org/onlinereport/haskell2010/haskellch3.html#x8-230003.1) | Gives `error :: String -> a` and `undefined :: a`; semantic bottom occurs in every type under non-strict evaluation. This is not a dedicated source bottom type or a termination guarantee. | Reject result polymorphism for this target: context-free exit results should be concrete `Never`, and wrappers should retain non-returning behavior without new generic binders. Veln does not adopt lazy evaluation. |

A selected-call-only exception would admit direct exits but lose the property
through an ordinary wrapper or function value. The explicit type avoids that
special case. Neither alternative solves general termination checking; that
is outside the target. These sources support the representation choice, not
an assertion that Never needs fewer implementation changes in Veln.

## Readiness

The selected type, compatibility, inference, source form, and verification
routes define a Ready target. No prototype or passing implementation suite is
required for promotion. Remove this proposal and its catalog entry after the
implemented contract and evidence have moved to current specifications.
