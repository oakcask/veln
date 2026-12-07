use super::*;
use crate::{oracle, workloads::*};

fn outcome(q: &Query, policy: Policy) -> Outcome {
    Model::default()
        .run(std::slice::from_ref(q), policy)
        .unwrap()
        .outcomes[&q.id]
}

#[test]
fn hand_prepared_truth_order_and_outcomes() {
    for (name, q, expected) in mandatory() {
        assert_eq!(oracle::decide(&q), Ok(expected), "oracle: {name}");
        assert_eq!(outcome(&q, POLICY), expected, "candidate: {name}");
    }
}

#[test]
fn finite_formula_corpus_agrees_with_independent_oracle() {
    // 24 formulas, all 576 assumption/goal pairs. The concrete evaluator
    // independently constructs order representatives for each pair.
    let base = vec![
        Formula::literal(false),
        Formula::literal(true),
        boolean(10),
        boolean(11),
        Formula::BoolEq(Bool::Value(Path::scalar(10)), Bool::Value(Path::scalar(11))),
        Formula::lt(int(0), Int::Literal(0)),
        Formula::le(int(0), Int::Literal(0)),
        Formula::lt(int(0), int(1)),
        Formula::le(int(0), int(1)),
        Formula::eq(int(0), int(1)),
        Formula::le(Int::Literal(i64::MIN), int(0)),
        Formula::lt(int(0), Int::Literal(i64::MAX)),
    ];
    let mut corpus = base.clone();
    for (index, f) in base.iter().enumerate() {
        corpus.push(match index % 3 {
            0 => f.clone().negate(),
            1 => Formula::And(vec![f.clone(), base[(index + 1) % base.len()].clone()]),
            _ => Formula::Or(vec![f.clone(), base[(index + 1) % base.len()].clone()]),
        });
    }
    assert_eq!(corpus.len(), 24);
    for facts in &corpus {
        for goal in &corpus {
            let q = query(0, facts.clone(), goal.clone());
            let expected = oracle::decide(&q).unwrap();
            assert_eq!(outcome(&q, POLICY), expected, "{q:?}");
        }
    }
}

#[test]
fn signed_endpoints_and_discrete_order_not_mathematical_reals() {
    for (lo, hi, expected) in [
        (i64::MIN, i64::MIN + 1, Outcome::Vacuous),
        (i64::MAX - 1, i64::MAX, Outcome::Vacuous),
        (i64::MIN, i64::MIN + 2, Outcome::Proven),
        (i64::MAX - 2, i64::MAX, Outcome::Proven),
    ] {
        let q = query(
            0,
            Formula::And(vec![
                Formula::lt(Int::Literal(lo), int(0)),
                Formula::lt(int(0), Int::Literal(hi)),
            ]),
            Formula::literal(true),
        );
        assert_eq!(oracle::decide(&q), Ok(expected));
        assert_eq!(outcome(&q, POLICY), expected);
    }
    let q = query(
        0,
        Formula::And(vec![
            Formula::lt(Int::Literal(i64::MAX - 2), int(0)),
            Formula::lt(int(0), int(1)),
            Formula::lt(int(1), Int::Literal(i64::MAX)),
        ]),
        Formula::literal(true),
    );
    assert_eq!(oracle::decide(&q), Ok(Outcome::Vacuous));
    assert_eq!(outcome(&q, POLICY), Outcome::Vacuous);
}

#[test]
fn identity_field_sequence_and_boolean_condition_alias() {
    let field = |root, fields| Int::Value(Path { root, fields });
    let original = field(0, vec![1, 2]);
    let facts = Formula::lt(Int::Literal(0), original.clone());
    for other in [
        field(1, vec![1, 2]),
        field(0, vec![2, 1]),
        field(0, vec![1, 3]),
    ] {
        let q = query(0, facts.clone(), Formula::lt(Int::Literal(0), other));
        assert_eq!(oracle::decide(&q), Ok(Outcome::Unknown(Reason::Mixed)));
        assert_eq!(outcome(&q, POLICY), Outcome::Unknown(Reason::Mixed));
    }
    let alias = field(2, vec![7]);
    let q = query(
        0,
        Formula::And(vec![facts, Formula::eq(original, alias.clone())]),
        Formula::lt(Int::Literal(0), alias),
    );
    assert_eq!(oracle::decide(&q), Ok(Outcome::Proven));
    assert_eq!(outcome(&q, POLICY), Outcome::Proven);
}

#[test]
fn boolean_condition_alias_preserves_both_branches() {
    // b iff x > 0, supplied as resolved logical facts, not function unfolding.
    let condition = Formula::lt(Int::Literal(0), int(0));
    let equivalence = Formula::And(vec![
        Formula::Or(vec![boolean(10).negate(), condition.clone()]),
        Formula::Or(vec![condition.clone().negate(), boolean(10)]),
    ]);
    for (b, goal) in [
        (boolean(10), condition.clone()),
        (boolean(10).negate(), condition.negate()),
    ] {
        let q = query(0, Formula::And(vec![equivalence.clone(), b]), goal);
        assert_eq!(oracle::decide(&q), Ok(Outcome::Proven));
        assert_eq!(outcome(&q, POLICY), Outcome::Proven);
    }
}

#[test]
fn hand_prepared_exhaustion_and_state_preservation() {
    let q = query(0, Formula::literal(true), Formula::literal(true));
    assert_eq!(
        outcome(&q, Policy { steps: 2, ..POLICY }),
        Outcome::Unknown(Reason::Steps)
    );
    assert_eq!(outcome(&q, Policy { steps: 3, ..POLICY }), Outcome::Proven);
    assert_eq!(
        outcome(
            &q,
            Policy {
                retention: 1,
                ..POLICY
            }
        ),
        Outcome::Unknown(Reason::Retention)
    );
    assert_eq!(
        outcome(
            &q,
            Policy {
                retention: 2,
                ..POLICY
            }
        ),
        Outcome::Proven
    );
    // Even an inconsistent context is not vacuous until established.
    let impossible = query(0, Formula::literal(false), Formula::literal(false));
    assert_eq!(
        outcome(&impossible, Policy { steps: 1, ..POLICY }),
        Outcome::Unknown(Reason::Steps)
    );
    assert_eq!(outcome(&impossible, POLICY), Outcome::Vacuous);
    let mut model = Model::default();
    for q in [alias_query(0), impossible] {
        let partial = model
            .run(
                std::slice::from_ref(&q),
                Policy {
                    steps: 100,
                    ..POLICY
                },
            )
            .unwrap();
        assert_eq!(partial.metrics.retained, 0);
        assert_eq!(
            model.run(std::slice::from_ref(&q), POLICY),
            Model::default().run(&[q], POLICY)
        );
    }
}

#[test]
fn exact_default_boundary_and_no_partial_authority() {
    for extra in [-1, 0, 1] {
        let queries = boundary(extra);
        let report = Model::default().run(&queries, POLICY).unwrap();
        assert_eq!(
            report.metrics.steps,
            (POLICY.steps as i64 + extra.min(0) as i64) as u64
        );
        assert_eq!(
            report.outcomes[&17],
            if extra <= 0 {
                Outcome::Proven
            } else {
                Outcome::Unknown(Reason::Steps)
            }
        );
        assert_eq!(report.metrics.retained, 0);
    }
    let mut queries = boundary(0);
    queries.push(query(18, Formula::literal(true), Formula::literal(true)));
    let report = Model::default().run(&queries, POLICY).unwrap();
    assert_eq!(report.outcomes[&17], Outcome::Proven);
    assert_eq!(report.outcomes[&18], Outcome::Unknown(Reason::Steps));
}

#[test]
fn aggregate_scope_survives_splitting_summary_reuse_and_component_layout() {
    let queries: Vec<_> = (0..32).map(alias_query).collect();
    // Resetting per call would (incorrectly for a unit) accept all members.
    assert!(
        queries
            .iter()
            .all(|q| outcome(q, POLICY) == Outcome::Proven)
    );
    let expected = Model::default().run(&queries, POLICY).unwrap();
    assert_eq!(expected.metrics.steps, POLICY.steps);
    assert_eq!(outcome_counts(&expected), [17, 0, 0, 0, 15, 0]);
    // Splitting into synthetic calls, summaries, or component-sized groups
    // does not open another unit or grant any facts from a pending summary.
    for size in [1, 2, 4, 8, 16, 32] {
        let mut split: Vec<_> = queries.chunks(size).map(|group| group.to_vec()).collect();
        split.reverse();
        let flattened: Vec<_> = split.into_iter().flatten().collect();
        assert_eq!(Model::default().run(&flattened, POLICY).unwrap(), expected);
    }
}

#[test]
fn failed_or_pending_summaries_do_not_authorize_publication() {
    let expected = Model::default()
        .run(&(0..32).map(alias_query).collect::<Vec<_>>(), POLICY)
        .unwrap();
    let mut failed_component: Vec<_> = (0..4).map(alias_query).collect();
    failed_component[3].goal = failed_component[3].goal.clone().negate();
    let report = Model::default().run(&failed_component, POLICY).unwrap();
    assert_eq!(report.outcomes[&3], Outcome::Refuted);
    let publish = |r: &Report| r.outcomes.values().all(|o| *o == Outcome::Proven);
    assert!(!publish(&report));
    assert!(!publish(&expected));
    // An unchecked positive-result promise is not inserted as a fact.
    let unchecked = query(
        0,
        Formula::literal(true),
        Formula::lt(Int::Literal(0), int(0)),
    );
    assert_eq!(outcome(&unchecked, POLICY), Outcome::Unknown(Reason::Mixed));
}

#[test]
fn mandatory_domain_has_a_reviewable_conservative_bound() {
    // A<=4 atoms, I<=4 integer paths (V<=5), N<=32 formula nodes.
    // <=16 valuations * (valuation + eval + E + V*E + bit carries).
    let per_query_bound = 16 * (1 + 32 + 12 + 5 * 12 + 4);
    assert_eq!(per_query_bound, 1744);
    assert!(32 * per_query_bound < POLICY.steps);
    let cases = mandatory();
    for (_, q, _) in &cases {
        let (prepared, _) = inspect(std::slice::from_ref(q), POLICY).unwrap();
        assert!(prepared[0].atoms.len() <= 4);
        assert!(prepared[0].integers.len() <= 4);
        let report = Model::default()
            .run(std::slice::from_ref(q), POLICY)
            .unwrap();
        assert!(report.metrics.steps <= per_query_bound);
        assert!(report.metrics.peak <= 30);
    }
    // Dense contradictory valuations exercise negative-cycle closure, unlike
    // the cheap unconstrained Boolean-only corpus.
    let q = query(
        0,
        Formula::And(vec![
            Formula::le(int(0), int(1)),
            Formula::le(int(1), int(2)),
            Formula::le(int(2), int(3)),
        ]),
        Formula::le(int(0), int(3)),
    );
    let batch: Vec<_> = (0..32).map(|id| Query { id, ..q.clone() }).collect();
    let report = Model::default().run(&batch, POLICY).unwrap();
    assert_eq!(outcome_counts(&report), [32, 0, 0, 0, 0, 0]);
    assert!(report.metrics.steps <= 32 * per_query_bound);
}

#[test]
fn finite_caps_and_validation_apply_before_vacuity() {
    let q = query(
        0,
        Formula::literal(false),
        Formula::Bool(Bool::Value(Path {
            root: 0,
            fields: vec![0; 129],
        })),
    );
    assert_eq!(Model::default().run(&[q], POLICY), Err(InputError::PathCap));
    let q = query(
        0,
        Formula::literal(false),
        Formula::And(vec![boolean(0), Formula::le(int(0), Int::Literal(0))]),
    );
    assert_eq!(
        Model::default().run(&[q], POLICY),
        Err(InputError::ConflictingTypes)
    );
}

#[test]
fn invalid_unit_identity_policy_and_count_reject_before_search() {
    let q = query(0, Formula::literal(true), Formula::literal(true));
    assert_eq!(
        Model::default().run(&[q.clone(), q.clone()], POLICY),
        Err(InputError::DuplicateObligation)
    );
    assert_eq!(
        Model::default().run(
            std::slice::from_ref(&q),
            Policy {
                version: 2,
                ..POLICY
            }
        ),
        Err(InputError::UnsupportedPolicy)
    );
    assert_eq!(
        Model::default().run(&vec![q; 257], POLICY),
        Err(InputError::InputCap)
    );
}

#[test]
fn formula_size_and_depth_caps_apply_before_vacuity() {
    let q = query(
        0,
        Formula::literal(false),
        Formula::And((0..129).map(boolean).collect()),
    );
    assert_eq!(Model::default().run(&[q], POLICY), Err(InputError::AtomCap));
    let q = query(
        0,
        Formula::literal(false),
        Formula::And(vec![Formula::literal(true); 4096]),
    );
    assert_eq!(
        Model::default().run(&[q], POLICY),
        Err(InputError::FormulaCap)
    );
    let q = query(
        0,
        Formula::literal(false),
        (0..128).fold(Formula::literal(true), |f, _| f.negate()),
    );
    assert_eq!(
        Model::default().run(&[q], POLICY),
        Err(InputError::DepthCap)
    );
}

#[test]
fn integer_and_atom_caps_are_independent() {
    let q = query(
        0,
        Formula::literal(false),
        Formula::And(
            (0..129)
                .map(|i| Formula::le(int(i), Int::Literal(0)))
                .collect(),
        ),
    );
    // Either resource is independently bounded; atom cap is checked first.
    assert_eq!(Model::default().run(&[q], POLICY), Err(InputError::AtomCap));
    let q = query(
        0,
        Formula::literal(false),
        Formula::And(
            (0..65)
                .map(|i| Formula::le(int(2 * i), int(2 * i + 1)))
                .collect(),
        ),
    );
    assert_eq!(
        Model::default().run(&[q], POLICY),
        Err(InputError::IntegerCap)
    );
}

#[test]
fn aggregate_input_units_are_capped_before_vacuity() {
    let template = generated()
        .into_iter()
        .find(|(name, _)| name == "record-128")
        .unwrap()
        .1
        .remove(0);
    let queries: Vec<_> = (0..256)
        .map(|id| Query {
            id,
            ..template.clone()
        })
        .collect();
    assert_eq!(
        Model::default().run(&queries, POLICY),
        Err(InputError::InputCap)
    );
    let q = query(
        0,
        Formula::literal(false),
        Formula::And(vec![Formula::literal(true); 4094]),
    );
    assert_eq!(outcome(&q, POLICY), Outcome::Vacuous);
}

#[test]
fn oracle_refuses_to_claim_results_outside_its_complete_domain() {
    assert_eq!(oracle::decide(&alias_query(0)), Err("oracle domain cap"));
    let q = query(
        0,
        Formula::literal(true),
        Formula::And((0..4).map(boolean).collect()),
    );
    assert_eq!(oracle::decide(&q), Err("oracle domain cap"));
}

#[test]
fn measured_doublings_cut_off_and_controls_do_not_search() {
    for (name, queries) in generated() {
        let control = Model::control(&queries, POLICY).unwrap();
        assert_eq!(control.steps, 0);
        assert_eq!(control.peak, 0);
        let report = Model::default().run(&queries, POLICY).unwrap();
        assert_eq!(report.metrics.input_units, control.input_units);
        assert!(report.metrics.steps <= POLICY.steps);
        assert!(report.metrics.peak <= POLICY.retention);
        assert_eq!(report.metrics.retained, 0);
        if name.starts_with("record-") {
            assert_eq!(outcome_counts(&report), [1, 0, 0, 0, 0, 0]);
            assert_eq!(report.metrics.steps, 183);
            assert_eq!(report.metrics.peak, 22);
        }
        if matches!(
            name.as_str(),
            "boolean-16" | "boolean-32" | "boolean-64" | "boolean-128" | "alias-8" | "order-16"
        ) {
            assert_eq!(report.outcomes[&0], Outcome::Unknown(Reason::Steps));
        }
    }
}

#[test]
fn deterministic_measurement_projection_is_current() {
    assert_eq!(measurements(true), include_str!("../measurements.csv"));
}
