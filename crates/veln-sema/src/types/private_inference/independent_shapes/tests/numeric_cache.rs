use super::*;
use crate::types::TypeParameterIdentityContext;

// Exercise body/effect probes with fresh remapped subsets, not cached admission.
fn probe(
    expr: &Expr,
    context: &PrivateSignatureInferContext<'_, '_>,
    cache: &mut Option<Box<NumericShapeCache>>,
) -> Type {
    let arguments = CheckedEffectArgumentTypes::new(std::iter::empty(), &Default::default());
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
    for text in ["x.value", "begin\n x.value\nend"] {
        with_query(
            text,
            PrivateBindings::without_builtin(vec![Binding::new(
                "x".into(),
                Type::Record(vec![("value".into(), Type::named("State", vec![]))]),
            )]),
            |expr, context| {
                let mut cache = None;
                let read = match &expr.kind {
                    ExprKind::Begin { body, .. } => match &body[0].kind {
                        BodyLineKind::Expr { expr } => expr,
                        _ => unreachable!(),
                    },
                    _ => expr,
                };
                let place = context
                    .bindings
                    .match_refinements
                    .stable_place(read)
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
}

#[test]
fn numeric_boundary_cache_rechecks_remapped_subtrees_alias_groups_and_replacements() {
    let mut bindings = PrivateBindings::without_builtin(vec![
        Binding::new("x".into(), Type::Unknown),
        Binding::new("y".into(), Type::Unknown),
        Binding::new("z".into(), Type::int()),
    ]);
    bindings.link_monotype_alias(1, Some(0));
    with_query("x + (y + z)", bindings, |root, context| {
        let ExprKind::Binary { right, .. } = &root.kind else {
            panic!()
        };
        let mut cache = None;
        for _ in 0..2 {
            assert_eq!(probe(root, context, &mut cache), Type::int());
            // y moves from index 1 in the whole expression to index 0; the
            // captured alias group loses x and is renumbered at the same time.
            assert_eq!(probe(right, context, &mut cache), Type::int());
        }
        context.bindings.begin_inference_transaction();
        context.bindings.set_inferred_type(1, Type::float());
        assert_eq!(probe(right, context, &mut cache), Type::float());
        assert_eq!(probe(root, context, &mut cache), Type::float());
        context.bindings.rollback_inference_transaction();
        assert_eq!(probe(right, context, &mut cache), Type::int());
        assert_eq!(probe(root, context, &mut cache), Type::int());
        // The old y still exists, but a fresh innermost declaration is visible.
        context
            .bindings
            .push(Binding::new("y".into(), Type::float()));
        assert_eq!(probe(right, context, &mut cache), Type::float());
        context.bindings.truncate(3);
        assert_eq!(probe(right, context, &mut cache), Type::int());
    });
}

#[test]
fn numeric_input_preparation_rechecks_direct_writes_and_shared_capture_positions() {
    let bindings = PrivateBindings::without_builtin(vec![Binding::new("x".into(), Type::int())]);
    with_query("begin\n x\nend", bindings, |expr, context| {
        context.numeric_shape_only = true;
        let initial = NumericInputs::read(expr, context);
        assert!(std::rc::Rc::ptr_eq(
            &initial,
            &NumericInputs::read(expr, context)
        ));
        // Direct mutation uses DerefMut, not set_inferred_type.
        context.bindings[0].ty = Type::float();
        assert!(initial != NumericInputs::read(expr, context));
        context.bindings.begin_defer_capture();
        let before_capture = NumericInputs::read(expr, context);
        let subset = referenced_private_bindings(expr, context.bindings);
        let ExprKind::Begin { body, .. } = &expr.kind else {
            panic!()
        };
        let BodyLineKind::Expr { expr: read } = &body[0].kind else {
            panic!()
        };
        subset.record_defer_reference(read);
        assert!(before_capture != NumericInputs::read(expr, context));
        assert_eq!(
            context.bindings.defer_capture_position(0),
            Some(read.span.start.offset)
        );
        context.bindings.end_defer_capture();
    });
}

#[test]
fn numeric_independent_evidence_does_not_skip_hidden_alias_writes() {
    let mut bindings = PrivateBindings::without_builtin(vec![
        Binding::new("x".into(), Type::vec(Type::Unknown)),
        Binding::new("hidden".into(), Type::Unknown),
    ]);
    bindings.link_monotype_alias(1, Some(0));
    with_query("begin\n x\nend", bindings, |expr, context| {
        context.numeric_shape_only = true;
        for _ in 0..2 {
            let query = prepare(expr, None, context).unwrap();
            assert!(query.cached().is_none());
            let outcome = PrivateExprInference::successful(Type::vec(Type::Unknown));
            context.bindings.begin_inference_transaction();
            // The referenced x stays unchanged; only an unreferenced member
            // receives a completion write. That still forbids independent reuse.
            context
                .bindings
                .set_inferred_type(0, Type::vec(Type::Unknown));
            assert_eq!(context.bindings[1].ty, Type::vec(Type::Unknown));
            query.retain(expr, context, &outcome);
            context.bindings.rollback_inference_transaction();
            assert_eq!(context.bindings[1].ty, Type::Unknown);
        }
    });
}

#[test]
fn numeric_snapshot_import_merges_earlier_capture_positions_and_invalidates_siblings() {
    let binding = Binding::new("x".into(), Type::int());
    let mut captures = NumericShapeCaptures::default();
    let source = veln_source::SourceFile::new("main.veln", "fn fixture() -> ()\n ()\nend\n");
    let module = veln_ast::lower_surface_ast(&veln_syntax::parse(&source).tree);
    let snapshot = |at, captures: &mut NumericShapeCaptures| {
        PrivateBindings::for_numeric_shape(
            &module.functions[0],
            vec![(0, binding.clone(), at)],
            vec![1],
            captures,
        )
    };
    let first = snapshot(None, &mut captures);
    with_query("x", first, |expr, context| {
        let initial = NumericInputs::read(expr, context);
        for at in [Some(80), Some(20), None] {
            let sibling = snapshot(at, &mut captures);
            assert_eq!(
                sibling.defer_capture_position(0),
                Some(if at == Some(80) { 80 } else { 20 })
            );
        }
        assert_eq!(context.bindings.defer_capture_position(0), Some(20));
        assert!(initial != NumericInputs::read(expr, context));
        let replacement = Binding::new("x".into(), Type::int());
        let replacement = PrivateBindings::for_numeric_shape(
            &module.functions[0],
            vec![(0, replacement, None)],
            vec![1],
            &mut captures,
        );
        assert_eq!(replacement.defer_capture_position(0), None);
    });
}

#[test]
fn numeric_snapshots_and_lexical_subsets_retain_function_caller_context() {
    let source = veln_source::SourceFile::new(
        "main.veln",
        "fn fixture<T, U, effect E>(x: T) -> T\n x\nend\nfn plain() -> ()\n ()\nend\nfn unannotated<V>(x: V)\n x\nend\n",
    );
    let parsed = veln_syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty());
    let mut module = veln_ast::lower_surface_ast(&parsed.tree);
    for function in &mut module.functions {
        function.package_name = Some("test/pkg".into());
        function.module_name = Some("test/pkg::scope".into());
        let ordinary = PrivateBindings::for_function(function);
        let snapshot = PrivateBindings::for_numeric_shape(
            function,
            vec![],
            vec![],
            &mut NumericShapeCaptures::default(),
        );
        assert!(ordinary.return_context == snapshot.return_context);
        assert_eq!(
            ordinary.has_builtin_callsite(),
            snapshot.has_builtin_callsite()
        );
        for bindings in [&ordinary, &snapshot] {
            assert_numeric_caller_parameters(function, bindings);
            assert_numeric_subset_caller_context(function, bindings);
        }
    }
}

fn assert_numeric_caller_parameters(function: &veln_ast::Function, bindings: &PrivateBindings) {
    assert_eq!(bindings.caller(), function_key(function).as_ref());
    let parameters = bindings.caller_type_parameters();
    assert_eq!(parameters.is_some(), !function.type_binders.is_empty());
    if let Some(parameters) = parameters {
        let expected_parameters = TypeParameterIdentityContext::for_function(function);
        assert!(parameters.identity("E").is_none());
        for (ordinal, binder) in function.type_binders.iter().enumerate() {
            assert_eq!(parameters.ordinal(&binder.name), Some(ordinal));
            assert_eq!(
                parameters.identity(&binder.name),
                expected_parameters.identity(&binder.name)
            );
        }
    }
}

fn assert_numeric_subset_caller_context(function: &veln_ast::Function, bindings: &PrivateBindings) {
    let expected = function_key(function);
    with_query(
        "1",
        capture_private_bindings([], bindings),
        |expr, context| {
            assert_eq!(context.bindings.caller(), expected.as_ref());
            let subset = referenced_private_bindings(expr, context.bindings);
            assert_eq!(subset.caller(), expected.as_ref());
            if let Some(parameters) = bindings.caller_type_parameters() {
                assert!(std::rc::Rc::ptr_eq(
                    &parameters,
                    &subset.caller_type_parameters().unwrap()
                ));
            }
        },
    );
}

#[test]
fn synthetic_numeric_caller_changes_invalidate_shape_inputs() {
    let source = veln_source::SourceFile::new("main.veln", "fn fixture<T>(x: T) -> T\n x\nend\n");
    let module = veln_ast::lower_surface_ast(&veln_syntax::parse(&source).tree);
    // Synthetic handler callers have identity but no ordinary binder scope.
    let mut synthetic = PrivateBindings::for_function(&module.functions[0]);
    let owner = (
        Some("test/pkg".into()),
        Some("test/pkg::scope".into()),
        "synthetic".into(),
    );
    synthetic.set_monomorphic_caller(owner.clone());
    let subset = capture_private_bindings([], &synthetic);
    assert_eq!(subset.caller(), Some(&owner));
    assert!(subset.caller_type_parameters().is_none());
    assert!(PrivateBindings::without_builtin(vec![]).caller().is_none());
    with_query("1", synthetic, |expr, context| {
        let before = NumericInputs::read(expr, context);
        let stamp = context.bindings.numeric_input_stamp();
        context
            .bindings
            .set_monomorphic_caller((owner.0.clone(), owner.1.clone(), "other".into()));
        assert!(stamp != context.bindings.numeric_input_stamp());
        assert!(before != NumericInputs::read(expr, context));
    });
}
