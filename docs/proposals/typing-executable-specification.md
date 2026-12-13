---
role: proposal
update-when: The expression certificate check, executable typing model domain or typing divergence format changes.
---

# Executable typing specification

## Comparison boundary

Use [Types](../specification/types.md#compatibility-and-limits) as the
independent authority. Compare the compiler with the
[executable model](../specification/typing/README.md) on resolved terms, not
source text, name lookup, diagnostic text or spans. Derive rules from the prose,
not compiler code. If ambiguous prose requires consulting the implementation,
record the ambiguity beside the rule and seek a specification clarification.

The comparison must preserve the model's [term representations](../specification/typing/README.md#resolved-terms)
one-to-one, including owner identity. Use the [rule data contract](../specification/typing/README.md#rule-data-and-projection):
keep stable IDs on `rule(Id, Conclusion, Premises)`, treat a rename as deletion
and addition, and keep the relations pure and occurs-checked. Extend
`modeled_feature/1` and both positive and negative fixtures when expanding
the domain. Report unmodeled pairs separately; never count them as agreement.

## Extend local expression certificates

Extend the [expression checker](../specification/typing/README.md#local-expression-certificates)
to check [inference](../specification/types.md#inference-rules) against
[versioned module facts](../specification/typing/README.md#versioned-typing-facts).
For each new family derive the result from resolved inputs and child facts.
Check compatible and incompatible contexts, including corrupt observations.
Require independent evidence of the rejected judgement before reporting a
false rejection: a failed body can contain unrelated errors. Compare ground
types and admission rather than diagnostic codes.

Target 60% of all emitted expression nodes across the planned families.
Keep the full denominator, with missing and unsupported cases distinct from
success. Report coverage and ledger changes with each expansion.

Extend [local reads](../specification/typing/README.md#local-expression-certificates)
to arm-local refinements and completed monotypes for
pending dictionary and function initializers. Check composite expectations
as the corresponding assignment families become available.

Extend the [direct call comparison](../specification/typing/README.md#direct-calls)
to unequal composite arguments and callback signatures. Cover nominal effects and
open rows when facts identify their owners and binders. Keep calls without
an identified declaration distinct from checked direct calls.

Other remaining families include ordinary generic prelude helpers and instantiation beyond committed first-order single-binder calls,
composite record expectations, refined field paths, heterogeneous vector joins,
heterogeneous dictionary joins,
nonexact, variadic and multi-binder function values, source and nonexact constructors, deferred and nonexact propagation, heterogeneous match joins and source constructor pattern bindings.
Keep unobserved and unsupported cases visible, including handlers, schema
operations, operators, recovery and unresolved external definitions.
Use separate proposals for transitive evidence and program-level inference.

## Simultaneous ordinary substitutions

For ordinary-only direct calls, match every declared name in order to one
rigid identity in the selected signature. Substitute all committed arguments
simultaneously, including inside nominal types. Sequential replacement could
rewrite a caller's own rigid type. Require an exact witness for **each**
inferred binder or check each primitive written argument. Check reversed
first-use order, nested and repeated uses, a swapped argument list, and a
missing witness. Leave unused binders, ambiguous identities and incomplete
signatures unmodeled. Report the corpus and ledger deltas.

Include fixed callback templates with closed builtin rows. Substitute inside
parameters and results without changing the invocation row. Require exact
callback agreement; check a changed row as a negative fixture. Without this
case, a binder occurring inside a callback cannot be witnessed at that slot.
