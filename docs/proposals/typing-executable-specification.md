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
pending dictionary and function initializers. Extend root checks to unequal source arguments when variance is available.

Extend the [direct call comparison](../specification/typing/README.md#direct-calls)
to unequal source ADT arguments and inferred callback results after recovery. Cover nominal effects and
open rows when facts identify their owners and binders. Keep calls without
an identified declaration distinct from checked direct calls.

Other remaining families include generic applications with nonprimitive written arguments or no committed instance,
refined field paths, inferred vector and dictionary joins beyond same-base builtin and local source variant unions,
function value selections requiring source variance, source constructors with partial or inferred arguments and payloads requiring source variance, propagation requiring source variance, inferred branch joins beyond same-base builtin and local source variant unions and unequal nominal argument contexts, and imported source constructor pattern bindings.
Keep unobserved and unsupported cases visible, including handlers, schema
operations, operators, recovery and unresolved external definitions.

## Remaining private evidence

Extend [scalar transport](../specification/typing/README.md#private-scalar-evidence)
to check argument provenance independently of local admission. Account for
explicit argument resolution beyond the [uncommitted scalar check](../specification/typing/README.md#uncommitted-scalar-producers), selected generic values, caller expectations beyond closed tail chains and fixed scalar callback inputs,
composite slots beyond direct callable result chains and independently witnessed collection tails, constructor and contextual collection members, deferred scopes and propagation
without a contextual builtin constructor. Distinguish an unsupported path from proof that a rejected value
cannot publish a type even when no independent caller exists. Include reordered
programs, distinguishing rules and fixtures, and mutated facts for each family.

## Mechanize the stable comparison core

Use pinned Lean 4 without Mathlib under the executable typing specification.
Check proofs in a separate workflow, caching only the verified upstream
archive. Keep the finite compiler comparison as an independent check of
executable definitions; do not use the compiler or generated test results
as axioms. Document the update procedure alongside the typing skill.

- Prove row inclusion is a preorder and instantiation preserves it. Compare
  every row input and output of the finite Prolog comparison, including
  residual solutions and rejection. The two nominal labels and the two
  binder positions must remain distinct.
- Prove assignment and partial bound laws and variance soundness for the
  comparison core. Check exactly the same pairs and classes as the finite
  comparison. A contributed meet need not exist, even for overlapping sets.
- Prove monotonicity and order independence of closure under scalar evidence
  propagation and exclusion of rejected-only constraints. Compare executable
  transport with the corresponding pure rules, including path selection.

These families are independent of unresolved private composite inference.
A proof of progress or preservation additionally requires a common dynamic
semantics for these resolved terms; the facts omit evaluation state, so
neither the comparison nor the closure argument establishes runtime safety.
