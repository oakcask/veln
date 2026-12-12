use super::*;
use veln_ast::{SurfaceModule, lower_surface_ast};
use veln_source::SourceFile;

fn fixture(call: &str) -> (SurfaceModule, TypeEnvironment) {
    let parsed = veln_syntax::parse(&SourceFile::new(
        "main.veln",
        format!(
            "fn identity<T>(value: T) -> T\n value\nend\nfn caller<R>(value: R) -> ()\n let alias = identity\n {call}\nend\n"
        ),
    ));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let environment = TypeEnvironment::from_module(&module);
    (module, environment)
}

fn callee(caller: &Function) -> &Expr {
    let veln_ast::BodyLineKind::Expr { expr } = &caller.body.last().unwrap().kind else {
        panic!("expected expression")
    };
    let ExprKind::Call { callee, .. } = &expr.kind else {
        panic!("expected call")
    };
    callee
}

// Vary supplied signatures independently from the environment snapshot.
fn indexed_signature(environment: &TypeEnvironment, case: &str) -> FunctionSignature {
    let mut signature = environment.function("identity").unwrap().clone();
    signature.target_name = "fresh_identity".to_string();
    match case {
        "no_binders" => signature.type_parameters.clear(),
        "variadic" => signature.variadic = Some(Type::int()),
        "unknown_parameter" => signature.params = vec![Type::Unknown].into(),
        "unknown_result" => signature.return_type = Type::Unknown,
        _ => {}
    }
    signature
}

fn assert_complete_instance(
    case: &str,
    caller: &Function,
    query: (GroundArguments, GroundType),
    indexed: &ExplicitCallType,
) {
    let context = TypeParameterIdentityContext::for_function(caller);
    let expected = if case == "caller_owned" {
        Type::resolved_named("R", context.identity("R").unwrap(), vec![])
    } else {
        Type::int()
    };
    let (params, result) = query;
    assert_eq!(params.as_types(), std::slice::from_ref(&expected), "{case}");
    assert_eq!(result, expected, "{case}");
    assert_eq!(indexed.params.as_types(), params.as_types(), "{case}");
    assert_eq!(indexed.result, result, "{case}");
    assert_eq!(indexed.target_name, "fresh_identity");
    assert!(indexed.call_bound_row.is_none());
}

#[test]
fn explicit_index_and_silent_query_admit_only_complete_fixed_arity_instances() {
    for (case, call, accepted) in [
        ("complete", "identity<Int>(1)", true),
        ("caller_owned", "identity<R>(value)", true),
        ("wrong_count", "identity<Int, String>(1)", false),
        ("unresolved_argument", "identity<Missing>(1)", false),
        ("no_binders", "identity<Int>(1)", false),
        ("variadic", "identity<Int>(1)", false),
        ("unknown_parameter", "identity<Int>(1)", false),
        ("unknown_result", "identity<Int>(1)", false),
    ] {
        let (module, environment) = fixture(call);
        let caller = &module.functions[1];
        let callee = callee(caller);
        let signature = indexed_signature(&environment, case);
        let query = instance_types(&signature, callee, caller, &environment);
        let index = ExplicitCallTypes::from_signatures(&module, &[signature], &environment);
        let indexed = index.get(callee, None, None);
        assert_eq!(query.is_some(), accepted, "{case}: silent query");
        assert_eq!(indexed.is_some(), accepted, "{case}: index");
        if accepted {
            assert_complete_instance(case, caller, query.unwrap(), indexed.unwrap());
        }
    }
}

#[test]
fn explicit_local_scheme_arguments_survive_missing_direct_declaration_instances() {
    for (call, accepted) in [
        ("alias<Int>(1)", true),
        ("alias<Int, String>(1)", false),
        ("alias<Missing>(1)", false),
    ] {
        let (module, environment) = fixture(call);
        let caller = &module.functions[1];
        let callee = callee(caller);
        let signature = environment.function("identity").unwrap();
        let index = ExplicitCallTypes::new(&module, std::slice::from_ref(signature), &environment);
        assert!(index.get(callee, None, None).is_none());
        let instance = index.scheme_instance(callee, signature, None, None, None);
        assert_eq!(instance.is_some(), accepted, "{call}");
        if let Some(instance) = instance {
            assert_eq!(instance.params.as_types(), &[Type::int()]);
            assert_eq!(instance.result, Type::int());
            assert_eq!(instance.target_name, signature.target_name);
            assert!(instance.call_bound_row.is_none());
        }
    }
}

fn recursive_fixture(accepted: bool) -> (SurfaceModule, TypeEnvironment) {
    let parsed = veln_syntax::parse(&SourceFile::new(
        "main.veln",
        format!(
            "fn recursive<T>(value: T) -> T\n recursive<{}>({})\nend\n",
            if accepted { "T" } else { "Int" },
            if accepted { "value" } else { "1" }
        ),
    ));
    assert!(parsed.diagnostics.is_empty());
    let module = lower_surface_ast(&parsed.tree);
    let environment = TypeEnvironment::from_module(&module);
    (module, environment)
}

fn recursive_argument(signature: &FunctionSignature, accepted: bool) -> Type {
    if accepted {
        Type::resolved_named("T", signature.type_parameters[0].identity.clone(), vec![])
    } else {
        Type::int()
    }
}

#[test]
fn recursive_rejection_preserves_explicit_query_shapes() {
    for accepted in [false, true] {
        let (module, environment) = recursive_fixture(accepted);
        let signature = environment.function("recursive").unwrap();
        let index = ExplicitCallTypes::new(&module, std::slice::from_ref(signature), &environment);
        let instance = index.get(callee(&module.functions[0]), None, None).unwrap();
        let argument = recursive_argument(signature, accepted);
        assert_eq!(instance.recursive_instance_accepted, accepted);
        assert_eq!(instance.params.as_types(), std::slice::from_ref(&argument));
        assert_eq!(instance.result, argument);
    }
}

#[test]
fn recursive_rejection_does_not_certify_function_value_selection() {
    for accepted in [false, true] {
        let (module, environment) = recursive_fixture(accepted);
        let signature = environment.function("recursive").unwrap();
        let index = ExplicitCallTypes::new(&module, std::slice::from_ref(signature), &environment);
        let argument = recursive_argument(signature, accepted);
        let expected = Type::Function {
            params: vec![argument.clone()].into(),
            variadic: None,
            return_type: Box::new(argument),
            effects: vec![],
        };
        let key = (None, None, "recursive".to_owned());
        let evidence =
            function_value_evidence(signature, Some(&expected), &environment.adts, |arguments| {
                index.recursive_arguments_accepted(Some(&key), signature, arguments)
            })
            .unwrap();
        assert_eq!(evidence.ty, expected);
        assert_eq!(evidence.selected, accepted);
    }
}

#[test]
fn recursive_rejection_preserves_inference_shape_without_admitting_completion() {
    for accepted in [false, true] {
        let (module, environment) = recursive_fixture(accepted);
        let signature = environment.function("recursive").unwrap();
        let index = ExplicitCallTypes::new(&module, std::slice::from_ref(signature), &environment);
        let instance = index.get(callee(&module.functions[0]), None, None).unwrap();
        let mut progress = infer_instance(signature, None, &environment.adts, true, |_, _, _| {
            Some(instance.params[0].clone())
        })
        .unwrap();
        let key = (None, None, "recursive".to_owned());
        index.restrict_recursive_progress(Some(&key), signature, &mut progress);
        assert_eq!(progress.is_complete(), accepted);
        assert_ne!(
            progress.admission,
            InstanceAdmission::ArgumentsAcceptedResultPending
        );
        assert_eq!(
            progress.instance.params.as_slice(),
            instance.params.as_types()
        );
        assert_eq!(progress.instance.result, instance.result);
    }
}

#[test]
fn explicit_recovery_context_is_not_annotation_acceptance() {
    for (argument, recoverable) in [
        ("Int", true),
        ("Missing", true),
        ("Vec<Int, String>", false),
        ("Absent<Int>::Yes", false),
    ] {
        let (module, environment) = fixture(&format!("identity<{argument}>(1)"));
        let caller = &module.functions[1];
        let callee = callee(caller);
        let signature = environment.function("identity").unwrap();
        let index = ExplicitCallTypes::new(&module, std::slice::from_ref(signature), &environment);
        assert_eq!(
            index.has_recoverable_arguments(callee, None, None),
            recoverable,
            "{argument}: {callee:#?}"
        );
        assert_eq!(
            index.get(callee, None, None).is_some(),
            argument == "Int",
            "{argument}: {callee:#?}"
        );
    }
}

#[test]
fn explicit_recovery_retains_only_individually_known_written_types() {
    let (module, environment) = fixture("identity<Missing>(1)");
    let caller = &module.functions[1];
    let signature = environment.function("identity").unwrap();
    let index = ExplicitCallTypes::new(&module, std::slice::from_ref(signature), &environment);
    assert_eq!(
        index.recovery_arguments(callee(caller), signature, None, None, None),
        Some([Type::Unknown].as_slice())
    );
}

#[test]
fn explicit_query_publication_rejects_every_recovery_position() {
    for recovery in [Type::Unknown, Type::InferenceSlot(4), Type::RecoverySlot(9)] {
        for ty in [
            recovery.clone(),
            Type::option(recovery.clone()),
            Type::Record(vec![("field".into(), recovery.clone())]),
            Type::function(vec![Type::int()], recovery.clone(), vec![]),
            Type::VariantRefinement {
                name: "State".into(),
                identity: "State".into(),
                args: vec![Type::int()].into(),
                variants: vec!["Ready".into()].into(),
                unresolved_alternatives: vec![("Other".into(), vec![recovery], "Done".into())],
            },
        ] {
            for in_result in [false, true] {
                let shape = ExplicitCallShape {
                    target_name: "identity".into(),
                    params: vec![if in_result { Type::int() } else { ty.clone() }].into(),
                    result: if in_result { ty.clone() } else { Type::int() },
                    call_bound_row: Some("row".into()),
                    recursive_instance_accepted: false,
                };
                assert!(ExplicitCallType::try_from(shape).is_err(), "{ty:?}");
            }
        }
    }
}

#[test]
fn explicit_query_publication_keeps_ground_shape_separate_from_admission() {
    let argument = Type::function(vec![Type::int()], Type::string(), vec!["...R".into()]);
    let instance = ExplicitCallType::try_from(ExplicitCallShape {
        target_name: "identity".into(),
        params: vec![argument.clone()].into(),
        result: Type::string(),
        call_bound_row: Some("R".into()),
        recursive_instance_accepted: false,
    })
    .unwrap_or_else(|ty| panic!("unexpected recovery: {ty:?}"));
    assert_eq!(instance.params.as_types(), &[argument]);
    assert_eq!(instance.result.as_type(), &Type::string());
    assert_eq!(instance.call_bound_row.as_deref(), Some("R"));
    assert!(!instance.recursive_instance_accepted);
}
