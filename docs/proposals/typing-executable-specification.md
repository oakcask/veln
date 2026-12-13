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

## Source ADT parameters

Derive polarity from complete fixed declarations using the [assignment
rules](../specification/types.md#compatibility-and-limits). A positive and a
negative occurrence can be in different variants. Use one declaration for
each of positive, negative, both and neither, plus nested reversal. Compare
all five classifications and every ordered pair instantiated with `State`
or either singleton. Check assignment direction, exact argument identity and
both bounds. Irrelevance permits either assignment direction but does not
permit exact-argument mismatches during inference. Use that distinction
rather than treating mutual assignability as equality. Include fixtures for
both outcomes and fail on missing or unsupported comparisons.
