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

Extend local reads beyond scalar bindings as each corresponding type family
is modeled. Cover variadic parameter bindings and nested declarations not
represented by a single-name initializer root.

Extend the [scalar direct call comparison](../specification/typing/README.md#scalar-direct-calls)
to non-scalar signatures, including variadic ones. Cover nominal effects and
open rows when facts identify their owners and binders. Keep calls without
an identified declaration distinct from checked direct calls.

Other remaining families include prelude helpers and generic instantiation, record fields, collection elements,
function values, constructors and propagation, branches and pattern bindings.
Keep unobserved and unsupported cases visible, including handlers, schema
operations, operators, recovery and unresolved external definitions.
Use separate proposals for transitive evidence and program-level inference.

### Composite local synthesis

Use the [component and parameter types](../specification/types.md#usage-and-annotations)
as opaque resolved monotypes for `synth_local`. The declaration, not the use's
expectation, determines the read type. For a variadic parameter derive
`List<T>` from its element as distinguished by [#2326](https://github.com/oakcask/veln/pull/2326);
checking trailing arguments there does not check the body binding. Compare
structural components and resolved identities, not source spellings. Keep
unresolved unions and unknown function rows outside this check. Separate
synthesis from compatibility where assignment is not yet modeled. Verify
with fixtures, compiler exports, corrupt identities and corpus counts.
