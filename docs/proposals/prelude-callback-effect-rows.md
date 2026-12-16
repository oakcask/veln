---
role: proposal
update-when: The proposed vec_map callback effect row, traversal contract, or generic publication dependencies change.
---

# Preserve Callback Effects Through `vec_map`

Allow a caller to transform a vector with a synchronous callback that
performs effects. The first target is `vec_map`. It currently accepts a
[pure callback](../specification/prelude-helpers.md) and cannot forward even
a simple `stdio` callback. Do not add separate pure and effectful names.

## Proposed first slice

The following is a planned signature, not a current declaration:

```veln
vec_map<Item, A, effect E>(items: Vec<Item>, f: fn(Item) -> A effects [...E]) -> Vec<A> effects [...E]
```

Each invocation selects its own `E`. The callback's effects are visible in
the enclosing expression and discharge under the usual scoped handler
rules. An empty vector requires the same static effect row as a nonempty
vector with the same callback type; it invokes no callback. On normal
execution, `vec_map` invokes the callback once per input element in index
order and returns the results in that order. If an invocation exits
abruptly, later elements are not visited and no partial vector is returned.
Effects already performed stay committed under the usual unwinding rules.
Input vectors are unchanged. A `Result` returned by the callback is an
element, not a signal to stop traversal.

The first slice does not alter `vec_fold`, `vec_filter`, or the List, Dict,
Option, and Result helper families. Extending to them requires accounting
for their own traversal order, conditional invocation, and typed-error
behavior. This proposal does not introduce a new source syntax or change the
canonical generic binder form.

## Readiness decision

[Generic Functions](generic-functions.md) still owns joint type/row
inference with omitted ordinary arguments, joint monotype selection, and
artifact-only retention. Existing pure direct calls, qualified calls and
function-value uses must remain available without an explicit adapter or
new type arguments. Choose the forwarding boundary once those dependencies
can support that surface. Prefer a source-owned scheme, not a new special
case that accepts effectful syntax while dropping the row in lowering.
The existing `vec_map` uses pure `prelude_builtin::vec_fold` and a record
that holds a pure callback, so editing the public signature alone would
not suffice. A dedicated internal traversal and a reusable effect-aware
fold are alternatives; do not add a second public helper solely to carry
implementation state.

## Planned acceptance

| Case | Required observation | Evidence |
| --- | --- | --- |
| Pure callback with inferred arguments; separate call with a different item/result type | Empty invocation row and independent ordinary type arguments; pure monotype selection still works. | Accepted typing fixtures and compiler comparison |
| Callback requiring `stdio` or a nominal handler effect | Omitted type arguments and the row are selected from the call; matching effects or a handler permit the invocation. A pure unhandled caller is refused, as is an incompatible callback parameter. | Accepted/rejected typing fixtures and compiler comparison |
| Nonempty and empty inputs with a scoped Veln fake | Observe index order, one callback per element, none on empty input, unchanged input, and correct result elements. | Prelude companion with separate fake support |
| Callback fails while processing an interior element | No later callback and no returned partial vector; earlier effects are preserved. | Prelude companion or host integration evidence for an abrupt exit that the companion runner cannot observe |
| Qualified, aliased, and artifact-only calls and pure function-value selection | The published scheme retains ordinary and effect binders; no explicit adapter is required. | Publication and generic checker evidence |

At completion, replace the pure-only `scheme_vec_map` instance judgment
with a row-bearing scheme and compare callback argument compatibility,
result type, and the invocation row. Keep unrelated helper judgments
unchanged. Review the rule delta with accepted and rejected instances and
update the typing README and prelude specification. No observation of a
callback's runtime result alone verifies the static row contract.

## Related work

[Veln #2249](https://github.com/oakcask/veln/pull/2249) demonstrates that a
source-loaded joint declaration with fixed ordinary arguments can forward
an inferred callback row. It does not cover ordinary argument omission or
first-class selection, so it is not a reason to replace this prelude scheme
with an explicit-call-only API. The [tracing proposal](tracing-result-polymorphism.md)
uses the same forwarding principle for one call. Mapping additionally makes
call count, order and abrupt termination observable, so it needs independent
traversal evidence.
