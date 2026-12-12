use super::*;

#[test]
fn nested_delimiters_keep_public_instance_owner_payload_and_callback_effects() {
    for (payload, value, expected) in [
        (
            "fn(Int, Int) -> Int",
            "plus",
            Type::Function {
                params: vec![Type::int(), Type::int()].into(),
                variadic: None,
                return_type: Box::new(Type::int()),
                effects: vec![],
            },
        ),
        (
            "{a: Int, b: Int}",
            "{a: 12, b: 34}",
            Type::Record(vec![("a".into(), Type::int()), ("b".into(), Type::int())]),
        ),
    ] {
        let module = nested_argument_module(payload, value);
        let diagnostics = analyze_surface_module(&module);
        assert!(diagnostics.is_empty(), "{payload}\n{diagnostics:#?}");
        let checked = facts(&module, "caller");
        assert_eq!(checked.generic.len(), 1, "{payload}");
        let instance = checked.generic.values().next().unwrap();
        assert_nested_instance(instance, expected);
        let lowered = lower_checked_surface_module(&module);
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        assert_eq!(
            lowered.core.unwrap().readiness,
            veln_core::CoreReadiness::Complete
        );
        assert!(lowered.ir.is_some());
    }
}

fn nested_argument_module(payload: &str, value: &str) -> SurfaceModule {
    let mut module = package_owned_module(
        &format!(
            "use facade as dep from \"dependency/pkg\"\n\
             fn plus(a: Int, b: Int) -> Int\n a + b\nend\n\
             fn keep(x: dep::Item<{payload}>) -> dep::Item<{payload}> effects [stdio]\n x\nend\n\
             fn caller() -> () effects [stdio]\n\
             let value = dep::exported<dep::Item<{payload}>, dep::Item<{payload}>>(keep, dep::Item({value}))\n ()\nend\n"
        ),
        "consumer/pkg",
        "app",
    );
    extend_surface_module(
        &mut module,
        package_owned_module(
            "use api\npub fn exported = api::chained\npub type Item = api::Item\n",
            "dependency/pkg",
            "facade",
        ),
    );
    extend_surface_module(
        &mut module,
        package_owned_module(
            &format!("{APPLY}pub type Item<T>\n pub Item(value: T)\nend\n"),
            "dependency/pkg",
            "api",
        ),
    );
    module
}

fn assert_nested_instance(instance: &crate::semantic_model::GenericCallInstance, expected: Type) {
    assert_eq!(instance.target_name, "dependency/pkg::api::apply");
    let Type::Named { identity, args, .. } = instance.result.as_type() else {
        panic!("expected Item")
    };
    assert!(
        identity.contains("dependency/pkg") && identity.ends_with("::api::Item"),
        "{identity}"
    );
    assert_eq!(args.as_slice(), &[expected]);
    assert_eq!(&instance.params[1], instance.result.as_type());
    let Type::Function {
        params,
        return_type,
        effects,
        ..
    } = &instance.params[0]
    else {
        panic!("expected callback")
    };
    assert_eq!(
        params.as_slice(),
        std::slice::from_ref(instance.result.as_type())
    );
    assert_eq!(return_type.as_ref(), instance.result.as_type());
    assert_eq!(effects, &["stdio".to_owned()]);
}
