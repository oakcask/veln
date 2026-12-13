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

## Resolved local value observations

Before checking local references, expose the [selected declaration](../specification/name-resolution.md#value-calls-and-shadowing)
for a local value read in the repository-only body observations. Keep the
reference expression ID and the selected declaration ID within the same
module. Use the checker's existing declaration keys, not allocation addresses,
lexical indices or a reconstruction from identifier text. Unresolved names
must not acquire a binding through a later declaration. Test parameter reads,
deferred capture and legal same-name replacement in one body. This records
identity, not admission or the type a reference should synthesize.

## Extend local expression certificates

Extend the [literal checker](../specification/typing/README.md#local-expression-certificates)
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

Remaining families: local references and annotated bindings, calls including
prelude helpers and generic instantiation, record fields, collection elements,
function values, constructors and propagation, branches and pattern bindings.
Keep unobserved and unsupported cases visible, including handlers, schema
operations, operators, recovery and unresolved external definitions.
Use separate proposals for transitive evidence and program-level inference.
