use super::*;

// Exercise the same parsed expression across real binding transactions. The
// public body checker normally visits each source node once; private argument
// inference revisits it, so this transition needs its own query-level evidence.
#[test]
fn read_only_capture_evidence_tracks_completion_commit_and_rollback() {
    let pending = Type::vec(Type::Unknown);
    let mut bindings = PrivateBindings::without_builtin(vec![
        Binding::new("pending".into(), pending.clone()),
        Binding::new("alias".into(), pending.clone()),
    ]);
    bindings.link_monotype_alias(1, Some(0));
    with_query("begin\n pending\n end", bindings, |expr, context| {
        assert_eq!(context.infer(expr, None), pending);
        for ty in [Type::int(), Type::int(), Type::string()] {
            let expected = Type::vec(ty);
            context.bindings.begin_inference_transaction();
            assert_eq!(context.infer(expr, Some(&expected)), expected);
            // A retained result must never replace the completing writeback,
            // including on the second Int query after the first was rolled back.
            for binding in context.bindings.iter() {
                assert_eq!(binding.ty, expected);
            }
            if expected == Type::vec(Type::string()) {
                context.bindings.commit_inference_transaction();
            } else {
                context.bindings.rollback_inference_transaction();
                assert_eq!(context.infer(expr, None), pending);
                assert!(context.bindings.iter().all(|binding| binding.ty == pending));
            }
        }
        // The earlier read-only Unknown result is stale after commit.
        assert_eq!(context.infer(expr, None), Type::vec(Type::string()));
    });
}

#[test]
fn read_only_shape_evidence_keeps_its_expected_context() {
    with_query(
        "begin\n []\n end",
        PrivateBindings::without_builtin(vec![]),
        |expr, context| {
            for ty in [Type::int(), Type::string()] {
                let expected = Type::vec(ty);
                let outcome = context.infer_outcome(expr, Some(&expected));
                assert!(outcome.accepted && outcome.may_contribute);
                assert_eq!(outcome.ty, expected);
            }
            assert_eq!(context.infer(expr, None), Type::vec(Type::Unknown));
        },
    );
}

#[test]
fn read_only_shape_evidence_keeps_its_defer_context() {
    let bindings = PrivateBindings::without_builtin(vec![Binding::new(
        "result".into(),
        Type::result(Type::int(), Type::string()),
    )]);
    with_query(
        "begin\n let value = result?\n ()\n end",
        bindings,
        |expr, context| {
            for in_defer in [false, true, false] {
                context.in_defer = in_defer;
                context.accepted = true;
                let outcome = context.infer_outcome(expr, None);
                assert_eq!(outcome.ty, Type::unit());
                assert_eq!(outcome.accepted, !in_defer);
            }
        },
    );
}

fn with_query(
    text: &str,
    mut bindings: PrivateBindings,
    check: impl FnOnce(&Expr, &mut PrivateSignatureInferContext<'_, '_>),
) {
    let source =
        veln_source::SourceFile::new("main.veln", format!("fn fixture() -> ()\n {text}\nend\n"));
    let parsed = veln_syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty());
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let env = crate::types::TypeEnvironment::from_module(&module);
    let BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
        panic!()
    };
    let mut failures = 0;
    let returns = BTreeMap::new();
    let mut context = PrivateSignatureInferContext {
        current_module: None,
        current_package: None,
        uses: &[],
        type_parameters: None,
        bindings: &mut bindings,
        signatures_by_path: None,
        returns_by_path: &returns,
        adts: &env.adts,
        failures: &mut failures,
        expected_is_admitted: false,
        retry_generic_arguments: false,
        independent_shapes: Some(Default::default()),
        numeric_shape_only: false,
        in_http2_join_arguments: false,
        checked_http2_argument_calls: None,
        numeric_shapes: Default::default(),
        divisor_refusals: Default::default(),
        effect_declarations: None,
        accepted: true,
        in_defer: false,
    };
    check(expr, &mut context);
    assert_eq!(failures, 0);
}

#[test]
fn capture_subset_remaps_defer_boundaries_in_lexical_not_name_order() {
    let mut bindings =
        PrivateBindings::without_builtin(vec![Binding::new("z".into(), Type::int())]);
    bindings.begin_defer_capture();
    bindings.push(Binding::new("a".into(), Type::int()));
    with_query(
        "begin\n let from_outer = z\n let from_cleanup = a\n ()\n end",
        bindings,
        |expr, context| {
            let mut subset = referenced_private_bindings(expr, context.bindings);
            assert_eq!(
                subset.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(),
                ["z", "a"]
            );
            assert_eq!(subset.defer_capture_boundary(), Some(1));
            let mut failures = 0;
            let outcome = infer_private_signature_expr_type_with_failures(
                expr,
                None,
                None,
                None,
                &[],
                &mut subset,
                None,
                context.returns_by_path,
                context.adts,
                &mut failures,
            );
            assert!(outcome.accepted);
            // The subset shares capture facts with the original declarations, but
            // reads of cleanup's own locals are not registration-point captures.
            assert!(context.bindings.is_defer_captured(0));
            assert!(!context.bindings.is_defer_captured(1));
            assert!(context.bindings.can_bind_let_name("z"));
            assert!(!context.bindings.can_bind_let_name("a"));
            context.bindings.truncate(1);
            context.bindings.end_defer_capture();
            context.bindings.push(Binding::new("a".into(), Type::int()));
            assert!(!context.bindings.is_defer_captured(1));
        },
    );
}

#[test]
fn capture_writes_are_not_replaced_by_cached_shape_evidence() {
    let bindings = PrivateBindings::without_builtin(vec![Binding::new("x".into(), Type::int())]);
    with_query(
        "begin\n defer\n let copied = x\n ()\n end\n ()\n end",
        bindings,
        |expr, context| {
            assert!(context.infer_outcome(expr, None).accepted);
            assert!(context.bindings.is_defer_captured(0));
            // A query which changed capture state cannot be retained as read-only.
            assert!(
                !context
                    .independent_shapes
                    .as_ref()
                    .unwrap()
                    .contains_key(&expr.node_id)
            );
            assert!(context.infer_outcome(expr, None).accepted);
            assert!(
                context
                    .independent_shapes
                    .as_ref()
                    .unwrap()
                    .contains_key(&expr.node_id)
            );
            // Recreate an uncaptured declaration in the same slot, as a scoped
            // retry can do. The cached outcome cannot skip the new capture write.
            context.bindings.truncate(0);
            context.bindings.push(Binding::new("x".into(), Type::int()));
            assert!(!context.bindings.is_defer_captured(0));
            assert!(context.infer_outcome(expr, None).accepted);
            assert!(context.bindings.is_defer_captured(0));
        },
    );
}

#[test]
fn cached_shape_inputs_include_the_active_defer_capture_boundary() {
    let bindings = PrivateBindings::without_builtin(vec![Binding::new("x".into(), Type::int())]);
    with_query(
        "begin\n let copied = x\n ()\n end",
        bindings,
        |expr, context| {
            assert!(context.infer_outcome(expr, None).accepted);
            assert!(!context.bindings.is_defer_captured(0));
            context.bindings.begin_defer_capture();
            assert!(context.infer_outcome(expr, None).accepted);
            assert!(context.bindings.is_defer_captured(0));
            context.bindings.end_defer_capture();
        },
    );
}

#[test]
fn capture_survives_type_rollback_and_retry_without_completing_the_old_type() {
    let pending = Type::vec(Type::Unknown);
    let bindings =
        PrivateBindings::without_builtin(vec![Binding::new("xs".into(), pending.clone())]);
    with_query(
        "begin\n defer\n let copied: Vec<Int> = xs\n ()\n end\n ()\n end",
        bindings,
        |expr, context| {
            for _ in 0..2 {
                context.bindings.begin_inference_transaction();
                assert!(context.infer_outcome(expr, None).accepted);
                assert_eq!(context.bindings[0].ty, Type::vec(Type::int()));
                context.bindings.rollback_inference_transaction();
                assert_eq!(context.bindings[0].ty, pending);
                assert!(context.bindings.is_defer_captured(0));
            }
            context.bindings.begin_inference_transaction();
            assert!(context.infer_outcome(expr, None).accepted);
            context.bindings.commit_inference_transaction();
            assert_eq!(context.bindings[0].ty, Type::vec(Type::int()));
            assert!(context.bindings.can_bind_let_name("xs"));
            context
                .bindings
                .push(Binding::new("xs".into(), Type::string()));
            assert!(!context.bindings.can_bind_let_name("xs"));
            context.bindings.truncate(1);
            assert!(context.bindings.can_bind_let_name("xs"));
        },
    );
}

#[test]
fn rejected_shape_retry_does_not_retroactively_admit_a_duplicate_before_capture() {
    let bindings = PrivateBindings::without_builtin(vec![Binding::new("x".into(), Type::int())]);
    with_query(
        "begin\n defer\n let Some(x) = Some(2)\n let copied = x\n ()\n end\n 0\n end",
        bindings,
        |expr, context| {
            for _ in 0..3 {
                context.accepted = true;
                assert!(!context.infer_outcome(expr, None).accepted);
                assert!(context.bindings.is_defer_captured(0));
            }
        },
    );
}

#[test]
fn cached_shape_inputs_distinguish_earlier_and_later_capture_positions() {
    let bindings = PrivateBindings::without_builtin(vec![Binding::new("x".into(), Type::int())]);
    with_query(
        "begin\n defer\n let earlier = x\n ()\n end\n begin\n let Some(x) = Some(2)\n x\n end\n x\n end",
        bindings,
        |expr, context| {
            let ExprKind::Begin { body, .. } = &expr.kind else {
                panic!()
            };
            let BodyLineKind::Defer { body: cleanup, .. } = &body[0].kind else {
                panic!()
            };
            let BodyLineKind::Let { expr: early, .. } = &cleanup[0].kind else {
                panic!()
            };
            let BodyLineKind::Expr { expr: query } = &body[1].kind else {
                panic!()
            };
            let BodyLineKind::Expr { expr: late } = &body[2].kind else {
                panic!()
            };
            context.bindings.begin_defer_capture();
            context.bindings.record_defer_reference(late);
            context.bindings.end_defer_capture();
            assert!(!context.infer_outcome(query, None).accepted);
            assert!(
                context
                    .independent_shapes
                    .as_ref()
                    .unwrap()
                    .contains_key(&query.node_id)
            );
            // Both inputs are captured, but only the earlier reference permits this
            // replacement. Boolean capture cache inputs would retain the rejection.
            context.bindings.begin_defer_capture();
            context.bindings.record_defer_reference(early);
            context.bindings.end_defer_capture();
            context.accepted = true;
            assert!(context.infer_outcome(query, None).accepted);
        },
    );
}

#[test]
fn lexical_numeric_regions_recheck_replaced_binding_types_and_written_context() {
    with_query(
        "x + -y",
        PrivateBindings::without_builtin(vec![
            Binding::new("x".into(), Type::int()),
            Binding::new("y".into(), Type::float()),
        ]),
        |expr, context| {
            for (x, y, accepted, result) in [
                (Type::int(), Type::float(), false, Type::float()),
                (Type::int(), Type::int(), true, Type::int()),
                (Type::float(), Type::float(), true, Type::float()),
                (Type::float(), Type::int(), false, Type::float()),
            ] {
                context.bindings[0].ty = x;
                context.bindings[1].ty = y;
                let before = *context.failures;
                let outcome = context.infer_outcome(expr, None);
                assert_eq!(outcome.accepted, accepted);
                assert_eq!(outcome.ty, result);
                assert_eq!(*context.failures - before, usize::from(!accepted));
                *context.failures = before;
            }
            context.bindings[0].ty = Type::int();
            assert_eq!(context.infer(expr, Some(&Type::float())), Type::int());
            assert_eq!(context.bindings[0].ty, Type::int());
            assert_eq!(context.infer(expr, None), Type::int());
        },
    );
}

#[test]
fn lexical_numeric_regions_do_not_skip_defer_reference_writes() {
    with_query(
        "x + -x",
        PrivateBindings::without_builtin(vec![Binding::new("x".into(), Type::int())]),
        |expr, context| {
            assert_eq!(context.infer(expr, None), Type::int());
            assert!(!context.bindings.is_defer_captured(0));
            context.bindings.begin_defer_capture();
            assert_eq!(context.infer(expr, None), Type::int());
            assert!(context.bindings.is_defer_captured(0));
            context.bindings.end_defer_capture();
            // Replacing a declaration must not inherit an earlier capture.
            context.bindings.truncate(0);
            context
                .bindings
                .push(Binding::new("x".into(), Type::float()));
            context.bindings.begin_defer_capture();
            assert!(!context.bindings.is_defer_captured(0));
            assert_eq!(context.infer(expr, None), Type::float());
            assert!(context.bindings.is_defer_captured(0));
            context.bindings.end_defer_capture();
        },
    );
}

// Ordinary private argument queries have a second cache-preparation layer.
// Bound its reference walks too, not only disposable numeric query starts.
#[test]
fn capture_sensitive_numeric_prefixes_bound_private_query_preparation() {
    let mut previous: Option<[usize; 5]> = None;
    for terms in [16, 32, 64, 128] {
        let branch = "(if true\n x.value\n let x = {value: 1}\n x.value\n\
                      else\n x.value\n let x = {value: 1}\n x.value\nend)";
        let source = vec![branch; terms].join(" + ");
        let mut bindings = PrivateBindings::without_builtin(vec![Binding::new(
            "x".into(),
            Type::Record(vec![("value".into(), Type::int())]),
        )]);
        bindings.begin_defer_capture();
        with_query(&source, bindings, |expr, context| {
            crate::operator_rules::take_numeric_shape_work();
            crate::operator_rules::take_numeric_shape_work_details();
            let outcome = context.infer_outcome(expr, None);
            let total = crate::operator_rules::take_numeric_shape_work();
            let details = crate::operator_rules::take_numeric_shape_work_details();
            assert!(outcome.accepted && outcome.may_contribute, "{outcome:?}");
            assert_eq!(outcome.ty, Type::int());
            assert!(context.bindings.is_defer_captured(0));
            let work = [
                total,
                details.references,
                details.captures,
                details.facts,
                details.private_visits,
            ];
            eprintln!("ordered private terms={terms}: {work:?}");
            if let Some(previous) = previous {
                for category in 0..work.len() {
                    assert!(
                        work[category] <= previous[category] * 2 + 64,
                        "terms={terms}, category={category}: {previous:?}, {work:?}"
                    );
                }
            }
            previous = Some(work);
        });
    }
}

mod numeric_cache;
