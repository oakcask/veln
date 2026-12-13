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
to unequal source ADT arguments and inferred callback results after recovery. Cover nominal effects and
open rows when facts identify their owners and binders. Keep calls without
an identified declaration distinct from checked direct calls.

Other remaining families include generic applications with nonprimitive written arguments or no committed instance,
refined field paths, heterogeneous vector joins,
heterogeneous dictionary joins,
nonexact function values, source and nonexact constructors, deferred propagation and propagation requiring source variance, inferred heterogeneous branch joins and unequal nominal argument contexts and source constructor pattern bindings.
Keep unobserved and unsupported cases visible, including handlers, schema
operations, operators, recovery and unresolved external definitions.

## Remaining private evidence

Extend [scalar transport](../specification/typing/README.md#private-scalar-evidence)
to check argument provenance independently of local admission. Account for
explicit argument resolution beyond the [uncommitted scalar check](../specification/typing/README.md#uncommitted-scalar-producers), selected generic values, caller expectations,
composite slots, constructor and collection members, deferred scopes and propagation
without a contextual builtin constructor. Distinguish an unsupported path from proof that a rejected value
cannot publish a type even when no independent caller exists. Include reordered
programs, distinguishing rules and fixtures, and mutated facts for each family.

## Contextual collection contributions

Apply the contextual assignment rule to a vector element or either
dictionary position with a complete nominal target. A column of different
singletons may widen to their base. Verify that neither an incompatible
key nor an incompatible value can be masked by the other column. Test
mutations of child and parent observations and keep joins without a target
separate from checking a supplied type.
