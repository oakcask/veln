use super::*;

#[test]
fn joint_schemes_rejected_omitted_calls_do_not_pollute_wrapper_effects() {
    for callee in ["noisy", "exported", "call"] {
        for initializer in [false, true] {
            for argument in ["42", "argument()", "begin\n absent\n argument()\n end"] {
                let setup = if callee == "call" {
                    " let call = exported\n"
                } else {
                    ""
                };
                let binding = if initializer { "let bad = " } else { "" };
                let source = format!(
                    "{FIXED_NOISY}fn argument() -> Int effects [fs]\n 42\nend\n\
                     fn rejected() -> ()\n{setup} {binding}{callee}({argument})\n ()\nend\n\
                     fn recovered() -> ()\n{setup} {binding}{callee}({argument})\n let good = {callee}<String>(42)\n ()\nend\n\
                     pub fn boundary() -> ()\n rejected()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert_omitted_call_diagnostics(&diagnostics, argument);
                assert_eq!(
                    diagnostics.len(),
                    2 + usize::from(argument != "42")
                        + if argument.contains("absent") { 2 } else { 0 },
                    "{callee}/{initializer}: {diagnostics:#?}"
                );
                for diagnostic in diagnostics
                    .iter()
                    .filter(|d| d.id == "type.explicit_type_arguments")
                {
                    let span = diagnostic.span.as_ref().unwrap();
                    let line = source.lines().nth(span.start.line - 1).unwrap();
                    assert_eq!(&line[span.start.column - 1..span.end.column - 1], callee);
                }
                assert_omitted_call_wrapper_effects(&module, argument);
                let rejected = facts(&module, "rejected");
                assert!(rejected.generic.is_empty());
                assert!(rejected.row_calls.is_empty());
                assert!(rejected.generic_values.is_empty());
                let recovered = facts(&module, "recovered");
                assert_eq!(recovered.generic.len(), 1);
                let instance = recovered.generic.values().next().unwrap();
                assert_eq!(instance.target_name, "noisy");
                assert_eq!(instance.params, [Type::int()]);
                assert_eq!(instance.result, Type::int());
            }
        }
    }
}

#[test]
fn joint_schemes_omitted_rejection_rolls_back_nested_local_completion() {
    for callee in ["noisy", "exported", "call"] {
        for binding in ["let bad = ", "let bad: Int = "] {
            let setup = if callee == "call" {
                " let call = exported\n"
            } else {
                ""
            };
            let (module, diagnostics) = analyze(&format!(
                "fn noisy<T, effect E>(xs: Vec<T>) -> Int effects [stdio]\n 42\nend\n\
                 pub fn exported = noisy\n\
                 fn identity<T>(x: T) -> T\n x\nend\n\
                 fn wrapper() -> ()\n{setup} let xs = []\n\
                  {binding}{callee}(begin\n let alias = xs\n identity<Vec<Int>>(alias)\n end)\n\
                  let good = {callee}<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                 pub fn boundary() -> ()\n wrapper()\nend\n"
            ));
            assert_eq!(diagnostics.len(), 2, "{callee}/{binding}: {diagnostics:#?}");
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.id == "type.explicit_type_arguments")
            );
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.id == "effect.missing_public" && d.message.contains("`stdio`"))
            );
            let checked = facts(&module, "wrapper");
            assert_eq!(checked.generic.len(), 1);
            let instance = checked.generic.values().next().unwrap();
            assert_eq!(instance.target_name, "noisy");
            assert_eq!(instance.params, [Type::vec(Type::string())]);
            assert_eq!(instance.result, Type::int());
            assert!(checked.row_calls.is_empty());
            assert!(checked.generic_values.is_empty());
        }
    }
}

fn assert_omitted_call_wrapper_effects(module: &SurfaceModule, argument: &str) {
    let expected = if argument == "42" { vec![] } else { vec!["fs"] };
    let env = TypeEnvironment::from_module(module);
    assert_eq!(env.function("rejected").unwrap().effects, expected);
    let mut recovered = env.function("recovered").unwrap().effects.clone();
    recovered.sort();
    assert_eq!(
        recovered,
        if argument == "42" {
            vec!["stdio"]
        } else {
            vec!["fs", "stdio"]
        }
    );
}

fn assert_omitted_call_diagnostics(diagnostics: &[Diagnostic], argument: &str) {
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "type.explicit_type_arguments")
            .count(),
        2,
        "{diagnostics:#?}"
    );
    assert_eq!(
        diagnostics
            .iter()
            .filter(|d| d.id == "name.unresolved")
            .count(),
        if argument.contains("absent") { 2 } else { 0 },
        "{diagnostics:#?}"
    );
    let missing = diagnostics
        .iter()
        .filter(|d| d.id == "effect.missing_public")
        .collect::<Vec<_>>();
    assert_eq!(
        missing.len(),
        usize::from(argument != "42"),
        "{diagnostics:#?}"
    );
    if let Some(missing) = missing.first() {
        assert!(missing.message.contains("`fs`"), "{diagnostics:#?}");
    }
}

#[test]
fn joint_public_aliases_reject_omitted_effects_through_all_source_resolution_routes() {
    for dependency in [false, true] {
        for callee in ["exported", "facade::exported", "selected::exported"] {
            for local in [false, true] {
                let package = if dependency {
                    "dependency/pkg"
                } else {
                    "consumer/pkg"
                };
                let setup = if local {
                    format!(" let call = {callee}\n")
                } else {
                    String::new()
                };
                let call = if local { "call" } else { callee };
                let mut module = package_owned_module(
                    &format!(
                        "use facade{}{}\nfn argument() -> Int effects [fs]\n 42\nend\nfn rejected() -> ()\n{setup} let bad = {call}(argument())\n ()\nend\npub fn boundary() -> ()\n rejected()\nend\n",
                        if callee == "exported" {
                            ""
                        } else {
                            " as selected"
                        },
                        if dependency {
                            " from \"dependency/pkg\""
                        } else {
                            ""
                        }
                    ),
                    "consumer/pkg",
                    "app",
                );
                extend_surface_module(
                    &mut module,
                    package_owned_module(
                        "use api\npub fn exported = api::exported\n",
                        package,
                        "facade",
                    ),
                );
                extend_surface_module(
                    &mut module,
                    package_owned_module(FIXED_NOISY, package, "api"),
                );
                let diagnostics = analyze_surface_module(&module);
                assert_eq!(
                    diagnostics.len(),
                    2,
                    "{dependency}/{callee}/{local}: {diagnostics:#?}"
                );
                assert!(
                    diagnostics
                        .iter()
                        .any(|d| d.id == "type.explicit_type_arguments"),
                    "{dependency}/{callee}/{local}: {diagnostics:#?}"
                );
                assert!(
                    diagnostics
                        .iter()
                        .any(|d| d.id == "effect.missing_public" && d.message.contains("`fs`"))
                );
                let env = TypeEnvironment::from_module(&module);
                let wrapper = env
                    .function_path_in_owner(
                        &["rejected".into()],
                        Some("consumer/pkg::app"),
                        Some("consumer/pkg"),
                    )
                    .unwrap();
                assert_eq!(wrapper.effects, ["fs"]);
                let checked = facts(&module, "rejected");
                assert!(checked.generic.is_empty());
                assert!(checked.row_calls.is_empty());
            }
        }
    }
}

#[test]
fn joint_schemes_omitted_call_guard_keeps_supported_invocation_effects() {
    for callee in ["noisy", "exported", "call"] {
        for initializer in [false, true] {
            for argument in ["42", "argument()"] {
                for (binders, arguments, instances) in [
                    ("<T, effect E>", "<Int>", 1),
                    ("<T>", "", 1),
                    ("<effect E>", "", 0),
                    ("", "", 0),
                ] {
                    let setup = if callee == "call" {
                        " let call = exported\n"
                    } else {
                        ""
                    };
                    // An annotated initializer takes the ordinary expression path,
                    // rather than the pending-local initializer fast path.
                    let binding = if initializer {
                        "let value = "
                    } else {
                        "let value: Int = "
                    };
                    // Ordinary-only inference uses T in the parameter; the other
                    // controls keep the fixed Int signature of the regression.
                    let ty = if binders == "<T>" { "T" } else { "Int" };
                    let (module, diagnostics) = analyze(&format!(
                        "fn noisy{binders}(x: {ty}) -> {ty} effects [stdio]\n x\nend\npub fn exported = noisy\n\
                         fn argument() -> Int effects [fs]\n 42\nend\n\
                         fn wrapper() -> ()\n{setup} {binding}{callee}{arguments}({argument})\n ()\nend\n\
                         pub fn boundary() -> ()\n wrapper()\nend\n"
                    ));
                    let expected = if argument == "42" {
                        vec!["stdio"]
                    } else {
                        vec!["fs", "stdio"]
                    };
                    assert_eq!(
                        diagnostics.len(),
                        expected.len(),
                        "{binders}/{callee}/{initializer}: {diagnostics:#?}"
                    );
                    for effect in &expected {
                        assert!(
                            diagnostics.iter().any(|d| d.id == "effect.missing_public"
                                && d.message.contains(&format!("`{effect}`"))),
                            "{diagnostics:#?}"
                        );
                    }
                    let env = TypeEnvironment::from_module(&module);
                    let mut effects = env.function("wrapper").unwrap().effects.clone();
                    effects.sort();
                    assert_eq!(effects, expected);
                    assert_eq!(facts(&module, "wrapper").generic.len(), instances);
                }
            }
        }
    }
}
