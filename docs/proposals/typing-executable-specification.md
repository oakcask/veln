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

## Versioned module facts

Emit ground Prolog data from the repository tool, not the product CLI. Use
ordered expression children, module-local IDs and a distinct absence marker.
Keep rejected inputs and unsupported forms visible. Retain the form, types,
call decisions with argument evidence, committed instances, direct effects
and final signatures described by the [observation boundary](../specification/typing/README.md#observing-a-checked-function-body).
Keep file identity repository-relative. Report syntax failures and distinguish
module checks without project context from project acceptance. Read the
output as data, never clauses. Require a versioned schema witness, round-trip
checks and deterministic output over toolchain, standard-library and example
sources. Report how many inputs, expressions and bytes are checked and measure
elapsed time before selecting a CI limit.
