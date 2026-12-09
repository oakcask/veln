use super::*;
fn analyze(text: &str) -> (SurfaceModule, Vec<Diagnostic>) {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let diagnostics = analyze_surface_module(&module);
    (module, diagnostics)
}

const APPLY: &str = "fn apply<T, U, effect E>(f: fn(T) -> U effects [...E], x: T) -> U effects [...E]\n f(x)\nend\npub fn renamed = apply\npub fn chained = renamed\n";
const CALLBACKS: &str = "fn text(x: Int) -> String\n int_to_string(x)\nend\nfn count(x: String) -> Int effects [stdio]\n 7\nend\n";

#[test]
fn joint_public_aliases_keep_independent_instances_and_original_lowered_owners() {
    for dependency in [false, true] {
        for reverse in [false, true] {
            let calls = [
                " let a: String = selected::exported<Int, String>(text, 42)\n",
                " let b: Int = facade::exported<String, Int>(count, \"ok\")\n",
            ];
            let calls = if reverse { [calls[1], calls[0]] } else { calls };
            let app = format!(
                "{CALLBACKS}fn apply<T, effect E>(x: T) -> Bool\n false\nend\nfn caller() -> () effects [stdio]\n{}{} let f = selected::exported\n let g = ((f))\n let c: String = g<Int, String>(text, 43)\n ()\nend\n",
                calls[0], calls[1]
            );
            let mut module = package_owned_module(
                &format!(
                    "use facade as selected{}\n{app}",
                    if dependency {
                        " from \"dependency/pkg\""
                    } else {
                        ""
                    }
                ),
                "consumer/pkg",
                "app",
            );
            let package = if dependency {
                "dependency/pkg"
            } else {
                "consumer/pkg"
            };
            extend_surface_module(
                &mut module,
                package_owned_module(
                    "use api\npub fn exported = api::chained\n",
                    package,
                    "facade",
                ),
            );
            extend_surface_module(&mut module, package_owned_module(APPLY, package, "api"));
            let diagnostics = analyze_surface_module(&module);
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            let owner = format!("{package}::api::apply");
            assert_joint_instance_facts(&module, &owner);
            assert_joint_alias_signature(&module, package);
            assert_joint_lowered_instances(&module, &owner);
        }
    }
}

fn assert_joint_instance_facts(module: &SurfaceModule, owner: &str) {
    let checked = facts(module, "caller");
    assert_eq!(checked.generic.len(), 3);
    for instance in checked.generic.values() {
        assert_eq!(instance.target_name, owner);
        let Type::Function {
            params,
            return_type,
            effects,
            ..
        } = &instance.params[0]
        else {
            panic!("expected callback")
        };
        assert_eq!(params, &[instance.params[1].clone()]);
        assert_eq!(return_type.as_ref(), &instance.result);
        assert_eq!(
            effects,
            &if instance.result == Type::int() {
                vec!["stdio".to_owned()]
            } else {
                vec![]
            }
        );
    }
}

fn assert_joint_alias_signature(module: &SurfaceModule, package: &str) {
    let env = TypeEnvironment::from_module(module);
    let original = env
        .function_path_in_owner(
            &["api".into(), "chained".into()],
            Some(&format!("{package}::facade")),
            Some(package),
        )
        .unwrap();
    assert_eq!(original.declaration().name, "apply");
    assert_eq!(original.effects, ["...E"]);
    assert_eq!(
        original
            .type_parameters
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["T", "U"]
    );
}

fn assert_joint_lowered_instances(module: &SurfaceModule, owner: &str) {
    let lowered = lower_checked_surface_module(module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    assert_eq!(core.functions.iter().filter(|f| f.name == owner).count(), 1);
    let caller = core
        .functions
        .iter()
        .find(|f| f.name.ends_with("::caller"))
        .unwrap();
    let typed = ir.functions.iter().find(|f| f.name == caller.name).unwrap();
    for index in [0, 1, 4] {
        let CoreStmtKind::Let { expr, .. } = &caller.body[index].kind else {
            panic!()
        };
        let veln_ir::IrStmtKind::Let { value, .. } = &typed.body[index].kind else {
            panic!()
        };
        assert_eq!(expr.ty, value.ty);
        let CoreExprKind::Call { target, args, .. } = &expr.kind else {
            panic!()
        };
        let veln_ir::IrExprKind::Call {
            target: typed_target,
            args: typed_args,
            ..
        } = &value.kind
        else {
            panic!()
        };
        assert_eq!(core_owner(target), owner);
        assert_eq!(ir_owner(typed_target), owner);
        assert_eq!(args[0].ty, typed_args[0].ty);
        let CoreType::Function { effects, .. } = &args[0].ty else {
            panic!()
        };
        assert_eq!(
            effects,
            &if expr.ty == CoreType::int() {
                vec!["stdio".to_owned()]
            } else {
                vec![]
            }
        );
    }
}

fn core_owner(target: &CoreCallTarget) -> &str {
    match target {
        CoreCallTarget::Function(name)
        | CoreCallTarget::CallbackBoundary {
            target: veln_core::CoreCallbackTarget::Function(name),
            ..
        } => name,
        _ => panic!("{target:?}"),
    }
}
fn ir_owner(target: &veln_ir::IrCallTarget) -> &str {
    match target {
        veln_ir::IrCallTarget::Function(name)
        | veln_ir::IrCallTarget::CallbackBoundary {
            target: veln_ir::IrCallbackTarget::Function(name),
            ..
        } => name,
        _ => panic!("{target:?}"),
    }
}

#[test]
fn joint_public_aliases_preserve_empty_result_only_and_caller_owned_rigid_rows() {
    for row in ["E", "R"] {
        let (module, diagnostics) = analyze(&format!(
            "{APPLY}{CALLBACKS}\
             fn keep<T, effect E>(x: T) -> T\n x\nend\npub fn retained = keep\n\
             fn empty<T, effect E>() -> fn(Int) -> String effects [...E]\n text\nend\npub fn make = empty\n\
             fn forward<T, U, effect {row}>(f: fn(T) -> U effects [...{row}], x: T) -> U effects [...{row}]\n chained<T, U>(f, x)\nend\n\
             fn rigid<effect {row}>(f: fn() -> () effects [...{row}]) -> fn() -> () effects [...{row}]\n retained<fn() -> () effects [...{row}]>(f)\nend\n\
             pub fn pure() -> ()\n let a: Int = retained<Int>(42)\n let cb: fn(Int) -> String = make<Int>()\n ()\nend\n"
        ));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        for (name, result) in [("forward", false), ("rigid", true)] {
            let checked = facts(&module, name);
            let instance = checked.generic.values().next().unwrap();
            let ty = if result {
                &instance.result
            } else {
                &instance.params[0]
            };
            let Type::Function { effects, .. } = ty else {
                panic!()
            };
            assert_eq!(effects, &[format!("...{row}")]);
        }
        assert!(lower_checked_surface_module(&module).diagnostics.is_empty());
    }
}

#[test]
fn joint_public_aliases_reject_instances_atomically_and_keep_argument_effects() {
    for bad in [
        "chained<Int>(text, 1)",
        "chained<Int, String, Bool>(text, 1)",
        "chained<Int, String>(count, 1)",
        "chained<Int, String>(text, \"bad\")",
        "chained<Int, String>(text)",
        "chained<Int, String>(text, 1, 2)",
        "chained<Int, Missing>(text, 1)",
        "chained<String, Int>(count, absent)",
    ] {
        let (module, diagnostics) = analyze(&format!(
            "{APPLY}{CALLBACKS}pub fn caller() -> ()\n let bad = {bad}\n let good: String = chained<Int, String>(text, 42)\n ()\nend\n"
        ));
        assert!(!diagnostics.is_empty(), "{bad}");
        assert!(
            diagnostics.iter().all(|d| d.id != "effect.missing_public"),
            "{bad}: {diagnostics:#?}"
        );
        let checked = facts(&module, "caller");
        assert_eq!(checked.generic.len(), 1, "{bad}: {diagnostics:#?}");
        assert_eq!(
            checked.generic.values().next().unwrap().result,
            Type::string()
        );
    }
    let (module, diagnostics) = analyze(&format!(
        "{APPLY}{CALLBACKS}fn argument() -> Bool effects [fs]\n true\nend\npub fn caller() -> ()\n let bad = chained<String, Int>(count, argument())\n let good: String = chained<Int, String>(text, 42)\n ()\nend\n"
    ));
    let missing = diagnostics
        .iter()
        .filter(|d| d.id == "effect.missing_public")
        .collect::<Vec<_>>();
    assert_eq!(missing.len(), 1, "{diagnostics:#?}");
    assert!(missing[0].message.contains("`fs`"));
    assert_eq!(facts(&module, "caller").generic.len(), 1);
}

#[test]
fn joint_public_aliases_roll_back_upper_row_conflicts_and_nested_local_completion() {
    let (module, diagnostics) = analyze(
        "fn noisy(x: Int) -> Int effects [stdio]\n x\nend\n\
         fn text(x: String) -> String\n x\nend\n\
         fn pure_consumer(f: fn(Int) -> Int) -> ()\n ()\nend\n\
         fn text_consumer(f: fn(String) -> String) -> ()\n ()\nend\n\
         fn identity<T>(x: T) -> T\n x\nend\n\
         fn constrained<T, effect E>(f: fn(T) -> T effects [...E], consume: fn(fn(T) -> T effects [...E]) -> (), xs: Vec<T>, ys: Vec<T>) -> () effects [...E]\n consume(f)\nend\n\
         pub fn limit = constrained\npub fn chained = limit\n\
         pub fn caller() -> ()\n let xs = []\n let bad = chained<Int>(noisy, pure_consumer, begin\n let alias = xs\n identity<Vec<Int>>(alias)\n end, [1])\n let good = chained<String>(text, text_consumer, xs, [\"ok\"])\n let fixed: Vec<String> = xs\n ()\nend\n",
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.mismatch");
    let related = format!("{:?}", diagnostics[0].related);
    for kind in [
        "effect_row_bound",
        "effect_parameter_declaration",
        "type_parameter_declaration",
    ] {
        assert!(related.contains(kind), "{related}");
    }
    let checked = facts(&module, "caller");
    assert_eq!(checked.generic.len(), 1);
    assert_eq!(
        checked.generic.values().next().unwrap().params[2],
        Type::vec(Type::string())
    );
    assert!(
        TypeEnvironment::from_module(&module)
            .function("caller")
            .unwrap()
            .effects
            .is_empty()
    );
}

#[test]
fn joint_public_aliases_are_inert_but_private_wrappers_keep_invocation_effects() {
    let (module, diagnostics) = analyze(&format!(
        "{APPLY}{CALLBACKS}fn noisy<T, effect E>(x: T) -> T effects [stdio]\n x\nend\npub fn emit = noisy\npub fn unused() -> ()\n let call = emit\n ()\nend\nfn wrapper()\n let call = chained\n call<String, Int>(count, \"ok\")\nend\npub fn caller() -> Int\n wrapper()\nend\n"
    ));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    let env = TypeEnvironment::from_module(&module);
    assert_eq!(env.function("wrapper").unwrap().effects, ["stdio"]);
    assert_eq!(env.function("wrapper").unwrap().return_type, Type::int());
    assert!(env.function("unused").unwrap().effects.is_empty());
}

#[test]
fn joint_public_aliases_do_not_add_inference_monotype_selection_or_polymorphic_recursion() {
    for clause in ["", " effects [...E]"] {
        for bad in [
            "let bad = chained(42)",
            "let bad: fn(Int) -> Int = chained",
            "let bad = {callback: chained}",
            "let bad = chained<Int>",
        ] {
            let (module, diagnostics) = analyze(&format!(
                "fn joint<T, effect E>(x: T) -> T{clause}\n x\nend\npub fn chained = joint\nfn caller() -> ()\n {bad}\n let good = chained<String>(\"ok\")\n ()\nend\n"
            ));
            assert!(!diagnostics.is_empty(), "{clause}: {bad}");
            assert_eq!(facts(&module, "caller").generic.len(), 1);
            assert!(facts(&module, "caller").generic_values.is_empty());
        }
    }
    for call in [
        "renamed<Vec<T>>([x])",
        "begin\n let f = renamed\n f<Vec<T>>([x])\n end",
    ] {
        let (_, diagnostics) = analyze(&format!(
            "pub fn renamed = grow\nfn grow<T, effect E>(x: T) -> ()\n {call}\n ()\nend\n"
        ));
        assert!(
            diagnostics
                .iter()
                .any(|d| d.id == "type.polymorphic_recursion"),
            "{diagnostics:#?}"
        );
    }
}

#[test]
fn joint_public_aliases_have_bounded_work_at_adjacent_sizes() {
    let work = [32, 64, 128].map(|count| {
        let mut source = format!("{APPLY}{CALLBACKS}fn caller() -> () effects [stdio]\n");
        for index in 0..count {
            source.push_str(&format!(" let a{index} = chained<Int, String>(text, 42)\n let b{index} = renamed<String, Int>(count, \"ok\")\n"));
        }
        source.push_str(" ()\nend\n");
        let start = std::time::Instant::now();
        let parsed = parse(&SourceFile::new("main.veln", source));
        assert!(parsed.diagnostics.is_empty());
        let parse_time = start.elapsed();
        let start = std::time::Instant::now();
        let module = lower_surface_ast(&parsed.tree);
        let lower_time = start.elapsed();
        crate::aggregate_type_join::reset_work();
        let start = std::time::Instant::now();
        let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let work = clones + crate::aggregate_type_join::take_work();
        eprintln!("joint public alias pairs={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={:?}, work={work}", start.elapsed());
        work
    });
    for pair in work.windows(2) {
        assert!(pair[1] <= pair[0] * 3, "{work:?}");
    }
}

#[test]
fn joint_public_aliases_preserve_bare_imports_visibility_and_lexical_precedence() {
    let module = merged_modules_with_identities(vec![
        ("api", SourceFile::new("api.veln", APPLY)),
        (
            "app",
            SourceFile::new(
                "app.veln",
                format!(
                    "use api\n{CALLBACKS}fn caller() -> String\n chained<Int, String>(text, 42)\nend\n"
                ),
            ),
        ),
    ]);
    assert!(analyze_surface_module(&module).is_empty());
    assert_eq!(
        facts(&module, "caller")
            .generic
            .values()
            .next()
            .unwrap()
            .target_name,
        "apply"
    );
    for bad in [
        "let f = selected::apply",
        "let f = selected::missing",
        "let chained = 1\n let bad = chained<Int, String>(text, 42)",
    ] {
        let module = merged_modules_with_identities(vec![
            ("api", SourceFile::new("api.veln", APPLY)),
            (
                "app",
                SourceFile::new(
                    "app.veln",
                    format!(
                        "use api as selected\n{CALLBACKS}fn caller() -> ()\n {bad}\n ()\nend\n"
                    ),
                ),
            ),
        ]);
        assert!(!analyze_surface_module(&module).is_empty(), "{bad}");
        assert!(facts(&module, "caller").generic.is_empty());
    }
}

// T and E are deliberately absent from the value signature: a monomorphic
// fallback would otherwise accept the fixed Int argument and leak stdio.
const FIXED_NOISY: &str =
    "fn noisy<T, effect E>(x: Int) -> Int effects [stdio]\n x\nend\npub fn exported = noisy\n";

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

mod result_contexts;

mod argument_admission;
mod scoped_admission;

mod value_admission;

mod admission_regressions;

mod producer_regressions;

mod binding_admission;

mod numeric_result_admission;

mod defer_context;

mod annotation_admission;
