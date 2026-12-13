---
role: proposal
update-when: The bounded assignability comparison, executable typing model domain or typing divergence format changes.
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

## Bounded assignability comparison

Compare the model and compiler on every ordered pair of types in the sample
universe: `Int`, `String`, `()`, a nullary `State` ADT with `Ready` and
`Closed`, its two singleton types and zero through two applications of
compiler-owned `Option` to each. Compare direct assignment only. Require
exactly 324 distinct comparisons, no unsupported inputs and identical outcomes
except for recorded divergences. Check reflexivity and transitivity on the
same finite relation independently of compiler results. Finite agreement does
not prove equivalence or cover other type forms.

Use one ground `divergence(Input, Model, Compiler, Class, Reason, Tracking)`
term per exception in `known-divergences.pl`. `Input` is the reproducing
resolved judgement. Record both exact outcomes, a class (`model`, `compiler`
or `ambiguous`), a nonempty reason and a tracking Veln pull request URL. Fail CI on a
new or changed difference, duplicate key, missing comparison or stale entry,
including an input that now agrees. Test each failure with a synthetic result
set. Correct the side that contradicts the prose in a separate change; clarify
ambiguous prose first. Include ordinary regression evidence for compiler fixes.

Completion requires a bounded, deterministic comparison and law check in CI,
with the input and both results reported on mismatch. No public CLI or change
to Veln typing follows from this check.

## Related work

Veln's [grammar exporter](https://github.com/oakcask/veln/blob/8d0874c2678583ca771ce4f56b33dee65ef1bc21/docs/specification/source-surface-grammar-export.pl)
reads terms without consulting the recognizer and follows dependencies from a
parser entry point. Adopt that reading boundary, but project every typing rule:
the rule data contains no command orchestration to exclude. Unlike the
[accepted-source check](https://github.com/oakcask/veln/blob/8d0874c2678583ca771ce4f56b33dee65ef1bc21/tools/veln-repo-toolchain-cases/src/main.rs),
compare both outcomes. An accepted-only sample cannot detect a compiler
rejection of a valid widening.
