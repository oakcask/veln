# Isolated predicate work model

This maintenance package has no production dependencies or compiler integration.
It consumes resolved immutable scalar paths, not Veln source or unchecked call
summaries. `src/oracle.rs` enumerates concrete truth/order representatives;
`src/model.rs` enumerates atomic truth assignments and checks difference constraints.
Neither procedure calls the other.

## Inputs and outcomes

The Rust interface accepts a complete verification unit as a slice of `Query`
values. Each query has a unique stable obligation `id`, a `facts` formula and a
`goal` formula. A scalar path is a resolved root identity plus an ordered field
sequence, not a source spelling. `Model::run` validates and schedules the unit
by obligation ID, then shares one policy budget across all its queries.
`Model::control` validates the same inputs without proof search. The binary
runs the fixed measurement workloads; it does not parse Veln source or accept
arbitrary queries from the command line.

The caller supplies `facts` as logical premises. The model checks implications
under those premises; it does not check that source bodies or summaries justify
them. Summary-shaped workloads do not authenticate or publish summaries.

| Result | Meaning under the supplied facts |
| --- | --- |
| `Proven` | At least one assignment satisfies the facts, and every such assignment satisfies the goal. |
| `Refuted` | At least one assignment satisfies the facts, and every such assignment violates the goal. A single counterexample is insufficient. |
| `Vacuous` | No assignment satisfies the facts. This is distinct from a non-vacuous proof. |
| `Unknown(Mixed)` | Both satisfying and violating goal assignments exist under the facts. |
| `Unknown(Steps)` / `Unknown(Retention)` | Search did not establish an outcome within the remaining unit allowance. Later queries receive the same budget reason without further search. |

Invalid input rejects the whole unit with `InputError` before search, even
when a query has inconsistent facts. Errors include duplicate obligation IDs,
conflicting scalar types for one path, exceeded input caps, and unsupported
policy versions. They are not proof outcomes or source-language diagnostics.
Scratch proof state is released after every query, including exhaustion;
reusing a `Model` retains allocation capacity but not facts, results or budgets.

## Fixed workload envelope

These caps precede measurement. Do not expand them in response to a timeout.

- At most 256 obligations per verification unit, 65,536 input units in total,
  4,096 formula nodes per obligation, formula nesting 128, 128 distinct atoms,
  128 integer identities per obligation, and 128 fields per path.
- Doubling series: 4, 8, 16, 32, 64, 128 for Boolean formulas, order chains,
  path depth, repeated queries, summary-shaped obligations and
  recursive-component-shaped groups. Copy-equality chains stop at 64 values
  (128 primitive atoms); 128 values would exceed the predeclared atom cap.
  Boolean search uses independent Boolean identities in a tautology so
  successful completion requires all assignments.
- One no-search control constructs and validates exactly the same inputs for
  every measured workload. Cold and warm runs and reversed declaration order
  use the same policy and canonical obligation IDs.
- Initial exploratory policy: 262,144 proof steps, 4,096 retained logical slots.
  This is a measurement ceiling, not the recommended default. The measurement
  command also runs the maintained policy and exact exhaustion boundaries.
- The independent oracle is restricted to at most three integer paths, three
  Boolean paths, eight non-endpoint integer literals, and 100,000 assignments.
  For n integer paths it uses literals, signed endpoints and up to n positions
  on either side of each literal/endpoint, clipped to signed 64-bit. This is a
  complete order-representative domain for comparisons, not random sampling.
  The tests also exhaust a separate finite Boolean/comparison formula corpus.

Run tests with `bash scripts/agent-test -p veln-repo-predicate-model`.
Run all measurements with
`bash scripts/agent-run cargo run --release -p veln-repo-predicate-model`.
CSV records deterministic input units, proof steps, final/peak retained slots,
logical outcomes, policy version and both limits, plus auxiliary input/total
nanoseconds. Total time includes preparation; do not subtract independently
measured control times or interpret total time as pure proof time. Timings are
not pass thresholds. `measurements.csv` is a checked deterministic projection (timing
columns omitted); tests regenerate and compare it. To refresh that projection,
run the same command with `-- --deterministic` and redirect to the CSV file.

See [the maintained policy rationale](../../docs/reference/source-decisions/predicate-work-policy.md)
for the mandatory domain, scope, cutoff costs, and oracle completeness argument.

## Maintained measurement interpretation

The selected v1 policy is 65,536 steps and 1,024 live proof slots. The initial
262,144 / 4,096 exploratory ceiling remains in the workload for comparison.
All numbers below are deterministic counters, not timing requirements.

| Shape | Adjacent sizes | Steps under v1 | Observation |
| --- | --- | --- | --- |
| Boolean tautologies | 4 / 8 / 16 | 334 / 9,470 / 65,536 | First two proven; 16 hits step cutoff. |
| Copy-equality chain | 4 / 8 | 3,649 / 65,536 | Four proven; eight exhaust even the exploratory ceiling. |
| Inclusive order chain | 4 / 8 / 16 | 207 / 3,103 / 65,536 | Sixteen exhaust; no unbounded transitivity claim. |
| Record path depth | 4 through 128 | 183 at every size | Input units grow 24 to 396, peak stays 22 slots. |
| Repeated cheap query | 64 / 128 | 2,496 / 4,992 | Every occurrence charged; final proof retention is zero. |
| Repeated summary obligation | 16 / 32 | 58,384 / 65,536 | Sixteen proven; 32 has 17 proven and 15 budget unknown. |
| Component-shaped group | 16 / 32 | 58,385 / 65,536 | A refuted member at 16; budget unknowns at 32. Neither group is publishable. |
| Exact step boundary | limit minus one / exact / plus one | 65,535 / 65,536 / 65,536 | Established outcomes survive exact exhaustion; incomplete last query is unknown. |
| Retention boundary | 21 / 22 slots | See CSV | Same record query is retention-unknown / proven. |

The CSV records every doubling through the family cap, both policies, and
all control/cold/warm/reversed-order modes. The default maximum observed peak
is 514 logical slots. Controls search zero steps and retain zero proof slots.
Input inspection stores canonical input metadata separately from logical proof
slots. Warm runs reuse allocation capacity, not any proof or assumption.

The hot path is truth-assignment enumeration and repeated graph feasibility,
not record-path traversal. The input caps bound normalization and lookup costs;
there is no broad fallback after budget exhaustion. The candidate is a
conservative baseline rather than an optimized conjunction prover. Its cutoff
is evidence for narrowing this policy's guarantee, not evidence that these
families inherently require exponential proof. Auxiliary timings are emitted
on every run for local comparisons; the checked CSV omits machine-dependent
samples and paths.

## Verification map

| Required observation | Model-adjacent evidence |
| --- | --- |
| Mandatory fragment; signed endpoints; universal proof/refutation, vacuity and mixed inputs | `hand_prepared_truth_order_and_outcomes`, `signed_endpoints_and_discrete_order_not_mathematical_reals`, `identity_field_sequence_and_boolean_condition_alias`, `boolean_condition_alias_preserves_both_branches`; independent oracle plus 576 assumption/goal corpus pairs. |
| Exact mandatory domain and work bound | `mandatory_domain_has_a_reviewable_conservative_bound`; the arithmetic bound covers any formula inside the domain, not just listed examples. |
| Doubling formulas, aliases and paths; no-search control | `measured_doublings_cut_off_and_controls_do_not_search`; all `boolean`, `alias`, `order` and `record` CSV families. |
| Repeated/split queries, summary reuse, recursive-component-shaped group | `aggregate_scope_survives_splitting_summary_reuse_and_component_layout`, `failed_or_pending_summaries_do_not_authorize_publication`; `repeat`, `summary`, `component` CSV families. Every occurrence recomputes its proof; there is no unchecked-summary input API. |
| Exhaustion reason and unchanged state | `hand_prepared_exhaustion_and_state_preservation`, `exact_default_boundary_and_no_partial_authority`; step and retention boundary CSV families. |
| Cold/warm and reversed declaration order | `deterministic_measurement_projection_is_current`; measurement generation compares complete reports for all three modes at every shape and policy. |
| Oracle limits; finite input caps before vacuity | `oracle_refuses_to_claim_results_outside_its_complete_domain`, `finite_caps_and_validation_apply_before_vacuity`, `invalid_unit_identity_policy_and_count_reject_before_search`, `formula_size_and_depth_caps_apply_before_vacuity`, `integer_and_atom_caps_are_independent`, `aggregate_input_units_are_capped_before_vacuity`. |

`src/tests.rs` owns these isolated-model tests; no toolchain harness or stdlib
API test substitutes for them. The maintained measurement projection is checked
by ordinary workspace Rust tests. No production acceptance claim follows from
a synthetic group passing: body/flow transfer, dependency closure construction,
recursive proof validation and summary publication still require integration.
