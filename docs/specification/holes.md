---
role: specification
authority: normative
specification-coverage: usage=#usage; behavior=#candidate-records-and-ranking; limits=#requirement-matching-limits
update-when: Hole diagnostics, expected-type propagation, satisfy constraints, candidate ranking, or repair candidate behavior changes.
---

# Holes

A hole marks an expression that still needs a value. Checking reports its
expected type and advisory repairs; a reachable hole blocks execution.

## Usage

```veln
fn choose(fallback: Int) -> Int
	_ satisfy candidate => candidate == fallback
end
```

`veln check --json` reports a partial result and suggests replacing `_` with
`fallback`. The source remains unchanged. A named hole such as `_port` labels
the missing expression but does not introduce a binding.

## Hole diagnostics and expected types

A hole produces `hole.unfilled` with severity `hint`. A check result containing
only non-error hole diagnostics has top-level status `partial`. The detail
record contains:

| Field | Meaning |
| --- | --- |
| `phase`, `node_id` | Analysis phase and source node. |
| `label` | The written hole label, including `_`, or `null` for an unnamed hole; it is not a binding. |
| `expected_type` | The rendered required type, or `unknown`. |
| `expected_type_source` | Declared boundary or inferred expression context. |
| `constraints` | Type and repair constraints discovered for the hole. |
| `local_bindings` | Visible names considered by candidate lookup. |
| `candidate_queries` | Advisory lookup and repair records. |

[The `hole_required` and `hole_discarded` rules](typing/README.md#hole-context-and-recovery)
separate a required type from the absence of a context. Concrete expected
types flow from function-body tail expressions, local
annotations, call arguments, record fields, `if` branches, `match` arms, and ADT
constructor payloads. A non-tail expression statement does not inherit the
enclosing function's return type. A bare hole in that position therefore has
unknown context, while a hole passed to a known call parameter still receives
that parameter's type. The human diagnostic and `details.expected_type` use the
same rendered type. A hole with
no concrete context retains `expected_type: "unknown"` and the unknown-type
message. The checked
[`expected-type example`](../../examples/specification/check/hole-expected-type-flow-json/)
contrasts discarded holes with parameter, annotation, and tail contexts.

A typed module `let` annotation also supplies the expected type while its
initializer is checked. The hole still lies outside the finite-data initializer
language, so this context does not make the declaration valid; the hole hint
and the unsupported-initializer error are both retained.

An enclosing expected type takes precedence over sibling results. Without
one, the [control-flow result join](types.md#inference-rules) can supply a
concrete expected type to a hole in a **later** branch or match arm. For
example, an earlier `Int` result supplies `Int` to a later result hole, with
`expected_type_source: "inferred"`. Reversing their order leaves the first
hole's expected type unknown, because the join does not revisit it. A root
variant refinement such as `State::Ready` does not supply this sibling
expectation. If the hole has no concrete expected type, the diagnostic
reports `expected_type: "unknown"`.

For a conditional without a final `else`, the
[unit-fallback rule](types.md#inference-rules) supplies an independent expected
type of `()` to every written branch's result. A hole that is the final
expression of such a direct body therefore has `expected_type: "()"` and
`expected_type_source: "inferred"`, even when the conditional is in a discarded
expression position. An explicit final `else` follows the enclosing and
sibling expectation rules above. Only the final expression receives the branch's expected result
type; an earlier hole needs its own context, such as a local annotation, or
retains `expected_type: "unknown"`. A hole in a condition receives `Bool`.

Candidate lookup inside a direct conditional body includes preceding locals
from that body and visible enclosing bindings. Locals from sibling bodies and
later lines are not candidates. The
[name-resolution rules](name-resolution.md#value-calls-and-shadowing) also apply
to holes in either deferred form, so their candidate lookup uses the bindings
visible at registration.

Hole diagnostics and repair queries use the same
[arm-local type](types.md#inference-rules) as ordinary name expressions.
`local_bindings`, candidate query argument types, and candidate records render
that effective type. It determines candidate eligibility and whether ranking
and evidence report an exact or assignable type match. `satisfy` checking also
uses it. In a valid constructor or nonempty residual catch-all arm, every
transparent alias of the matched value therefore observes the singleton or
residual refinement. A shadowed binding contributes only its visible
declaration. If one initially unknown alias member acquires a concrete type,
every still-unannotated member presents that shared inferred type. After the
arm, these surfaces again use each binding's declared type or the group's
shared inferred type.

## Candidate records and ranking

Every candidate query is advisory and has `candidate_status: "query_only"`.
Its default `application_policy` is `manual_review_required`. A known expected
type may produce ranked visible-binding candidates with these fields:

| Field | Meaning |
| --- | --- |
| `candidate_id` | `symbol-N`, where `N` is the one-based rank. |
| `name`, `type` | Binding name and rendered type. |
| `rank`, `reason` | Ranking position and type-match or satisfy-discharge reason. |
| `application_policy`, `application_status` | Review policy and `"unapplied"`. |
| `edits` | Replacement edits with `kind`, source `span`, and `replacement`. |
| `target` | Hole `node_id` and source `span`. |
| `edit_summary` | Human explanation of the replacement. |
| `evidence`, `known_limits`, `blocking_obligations` | Type/ranking evidence and outstanding verification or review. |
| `verification_hint` | Check `command` and scope `"after_applying_candidate_edit"`. |
| `satisfy_status` | Present when the checker constructed a static repair constraint; see the limits below. |

Exact type matches rank before broader assignable matches. Equal-quality matches
rank nearer visible bindings before older ones. A broader match discharged by a
`satisfy` constraint reports that discharge reason instead of the broad type
reason. Candidate generation retains the first five ranked candidates and any later
statically discharged `satisfy` candidates.
Assignable candidate matching uses the complete
[assignment relation](types.md#compatibility-and-limits). A source-ADT candidate
therefore uses the checked covariant, contravariant, invariant, or irrelevant
classification of each resolved parameter. Missing or ambiguous classification
metadata falls back to invariance. Exact resolved types still rank before a
candidate admitted only by that relation.
Each candidate retains the branch that discharged it when different branches
select different symbols. Safe candidates remain unapplied and retain a
verification obligation until the edit is applied and the verification hint is
run.

Named holes such as `_port` are labels only. They do not bind a name in the
expression or alter name resolution.

## Satisfy syntax and binding

The optional suffix is `satisfy candidate => predicate`. It contributes a
repair constraint and does not bind `candidate` outside the suffix. The suffix
must contain a candidate name and `=>`; missing parts report
`parse.satisfy_candidate` or `parse.satisfy_arrow`. The candidate cannot shadow
a visible binding, parameter, explicit result binding, or compiler-known
prelude helper (`hole.satisfy_candidate_shadow`), and the predicate must refer
to it (`hole.satisfy_candidate_unused`).

Inside a function with the `callsite` modifier, a `satisfy` candidate named
`callsite` instead reports `name.callsite_shadow`. The rejected candidate does
not replace the built-in `SourceLocation` value while the predicate is checked.

The predicate uses the same pure boolean subset as contracts, including
integer remainder. `%` requires `Int` operands and produces `Int`; a `Float`
context does not widen its operands or result. An integer zero literal divisor
reports `type.remainder_by_zero`. A non-`Int` zero divisor such as `0.0`
reports only the operand `type.mismatch`. Like
[contract predicates](contracts.md#predicate-usage-and-validation), `satisfy`
does not use the ordinary constant-divisor check. With an `Int` candidate,
`candidate / 0` and `candidate % (1 - 1)` pass divisor validation without
proving the constraint. The candidate has the hole's expected type when known.
Unsupported constructs, non-boolean predicates, missing fields, and unresolved
names are hole diagnostics; names unresolved within the predicate use the
`satisfy_predicate` namespace.

Float tokens use the shared [Float literal admission
boundary](source-surface.md#float-literals). A malformed or range-invalid Float
candidate reports `parse.float_literal` before hole repair analysis and cannot
contribute a candidate proof. An accepted dotted-decimal, decimal-exponent, or
hexadecimal-exponent Float literal in the `satisfy` predicate disables numeric
and general static-truth proofs that depend on that value. Rounded binary64
values are not used by the repair proof engine. Direct structural matching
remains available, but candidates that rely on a Float bound stay under manual
review and omit `satisfy_status`.

Remainder validation preserves those specific operand failures. A missing
field reports `hole.satisfy_field_missing`, and a prefixed non-`Int` operand
reports `type.mismatch`. A composite arithmetic operand reports a non-`Int`
leaf at that leaf's span rather than at the complete operand. The same priority
applies when `%` is nested in a pure call argument, before the enclosing call
result is checked as the Boolean predicate. The operand failure is not replaced
by `hole.satisfy_type_mismatch` or `hole.satisfy_unsupported_construct`.

A hole blocks execution. Therefore, a computed zero divisor inside `satisfy`
does not produce `runtime.remainder_by_zero`; a nonliteral remainder
relationship remains unresolved repair analysis.

## Safe repair classes

A visible symbol is a `safe_repair_candidate` only when substituting it for the
satisfy candidate makes the directly checked predicate reflexive, tautological,
or guaranteed by valid function-entry `require` or `invariant` clauses. All other candidates stay
manual-review candidates.

| Class | Accepted behavior |
| --- | --- |
| Direct clauses | Equality and inclusive comparison with one visible binding, in either operand order; matching field-access suffixes are allowed. `and` joins clauses for the same binding. |
| Branches | Top-level `or` checks each direct branch. Nested direct `or` sets are intersected across an `and`; a symbol is safe only when it is safe in every required branch. Literal `false` branches and statically false branches are ignored. |
| Normalization | Balanced parentheses, redundant atom parentheses, double negation, inverse equality/order negation, literal `true` conjuncts, and negated conjunction/disjunction forms are normalized before matching. Same-shape expressions compare after whitespace normalization. |
| Tautologies | Candidate self-equality or inclusive comparison, complementary boolean/comparison/order branches, trichotomy, inclusive totality, contradictory bounds, and contract static-truth identities make every type-compatible visible symbol safe. |
| Requirement discharge | Substitution is checked against valid `require` and `invariant` clauses, excluding `ensure`. Direct and commuted comparisons, field atoms, aliases, conjunctions, disjunctions, negated forms, and transitive order evidence may discharge the substituted predicate. The reason is `satisfy_require_match`. |

Representative safe predicates are:

```text
satisfy candidate => candidate == fallback
satisfy candidate => candidate.count <= fallback.count
satisfy candidate => candidate == fallback or candidate == other
satisfy candidate => candidate == candidate
```

The same-shape rule can accept `candidate + 1 == fallback + 1`. A nested
branch such as `(candidate == fallback or candidate == max) and
(candidate == fallback or candidate == spare)` selects only the intersection,
`fallback`. A top-level tautology such as `candidate.ready or not candidate.ready`
makes every type-compatible visible binding safe.

## Requirement matching limits

Requirement discharge reuses contract static truth and preserves its limits:

- equality aliases may connect operands, including aliases inside same-shape
  expressions and boolean field atoms;
- strict order implies the corresponding inclusive order and disequality;
- non-strict paths in both directions imply equality, while strict paths do not;
- transitive chains preserve strictness when any edge is strict;
- disjunctive requirements contribute only facts common to every branch;
- dedicated hole numeric-bound analysis uses exact integer/rational ordering
  and pure literal `+`, `-`, `*`, and comparison-only `/` expressions only
  when the `satisfy` predicate contains no Float literal; if any valid
  function-entry `require` or `invariant` contains a Float literal, requirement
  discharge is unavailable even for another entry clause, while an
  independently reflexive or tautological `satisfy` predicate remains
  eligible under the direct matching rules;
- a literal-only `%` subexpression with a nonzero `Int` divisor is folded with
  runtime signed-`Int` remainder behavior; each enclosing arithmetic node keeps
  its normal inferred `Int` or `Float` type when the folded predicate is used
  to decide whether a candidate is safe;
- a `satisfy` predicate that contains a nonliteral remainder relationship stays
  unresolved as a whole and does not produce a modular proof or repair; other
  holes with independently supported `satisfy` predicates remain eligible
  under the rules above;
- `Int` bounds include adjacent integer facts (`max > 0` implies `max >= 1`,
  while `max >= 10` does not imply `max > 10`); and
- equal inclusive bounds do not imply endpoint disequality.

For example, `require max > 0` can discharge `candidate >= 0` or
`candidate != 0` after substitution, while `require max >= 10` cannot discharge
`candidate > 10` or `candidate != 10`. Conflicting evidence leaves the
candidate under manual review. A statically discharged candidate has
`satisfy_status: "statically_satisfied"`. Its `reason` is
`satisfy_equality_match`, `satisfy_reflexive_match`, `satisfy_tautology`, or
`satisfy_require_match`, according to the matching rule. Candidates outside a
constructed static repair constraint have
`satisfy_status: "blocked_until_discharged"` and require manual review.
When no static repair constraint can be constructed, candidate records omit
`satisfy_status`; the hole's `constraints` record still reports
`repair_status: "blocked_until_discharged"`. Absence of candidate-level status
does not authorize application.

## References

- Hole diagnostics: `crates/veln-sema/src/holes.rs`.
- Candidate fields, ranking, and entry-clause selection:
  `crates/veln-sema/src/analysis/body/hole_repair_candidates.rs` and
  `crates/veln-sema/src/analysis/repair_reasoning/`.
- Predicate normalization and requirement discharge:
  `crates/veln-sema/src/contracts/`.
- Match-arm refinement of hole diagnostics and candidates:
  [`adt-variant-refinement-match-hole-repairs-json`](../../examples/specification/check/adt-variant-refinement-match-hole-repairs-json/).
- Source-ADT variance candidate admission, ranking, and exclusion:
  [`source-adt-variance-hole-repairs-json`](../../examples/specification/check/source-adt-variance-hole-repairs-json/).
- JSON field definitions and applying-command gates:
  [diagnostics-json.md](diagnostics-json.md),
  [repair-candidates.md](repair-candidates.md), and
  [repair-application.md](repair-application.md).
