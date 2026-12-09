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
        effect_declarations: None,
        accepted: true,
        in_defer: false,
    };
    check(expr, &mut context);
    assert_eq!(failures, 0);
}
