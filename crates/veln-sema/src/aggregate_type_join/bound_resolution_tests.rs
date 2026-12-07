use super::*;

fn record(fields: &[(&str, Type)]) -> Type {
    Type::Record(
        fields
            .iter()
            .map(|(name, ty)| ((*name).into(), ty.clone()))
            .collect(),
    )
}

#[test]
fn record_width_bounds_select_dual_candidates_without_synthesizing_a_meet() {
    let adts = AdtRegistry::from_validated_source_less_descriptors(vec![]).unwrap();
    let narrow = record(&[("id", Type::int())]);
    let wide = record(&[("id", Type::int()), ("label", Type::string())]);
    let disjoint = record(&[("other", Type::int())]);
    for contributions in [[&narrow, &wide], [&wide, &narrow]] {
        assert_eq!(
            bounded_join_refs(&adts, &contributions),
            Some(narrow.clone())
        );
        assert_eq!(
            bounded_generic_join_refs(&adts, &contributions),
            Some(narrow.clone())
        );
        assert_eq!(bounded_meet_refs(&adts, &contributions), Some(wide.clone()));
    }
    for contributions in [[&narrow, &disjoint], [&disjoint, &narrow]] {
        assert_eq!(bounded_join_refs(&adts, &contributions), None);
        assert_eq!(bounded_meet_refs(&adts, &contributions), None);
    }
}

#[test]
fn generic_bounds_complete_structural_holes_without_changing_empty_bound_policy() {
    let adts = AdtRegistry::from_validated_source_less_descriptors(vec![]).unwrap();
    assert_eq!(bounded_join_refs(&adts, &[]), None);
    assert_eq!(bounded_meet_refs(&adts, &[]), None);
    assert_eq!(bounded_generic_join_refs(&adts, &[]), Some(Type::Unknown));
    assert_eq!(
        bounded_generic_join_refs(&adts, &[&Type::Unknown, &Type::Unknown]),
        Some(Type::Unknown)
    );

    let left = record(&[("a", Type::int()), ("b", Type::Unknown)]);
    let right = record(&[("b", Type::string()), ("a", Type::Unknown)]);
    let complete = record(&[("a", Type::int()), ("b", Type::string())]);
    for contributions in [[&left, &right], [&right, &left]] {
        assert_eq!(
            bounded_generic_join_refs(&adts, &contributions),
            Some(complete.clone())
        );
    }
    // A single incomplete contribution retains its shape instead of turning
    // into an unconstrained root hole.
    assert_eq!(
        bounded_generic_join_refs(&adts, &[&left]),
        Some(left.clone())
    );
    assert_eq!(bounded_meet_refs(&adts, &[&left]), Some(left));
}

fn variadic_callback(input: &Type, output: &Type, effects: &[&str]) -> Type {
    Type::Function {
        params: vec![input.clone()].into(),
        variadic: Some(Box::new(input.clone())),
        return_type: Box::new(output.clone()),
        effects: effects.iter().map(|effect| (*effect).into()).collect(),
    }
}

#[test]
fn nested_callback_bounds_keep_input_meets_result_joins_and_effect_union() {
    let adts = AdtRegistry::from_validated_source_less_descriptors(vec![]).unwrap();
    let narrow = record(&[("id", Type::int())]);
    let wide = record(&[("id", Type::int()), ("label", Type::string())]);
    let first = record(&[("callback", variadic_callback(&narrow, &wide, &["zeta"]))]);
    let second = record(&[("callback", variadic_callback(&wide, &narrow, &["alpha"]))]);
    let joined = record(&[(
        "callback",
        variadic_callback(&wide, &narrow, &["alpha", "zeta"]),
    )]);
    for contributions in [[&first, &second], [&second, &first]] {
        assert_eq!(
            bounded_join_refs(&adts, &contributions),
            Some(joined.clone())
        );
        assert_eq!(
            bounded_generic_join_refs(&adts, &contributions),
            Some(joined.clone())
        );
        // Neither contributed callback accepts the other. A meet must not
        // reuse the structural join merely because the scheduler is shared.
        assert_eq!(bounded_meet_refs(&adts, &contributions), None);
    }
}

#[test]
fn a_late_contributed_meet_resolves_unrelated_bounds_in_every_order() {
    let adts = AdtRegistry::from_validated_source_less_descriptors(vec![]).unwrap();
    let id = record(&[("id", Type::int())]);
    let label = record(&[("label", Type::string())]);
    let both = record(&[("id", Type::int()), ("label", Type::string())]);
    assert_eq!(bounded_meet_refs(&adts, &[&id, &label]), None);
    for contributions in [
        [&id, &label, &both],
        [&id, &both, &label],
        [&label, &id, &both],
        [&label, &both, &id],
        [&both, &id, &label],
        [&both, &label, &id],
    ] {
        assert_eq!(bounded_meet_refs(&adts, &contributions), Some(both.clone()));
    }
}

#[test]
fn generic_callback_bounds_complete_holes_in_fixed_and_variadic_inputs() {
    let adts = AdtRegistry::from_validated_source_less_descriptors(vec![]).unwrap();
    let first = variadic_callback(&Type::Unknown, &Type::string(), &[]);
    let second = variadic_callback(&Type::int(), &Type::Unknown, &[]);
    let complete = variadic_callback(&Type::int(), &Type::string(), &[]);
    for contributions in [[&first, &second], [&second, &first]] {
        assert_eq!(
            bounded_generic_join_refs(&adts, &contributions),
            Some(complete.clone())
        );
    }
}
