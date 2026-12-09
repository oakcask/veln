use super::*;

// Exercise body/effect probes with fresh remapped subsets, not cached admission.
fn probe(
    expr: &Expr,
    context: &PrivateSignatureInferContext<'_, '_>,
    cache: &mut Option<Box<NumericShapeCache>>,
) -> Type {
    let arguments = CheckedEffectArgumentTypes::new(&[], &Default::default());
    infer_numeric_operand_shape(
        expr,
        None,
        context.current_module,
        context.current_package,
        context.uses,
        referenced_private_bindings(expr, context.bindings),
        &arguments,
        context.adts,
        None,
        Some(cache),
    )
}

#[test]
fn numeric_boundary_cache_rechecks_unknown_alias_completion_and_rollback() {
    let mut bindings = PrivateBindings::without_builtin(vec![
        Binding::new("x".into(), Type::Unknown),
        Binding::new("alias".into(), Type::Unknown),
    ]);
    bindings.link_monotype_alias(1, Some(0));
    with_query("x", bindings, |expr, context| {
        let mut cache = None;
        for _ in 0..2 {
            assert_eq!(probe(expr, context, &mut cache), Type::Unknown);
        }
        context.bindings.begin_inference_transaction();
        context.bindings.set_inferred_type(1, Type::float());
        assert_eq!(probe(expr, context, &mut cache), Type::float());
        context.bindings.rollback_inference_transaction();
        assert_eq!(probe(expr, context, &mut cache), Type::Unknown);
        assert_eq!(context.bindings[0].ty, Type::Unknown);
        context.bindings.begin_inference_transaction();
        context.bindings.set_inferred_type(1, Type::int());
        context.bindings.commit_inference_transaction();
        assert_eq!(probe(expr, context, &mut cache), Type::int());
    });
}

#[test]
fn numeric_boundary_cache_tracks_absent_and_replaced_names_and_capture_writes() {
    with_query(
        "x + x",
        PrivateBindings::without_builtin(vec![]),
        |expr, context| {
            let mut cache = None;
            // Recovery Int is not accepted invocation evidence.
            assert_eq!(probe(expr, context, &mut cache), Type::int());
            context
                .bindings
                .push(Binding::new("x".into(), Type::float()));
            assert_eq!(probe(expr, context, &mut cache), Type::float());
            for _ in 0..2 {
                context.bindings.truncate(0);
                context.bindings.push(Binding::new("x".into(), Type::int()));
                context.bindings.begin_defer_capture();
                assert!(!context.bindings.is_defer_captured(0));
                assert_eq!(probe(expr, context, &mut cache), Type::int());
                assert!(context.bindings.is_defer_captured(0));
                context.bindings.end_defer_capture();
            }
        },
    );
}

#[test]
fn numeric_boundary_cache_compares_facts_not_subset_local_scope_tokens() {
    with_query(
        "x.value",
        PrivateBindings::without_builtin(vec![Binding::new(
            "x".into(),
            Type::Record(vec![("value".into(), Type::named("State", vec![]))]),
        )]),
        |expr, context| {
            let mut cache = None;
            let place = context
                .bindings
                .match_refinements
                .stable_place(expr)
                .unwrap();
            assert_eq!(
                probe(expr, context, &mut cache),
                Type::named("State", vec![])
            );
            for variant in ["Ready", "Closed", "Ready"] {
                let ty = Type::variant_refinement("State", vec![], vec![variant.into()]);
                context
                    .bindings
                    .match_refinements
                    .push_refinement(place, ty.clone());
                // Fresh subsets intern scope zero for different arm facts.
                let subset = referenced_private_bindings(expr, context.bindings);
                assert_eq!(subset.match_refinements.scope(), Some(0));
                assert_eq!(probe(expr, context, &mut cache), ty);
                context.bindings.match_refinements.restore(0);
                assert_eq!(
                    probe(expr, context, &mut cache),
                    Type::named("State", vec![])
                );
            }
        },
    );
}
