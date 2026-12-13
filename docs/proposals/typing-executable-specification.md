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

## Function compatibility

Compare zero-argument, one fixed argument and one variadic element shapes
with every combination of `State` and its two singleton refinements. Hold
rows empty to isolate [function shape](../specification/types.md#bounded-joins-and-meets)
from effect inclusion. Check argument reversal, covariant results, exact
shape and structural joins by fixtures, compiler comparison and the same
preorder and partial bound laws as for data. Missing rows must fail.
