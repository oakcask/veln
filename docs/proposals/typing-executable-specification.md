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

## Local expression certificates

Check [inference](../specification/types.md#inference-rules) against
[versioned module facts](../specification/typing/README.md#versioned-typing-facts).
Start with scalar literals in the function-body observations. Check synthesized
type and absence of direct effects even on failed bodies. Compare actual value
compatibility with a known scalar return or let annotation at a direct root;
do not attribute an unrelated body failure to a locally successful judgement.
Fail on a wrong synthesis or an incompatible root in a successful body. Require
both a positive and negative witness, and reject corrupt certificates in tests.

Use a fact-independent relation for synthesis and checking. Include all tracked
cases, sources and expression forms in CI and report counts and a percentage
with the entire emitted expression population as denominator. Target 5% for
literals, 60% across all planned expression families; neither is a proof of
correctness. Show unsupported forms and missing observations separately from
successful checks. Compare ground types and admission, not diagnostic codes:
recovery and unrelated diagnostics do not identify the same local judgement.

Subsequent families: local references and annotated bindings, calls including
prelude helpers and generic instantiation, record fields, collection elements,
function values, constructors and propagation, branches and pattern bindings.
Keep unobserved and unsupported cases visible, including handlers, schema
operations, operators, recovery and unresolved external definitions. Report
coverage and ledger changes with each expansion. Use separate proposals for
transitive evidence and program-level inference.
