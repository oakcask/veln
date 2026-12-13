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

### Pure direct calls

First retain the selected declaration ID, when available, on a body call
observation. A local callable that shadows a declared function must not
acquire its ID just because the symbols agree. Test both admitted and
rejected direct calls and a same-spelling local invocation. Carry this
identity in the next version of the module facts.

For an ordinary call with a retained decision and a unique matching
same-module signature, check fixed scalar parameters and a scalar result.
Use the resolved target and ordered child IDs, not the caller's expectation,
to determine the result and the contexts of supplied arguments. Include
forward declarations. Compare arity and local admission independently;
accepted evidence alone does not establish argument compatibility.
Exercise excess and missing arguments, incompatible types, rejected evidence,
false rejection and incorrect result observations. Do not require an instance
or a decision when none was retained. Report unsupported calls separately
from checked calls. Keep generic selection, effects, imports and propagation
of evidence outside this family.

### Remaining families

Other calls including
prelude helpers and generic instantiation, record fields, collection elements,
function values, constructors and propagation, branches and pattern bindings.
Keep unobserved and unsupported cases visible, including handlers, schema
operations, operators, recovery and unresolved external definitions.
Use separate proposals for transitive evidence and program-level inference.
