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
}

#[test]
fn a_single_incomplete_bound_retains_its_structure() {
    let adts = AdtRegistry::from_validated_source_less_descriptors(vec![]).unwrap();
    let left = record(&[("a", Type::int()), ("b", Type::Unknown)]);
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
    }
}

#[test]
fn unrelated_callback_meets_do_not_reuse_structurally_synthesized_joins() {
    let adts = AdtRegistry::from_validated_source_less_descriptors(vec![]).unwrap();
    let narrow = record(&[("id", Type::int())]);
    let wide = record(&[("id", Type::int()), ("label", Type::string())]);
    let first = record(&[("callback", variadic_callback(&narrow, &wide, &["zeta"]))]);
    let second = record(&[("callback", variadic_callback(&wide, &narrow, &["alpha"]))]);
    for contributions in [[&first, &second], [&second, &first]] {
        assert!(bounded_join_refs(&adts, &contributions).is_some());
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

#[test]
fn contributed_candidate_cache_matches_all_pairs_after_every_admission() {
    let adts = AdtRegistry::from_validated_source_less_descriptors(vec![]).unwrap();
    let candidates = [
        record(&[("id", Type::int())]),
        record(&[("id", Type::int()), ("label", Type::string())]),
        record(&[("other", Type::int())]),
    ];
    for direction in [BoundDirection::Join, BoundDirection::Meet] {
        for sequence in 0..3_usize.pow(5) {
            let mut sequence = sequence;
            let mut contributions = Vec::new();
            let mut state = ContributedCandidateState::new_refs(&adts, &[], direction);
            assert!(state.valid.is_empty());
            assert_eq!(state.result(), None);
            for _ in 0..5 {
                contributions.push(&candidates[sequence % 3]);
                sequence /= 3;
                state.admit_refs(&adts, &contributions);
                let expected_valid = contributions
                    .iter()
                    .map(|candidate| {
                        contributions
                            .iter()
                            .all(|other| candidate_relation(candidate, other, direction, &adts))
                    })
                    .collect::<Vec<_>>();
                assert_eq!(state.valid, expected_valid);
                let expected_selected = contributions
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| expected_valid[*index])
                    .min_by_key(|(_, candidate)| candidate_order_key(candidate))
                    .map(|(index, _)| index);
                assert_eq!(state.selected, expected_selected);
                assert_eq!(
                    state.result(),
                    expected_selected.map(|index| contributions[index].clone())
                );
                let rebuilt = ContributedCandidateState::new_refs(&adts, &contributions, direction);
                assert_eq!(state.valid, rebuilt.valid);
                assert_eq!(state.result(), rebuilt.result());
            }
        }
    }
}

#[test]
fn bounded_scheduler_produces_exactly_one_root_for_success_failure_and_holes() {
    let adts = AdtRegistry::from_validated_source_less_descriptors(vec![]).unwrap();
    let narrow = record(&[("id", Type::int())]);
    let wide = record(&[("id", Type::int()), ("label", Type::string())]);
    let shapes = [
        Type::Unknown,
        Type::int(),
        Type::string(),
        record(&[]),
        narrow.clone(),
        wide.clone(),
        record(&[("nested", record(&[("value", Type::Unknown)]))]),
        Type::option(narrow.clone()),
        Type::option(wide.clone()),
        Type::Function {
            params: vec![].into(),
            variadic: None,
            return_type: Box::new(Type::int()),
            effects: vec![],
        },
        Type::Function {
            params: vec![Type::int(), Type::Unknown].into(),
            variadic: None,
            return_type: Box::new(Type::option(Type::Unknown)),
            effects: vec![],
        },
        variadic_callback(&narrow, &wide, &["a"]),
        variadic_callback(&wide, &narrow, &["b"]),
        record(&[("callback", variadic_callback(&wide, &narrow, &[]))]),
    ];
    for direction in [BoundDirection::Join, BoundDirection::Meet] {
        for allow_holes in [false, true] {
            assert_eq!(
                resolve_bounded_results(&adts, &[], direction, allow_holes).len(),
                1
            );
            for left in &shapes {
                assert_eq!(
                    resolve_bounded_results(&adts, &[left], direction, allow_holes).len(),
                    1
                );
                for right in &shapes {
                    let results =
                        resolve_bounded_results(&adts, &[left, right], direction, allow_holes);
                    assert_eq!(
                        results.len(),
                        1,
                        "left={left:?}, right={right:?}, holes={allow_holes}"
                    );
                }
            }
        }
    }
}

#[test]
fn contributed_meet_requires_exact_irrelevant_arguments() {
    let parsed = veln_syntax::parse(&veln_source::SourceFile::new(
        "main.veln",
        "type Ignored<T>\n  Empty\nend\n",
    ));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let base = AdtRegistry::from_validated_source_less_descriptors(vec![]).unwrap();
    let adts = AdtRegistry::from_module_with_base(&module, &base);
    let ignored = |variant| {
        Type::named(
            "Ignored",
            vec![Type::variant_refinement("State", vec![], vec![variant])],
        )
    };
    let ready = ignored("Ready".into());
    let closed = ignored("Closed".into());
    assert!(is_assignable_nested_with_registry(&ready, &closed, &adts));
    assert_eq!(
        bounded_meet_refs(&adts, &[&ready, &ready]),
        Some(ready.clone())
    );
    for pair in [[&ready, &closed], [&closed, &ready]] {
        assert_eq!(bounded_meet_refs(&adts, &pair), None, "{pair:?}");
    }
}
