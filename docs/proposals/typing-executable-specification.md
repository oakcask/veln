---
role: proposal
update-when: The proposed finite bound comparison domain or acceptance laws change.
---

# Executable typing specification: finite bound

Compare [assignment and bounded inference](../specification/types.md#bounded-joins-and-meets)
for every pair in the existing sample extended by the seven nonempty subsets
of one three-variant ADT. Three variants expose overlapping proper sets; two
would not. Normalize complete sets to the base. Check the unique join, including
full-domain collapse and recursive options, and the contributed meet, including
absence for overlapping but incomparable inputs. Do not synthesize intersections.

Require positive and negative fixtures, matching compiler outcomes and preorder,
commutativity, idempotence and upper/lower bound checks in the typing workflow.
Check associativity on triples where both intermediate bounds exist. A missing
intermediate meet is not a bottom type: a later contribution can resolve it.

## Related work

The [Veln assignment comparison](https://github.com/oakcask/veln/blob/995932b8bf058b0054bb69ce82b66deba06f91af/docs/specification/typing/typing-comparison.pl)
checks coverage independently of the compiler stream. Retain that check and
the exact divergence ledger. Extend the outcome vocabulary where a binary
decision would lose the selected result. Finite agreement does not establish
compiler equivalence.
