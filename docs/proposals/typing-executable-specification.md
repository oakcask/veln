---
role: proposal
update-when: The bounded typing comparison, executable typing model domain or typing divergence format changes.
---

# Executable typing specification

## Comparison boundary

Use [Types](../specification/types.md#compatibility-and-limits) as the
independent authority. Compare the compiler with the
[executable model](../specification/typing/README.md) on resolved terms, not
source text, name lookup, diagnostic text or spans. Derive rules from the prose,
not compiler code. If ambiguous prose requires consulting the implementation,
record the ambiguity beside the rule and seek a specification clarification.

## Resolved effect rows

Use [Effect Labels](../specification/effects.md#effect-labels) and
[explicit calls](../specification/types.md#explicit-types-with-an-inferred-effect-row).
Compare every subset of two same-named effects exported by different packages,
with no tail or one of two same-spelled tails from distinct declarations.
Check inclusion, application of one substitution, and composition of caller
rows. Compare the least solution after fixing ordinary types for two callbacks
sharing a concrete prefix and one contravariant upper bound. Include a
result-only row. Rejection must not expose a substitution. Check reflexivity,
transitivity, associativity of composition and preservation of inclusion under
substitution, including the empty row and repeated labels. Use resolved
identities to avoid coupling the model to the importer. Runtime handling,
source resolution and recovery are not row algebra.
