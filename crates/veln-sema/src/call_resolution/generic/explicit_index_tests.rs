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
        // The pre-inference index must use its supplied signature, not replace
        // it with the environment's independently resolved declaration snapshot.
        let mut signature = environment.function("identity").unwrap().clone();
        signature.target_name = "fresh_identity".to_string();
        match case {
            "no_binders" => signature.type_parameters.clear(),
            "variadic" => signature.variadic = Some(Type::int()),
            "unknown_parameter" => signature.params = vec![Type::Unknown].into(),
            "unknown_result" => signature.return_type = Type::Unknown,
            _ => {}
        }
        let query = instance_types(&signature, callee, caller, &environment);
        let index = ExplicitCallTypes::from_signatures(&module, &[signature], &environment);
        let indexed = index.get(callee, None, None);
        assert_eq!(query.is_some(), accepted, "{case}: silent query");
        assert_eq!(indexed.is_some(), accepted, "{case}: index");
        if accepted {
            let context = TypeParameterIdentityContext::for_function(caller);
            let expected = if case == "caller_owned" {
                Type::resolved_named("R", context.identity("R").unwrap(), vec![])
            } else {
                Type::int()
            };
            let (params, result) = query.unwrap();
            let indexed = indexed.unwrap();
            assert_eq!(params.as_slice(), std::slice::from_ref(&expected), "{case}");
            assert_eq!(result, expected, "{case}");
            assert_eq!(indexed.params, params, "{case}");
            assert_eq!(indexed.result, result, "{case}");
            assert_eq!(indexed.target_name, "fresh_identity");
            assert!(indexed.call_bound_row.is_none());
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
        let instance = index.scheme_instance(callee, signature, None, None);
        assert_eq!(instance.is_some(), accepted, "{call}");
        if let Some(instance) = instance {
            assert_eq!(instance.params.as_slice(), &[Type::int()]);
            assert_eq!(instance.result, Type::int());
            assert_eq!(instance.target_name, signature.target_name);
            assert!(instance.call_bound_row.is_none());
        }
    }
}
