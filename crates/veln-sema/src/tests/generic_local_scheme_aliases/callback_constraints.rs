use super::*;

// Different binder names make accidental use of identity's U as invoke's T
// visible, even though binder identity, rather than spelling, is decisive.
pub(super) const CALLBACK_IDENTITY: &str = "fn identity<U>(value: U) -> U\n value\nend\n";
pub(super) const CALLBACK_SHAPES: [(&str, &str); 3] = [
    ("fn(T) -> T", "id"),
    ("Vec<fn(T) -> T>", "[id]"),
    ("{callback: fn(T) -> T}", "{callback: id}"),
];

fn callback_source(parameter: &str, body: &str) -> String {
    format!(
        "{CALLBACK_IDENTITY}fn invoke<T>(f: {parameter}) -> Vec<T>\n []\nend\nfn caller() -> ()\n let id = identity\n let call = invoke\n{body} ()\nend\n"
    )
}

#[test]
fn generic_local_scheme_aliases_reject_callbacks_without_independent_constraints() {
    for (parameter, argument) in CALLBACK_SHAPES {
        for direct in [false, true] {
            let callee = if direct { "invoke" } else { "call" };
            let argument = if direct {
                argument.replace("id", "identity")
            } else {
                argument.to_string()
            };
            for later in ["", " let fixed: Vec<Int> = x\n"] {
                let (module, diagnostics) = analyze(&callback_source(
                    parameter,
                    &format!(" let x = {callee}({argument})\n{later}"),
                ));
                assert_eq!(
                    diagnostics.len(),
                    1,
                    "{parameter}, {direct}, {later}: {diagnostics:#?}"
                );
                assert_eq!(
                    diagnostics[0].id, "type.generic_ambiguity",
                    "{diagnostics:#?}"
                );
                let checked = facts(&module, "caller");
                assert!(checked.generic.is_empty());
                assert!(checked.generic_values.is_empty());
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_rejected_callbacks_do_not_poison_later_instances_or_locals() {
    for (parameter, argument) in CALLBACK_SHAPES {
        let (module, diagnostics) = analyze(&callback_source(
            parameter,
            &format!(
                " let xs = []\n let bad = call({argument})\n let ints: Vec<Int> = call({argument})\n let texts: Vec<String> = call({argument})\n let n = id(42)\n let s = id(\"ok\")\n let fixed: Vec<String> = xs\n"
            ),
        ));
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.generic_ambiguity");
        let checked = facts(&module, "caller");
        assert_eq!(checked.generic.len(), 4);
        for ty in [Type::int(), Type::string()] {
            assert_eq!(
                checked
                    .generic
                    .values()
                    .filter(|i| i.target_name == "invoke" && i.result == Type::vec(ty.clone()))
                    .count(),
                1
            );
            assert_eq!(
                checked
                    .generic
                    .values()
                    .filter(|i| i.target_name == "identity"
                        && i.params == vec![ty.clone()]
                        && i.result == ty)
                    .count(),
                1
            );
        }
        assert_eq!(checked.generic_values.len(), 2);
        for instance in checked.generic_values.values() {
            assert_eq!(instance.target_name, "identity");
            assert!(
                ["fn(Int) -> Int", "fn(String) -> String"].contains(&instance.ty.render().as_str())
            );
        }
    }
}

#[test]
fn generic_local_scheme_aliases_select_callbacks_from_independent_contexts() {
    for (parameter, argument) in CALLBACK_SHAPES {
        for direct in [false, true] {
            let setup = if direct {
                ""
            } else {
                " let id = identity\n let call = invoke\n"
            };
            let callee = if direct { "invoke" } else { "call" };
            let argument = if direct {
                argument.replace("id", "identity")
            } else {
                argument.to_string()
            };
            // No enclosing result context: the initializer or sibling alone
            // must determine T. Exercise both sibling checking orders.
            for (params, args, annotation) in [
                (format!("f: {parameter}"), argument.clone(), ": Vec<Int>"),
                (
                    format!("f: {parameter}, value: T"),
                    format!("{argument}, 42"),
                    "",
                ),
                (
                    format!("value: T, f: {parameter}"),
                    format!("42, {argument}"),
                    "",
                ),
            ] {
                let (module, diagnostics) = analyze(&format!(
                    "{CALLBACK_IDENTITY}fn invoke<T>({params}) -> Vec<T>\n []\nend\nfn caller() -> ()\n{setup} let x{annotation} = {callee}({args})\n ()\nend\n"
                ));
                assert!(diagnostics.is_empty(), "{params}, {args}: {diagnostics:#?}");
                let checked = facts(&module, "caller");
                assert_eq!(checked.generic.len(), 1);
                let call = checked.generic.values().next().unwrap();
                assert_eq!(call.target_name, "invoke");
                assert_eq!(call.result, Type::vec(Type::int()));
                assert_eq!(checked.generic_values.len(), 1);
                let callback = checked.generic_values.values().next().unwrap();
                assert_eq!(callback.target_name, "identity");
                assert_eq!(callback.ty.render(), "fn(Int) -> Int");
                let lowered = lower_checked_surface_module(&module);
                assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_keep_enclosing_rigid_and_monomorphic_callbacks() {
    for (parameter, argument) in CALLBACK_SHAPES {
        for (binders, value_type, setup) in [
            ("<V>", "V", " let id = identity\n"),
            (
                "",
                "Int",
                " let selected: fn(Int) -> Int = identity\n let id = selected\n",
            ),
        ] {
            let (module, diagnostics) = analyze(&format!(
                "{CALLBACK_IDENTITY}fn invoke<T>(f: {parameter}, value: T) -> Vec<T>\n []\nend\nfn caller{binders}(value: {value_type}) -> ()\n{setup} let call = invoke\n let x = call({argument}, value)\n ()\nend\n"
            ));
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            let checked = facts(&module, "caller");
            assert_eq!(checked.generic.len(), 1);
            let instance = checked.generic.values().next().unwrap();
            assert_eq!(instance.target_name, "invoke");
            let env = TypeEnvironment::from_module(&module);
            let enclosing = &env.function("caller").unwrap().params[0];
            assert_eq!(instance.result, Type::vec(enclosing.clone()));
            let callback = checked.generic_values.values().next().unwrap();
            assert_eq!(callback.target_name, "identity");
            let expected = if binders.is_empty() {
                Type::int()
            } else {
                enclosing.clone()
            };
            assert_eq!(
                callback.ty,
                Type::Function {
                    params: vec![expected.clone()].into(),
                    variadic: None,
                    return_type: Box::new(expected),
                    effects: vec![]
                }
            );
            let lowered = lower_checked_surface_module(&module);
            assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        }
    }
}

#[test]
fn generic_local_scheme_aliases_probes_keep_fixed_shape_and_independent_record_fields() {
    for (parameter, argument, identity) in [
        (
            "{callback: fn(T) -> T, value: T}",
            "{callback: id, value: 42}",
            CALLBACK_IDENTITY,
        ),
        (
            "fn(T, V) -> T, value: T",
            "id, 42",
            "fn identity<U>(value: U, fixed: Int) -> U\n value\nend\n",
        ),
    ] {
        let binders = if parameter.contains('V') { "T, V" } else { "T" };
        let (module, diagnostics) = analyze(&format!(
            "{identity}fn invoke<{binders}>(f: {parameter}) -> Vec<T>\n []\nend\nfn caller() -> ()\n let id = identity\n let call = invoke\n let x = call({argument})\n ()\nend\n"
        ));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let checked = facts(&module, "caller");
        assert_eq!(checked.generic.len(), 1);
        let call = checked.generic.values().next().unwrap();
        assert_eq!(call.target_name, "invoke");
        assert_eq!(call.result, Type::vec(Type::int()));
        assert_eq!(checked.generic_values.len(), 1);
        assert!(
            !checked
                .generic_values
                .values()
                .next()
                .unwrap()
                .ty
                .contains_unknown()
        );
    }
}

#[test]
fn generic_local_scheme_aliases_ambiguous_callbacks_do_not_complete_sibling_locals() {
    for (parameter, argument) in CALLBACK_SHAPES {
        let source = callback_source(
            parameter,
            &format!(
                " let xs = []\n let bad = with_values({argument}, xs)\n let fixed: Vec<String> = xs\n let ints: Vec<Int> = call({argument})\n"
            ),
        );
        let (module, diagnostics) = analyze(&format!(
            "{source}fn with_values<T>(f: {parameter}, values: Vec<T>) -> Vec<T>\n values\nend\n"
        ));
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.generic_ambiguity");
        let checked = facts(&module, "caller");
        assert_eq!(checked.generic.len(), 1);
        let call = checked.generic.values().next().unwrap();
        assert_eq!(call.target_name, "invoke");
        assert_eq!(call.result, Type::vec(Type::int()));
        assert_eq!(checked.generic_values.len(), 1);
    }
}

#[test]
fn generic_local_scheme_aliases_infer_from_monomorphic_callbacks_alone() {
    for (parameter, argument) in CALLBACK_SHAPES {
        let source = callback_source(parameter, &format!(" let x = call({argument})\n")).replace(
            "let id = identity",
            "let selected: fn(Int) -> Int = identity\n let id = selected",
        );
        let (module, diagnostics) = analyze(&source);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let checked = facts(&module, "caller");
        assert_eq!(checked.generic.len(), 1);
        let call = checked.generic.values().next().unwrap();
        assert_eq!(call.target_name, "invoke");
        assert_eq!(call.result, Type::vec(Type::int()));
        // Only the annotated initializer selects a scheme; the callback alias
        // supplies an already fixed monotype rather than selecting it again.
        assert_eq!(checked.generic_values.len(), 1);
        let callback = checked.generic_values.values().next().unwrap();
        assert_eq!(callback.target_name, "identity");
        assert_eq!(callback.ty.render(), "fn(Int) -> Int");
    }
}
