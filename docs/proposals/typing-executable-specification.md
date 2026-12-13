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

## Final body observations

The repository oracle needs a final observation boundary before introducing
its versioned term stream. Keep observation opt-in and outside lowering.

| Needed by the local checker | Source |
| --- | --- |
| Expression identity, form, children | Surface expression and ordered children |
| Expected and synthesized types | Retain only `GroundType` at body-check return; prefer final completed expressions |
| Generic and row arguments | Committed generic and row instances with `Admission` substitutions |
| Direct effects | Final effect uses by expression |
| Ordinary argument evidence | Capture provenance and compatibility at final admission, not speculative inference |
| Private signatures | Final environment, with unknown parts marked unavailable |

Exercise both accepted and rejected calls, including non-ground recovery.
Missing observations must not imply acceptance. A discarded speculative call
must not publish a committed instance. Keep a separate follow-up for encoding,
version checks and measuring deterministic corpus output.
