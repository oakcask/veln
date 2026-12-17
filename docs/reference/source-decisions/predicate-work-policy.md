---
role: reference
authority: supporting
update-when: The isolated predicate model, order oracle, work-policy version, input envelope, logical accounting, or mandatory-domain recommendation changes.
---

# Predicate Work Policy Rationale

The maintained isolated model in `tools/veln-repo-predicate-model/` measures a
bounded comparison candidate, not a production verification feature. Its
numeric limits and recommendation below describe that candidate. The active
proposal instead selects an initially unlimited implementation, followed by
measurement and a hybrid local-guarantee/additional-search policy; these
candidate limits are not requirements for that implementation.
[Typed Predicate Logic and Flow Facts](../../proposals/typed-predicate-facts.md#planned-work-policy)
owns the planned language decision. Current executable-contract classification
remains in [Contracts](../../specification/contracts.md#static-classification).
No compiler, syntax, runtime fallback, or summary-trust behavior changes here.

## Why bound the guarantee

The model admits Boolean combinations and signed 64-bit comparisons of resolved
immutable scalar paths. It has no arithmetic terms, function execution, solver
dependency, or production summary interface. It enumerates truth assignments
to Boolean paths and integer comparison atoms. For each assignment it checks
integer feasibility with difference constraints. Its worst-case search is
exponential in the number of distinct atoms, not in record-path depth.

The maintained doubling workloads distinguish that limitation from input cost.
Four copy-related integer identities complete in 3,649 logical steps. Eight
reach even the exploratory ceiling of 262,144 steps. This is a limitation of
this candidate, **not** a lower bound for comparison logic or evidence against
a polynomial procedure for conjunctive order constraints. Enlarging a limit
alone does not justify an unbounded mandatory-family promise.

The recommendation therefore narrows the mandatory guarantee to an explicit
small domain. Larger valid predicates can be unknown. In particular, adding
aliases, independent Boolean identities, or otherwise easy obligations can
cause a consumer to reject a static program. A future specialized procedure
could recover these cases, but changed cutoff outcomes require a policy-version
decision. Existing runtime clauses do not acquire this rejection behavior.

## Why these accounting boundaries

- **Scope:** one complete source-verification closure, including all queried
  bodies, synthetic summaries, and recursive components. A per-query or
  per-component reset permits unlimited aggregate work. The isolated interface
  takes the entire unit at once; splitting a vector into synthetic groups and
  recombining it cannot reset the meter. It does not simulate dependency loading.
- **Ordering:** resolved obligation IDs and atom/path identities determine the
  schedule. Declaration order and allocation history do not. The model reuses
  scratch allocation capacity on warm runs but stores no proof-result cache.
- **Unit:** valuation starts, formula-node evaluations, bit-carry visits,
  constraint insertions, and edge relaxations each cost one step. Path lookup
  and canonical input preparation are covered by separate finite input caps.
  These are logical units, not CPU instructions. Caps on path length, atom
  count, and formula size bound the work hidden within each unit.
- **Retention:** the meter counts live atoms, assigned bits, vertices,
  distances, and constraint edges. Scratch is released after every query,
  including exhaustion. No summary facts survive a query. Input AST/path
  storage and bounded outcome maps are not proof facts; input units account
  for the former. Reused vector capacity is not a new logical fact.
- **Reuse:** every synthetic summary occurrence is charged again. The model
  has no summary-import interface. A future cache must replay the same canonical
  logical charges, or change the policy version; a warm proof is not free
  authority.

A query supplies its facts as logical premises. The model does not authenticate
their origin or verify that a source body establishes them. Synthetic summary
workloads submit proof obligations; they do not establish a production trust
boundary. Integration must validate summary provenance before supplying facts
from a summary. A `Proven` result establishes only the submitted implication,
not the validity of caller-supplied premises.

The selected v1 ceiling is 65,536 steps and 1,024 live logical slots. The step
ceiling admits the complete small mandatory domain with a conservative bound
of 55,808 steps per unit. It also permits sixteen of the more expensive
four-value copy queries, but not thirty-two. The retained-slot ceiling exceeds
both the measured peak of 514 and the admitted-input upper bound of 898 slots
(`2A + 2(I+1) + 2I + A`, with `A,I <= 128`). Retention is a separate guard, not
a measurement of resident memory. The exploratory 262,144-step / 4,096-slot
policy is measurement headroom, not the recommended default.

## Soundness and oracle boundary

The candidate searches all truth assignments unless it establishes mixed
satisfying/violating cases or reaches a work limit. A comparison assignment
becomes integer constraints of the form `x - y <= c`. A strict integer bound
uses `c - 1`; its complement reverses the operands. Every integer path also
has signed minimum/maximum bounds relative to a common zero vertex. All
intermediate arithmetic uses `i128`. With the stated vertex and edge caps,
relaxation intermediates remain far below its range.

A negative cycle makes the constraint conjunction impossible. Without one,
shortest-path potentials supply integer solutions; translating the zero
vertex to zero preserves all differences and enforces literal offsets and
signed bounds. Thus feasibility concerns all admitted signed integers, not
selected examples. This argument is the review basis for the candidate's
integer decision procedure; the tests corroborate rather than replace it.

The independent oracle does **not** use those constraints, candidate atoms,
candidate evaluation, or budget accounting. It directly evaluates formulas
over concrete Boolean and integer assignments. Its integer domain is exact
for pure comparison observations within its own caps:

1. Collect the literals and the two signed endpoints.
2. For `n` distinct integer paths, include each collected value and up to `n`
   integer positions on either side, clipped to the signed range.
3. Enumerate all assignments from those representatives and both Boolean
   values.

To justify completeness, partition the signed range at the collected values.
Inside an open interval, comparisons observe only equality classes and their
order. At most `n` distinct values are needed for `n` paths. The representatives
contain that many positions in each interval that has room for them, and all
positions in smaller gaps. Replace the distinct values of any concrete
assignment by those positions in order. Comparisons with literals and between
paths are unchanged. This also preserves endpoint gaps and integer discreteness.
The argument does not extend to arithmetic, calls, Float, or more general
predicates.

The oracle refuses more than three integer paths, three Boolean paths, eight
non-endpoint literals, or 100,000 assignments. It makes no result claim outside
that domain. Larger generated alias/Boolean workloads measure cutoff and
retention; they are not finite-sample evidence of universal integer soundness.
Hand-prepared results cover proof, universal refutation, vacuity, mixed inputs,
and exhaustion separately. Mixed inputs never mean universal refutation.

## Maintenance and interpretation

The model's tests and deterministic measurements own the executable evidence.
The model README at `tools/veln-repo-predicate-model/README.md` explains inputs
and outcomes, maps observations to adjacent tests, and gives the guarded
test/measurement commands. Regenerating the CSV checks every cold/warm and
reversed-order run, including exact step and retention boundaries. The
no-search control constructs and validates the same inputs. Timing columns
compare input preparation with total model time and are intentionally excluded
from the checked projection and portable pass conditions.

The input-envelope errors reject construction of an out-of-scope experimental
unit; they do not prove a source predicate invalid. Production integration must
preserve the distinction between unsupported input size, invalid syntax/types,
and exhausted proof work. New flow transfer, dependency validation, summary
publication, and consumer acceptance remain production work with their owning
proposals. Nothing in the model validates a recursive summary or exports facts
from a vacuous path.
