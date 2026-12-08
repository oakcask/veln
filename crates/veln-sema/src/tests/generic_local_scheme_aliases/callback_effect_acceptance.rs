use super::callback_constraints::{CALLBACK_IDENTITY, CALLBACK_SHAPES};
use super::*;
use veln_ast::{BodyLineKind, ExprKind};

const ARGUMENT: &str = "fn argument() -> Int effects [time]\n 42\nend\n";

#[test]
fn generic_local_scheme_aliases_ambiguous_callbacks_keep_only_argument_effects() {
    for (parameter, argument) in CALLBACK_SHAPES {
        for callee in ["invoke", "call"] {
            for later in ["", " let too_late: Vec<Int> = rejected\n"] {
                let source = format!(
                    "{CALLBACK_IDENTITY}{ARGUMENT}fn empty<T>() -> Vec<T>\n []\nend\nfn invoke<T>(callback: {parameter}, n: Int) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn wrapper() -> ()\n let id = identity\n let call = invoke\n let pending = empty()\n let rejected = {callee}({argument}, argument())\n{later} let n = id(42)\n let s = id(\"ok\")\n let fixed: Vec<String> = pending\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "type.generic_ambiguity");
                assert_eq!(
                    TypeEnvironment::from_module(&module)
                        .function("wrapper")
                        .unwrap()
                        .effects,
                    ["time"],
                    "{source}"
                );
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 3, "{source}");
                assert!(checked.generic_values.is_empty());
                assert!(checked.generic.values().all(|i| i.target_name != "invoke"));
                for ty in [Type::int(), Type::string()] {
                    assert!(checked.generic.values().any(|i| i.target_name == "identity"
                        && i.params == vec![ty.clone()]
                        && i.result == ty));
                }
                assert!(
                    checked
                        .generic
                        .values()
                        .any(|i| i.target_name == "empty" && i.result == Type::vec(Type::string()))
                );
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_completed_callbacks_keep_callee_and_argument_effects() {
    for (parameter, argument) in CALLBACK_SHAPES {
        for callee in ["invoke", "call"] {
            for (params, args, annotation) in [
                (
                    format!("callback: {parameter}, n: Int"),
                    format!("{argument}, argument()"),
                    ": Vec<Int>",
                ),
                (
                    format!("callback: {parameter}, n: T"),
                    format!("{argument}, argument()"),
                    "",
                ),
                (
                    format!("n: T, callback: {parameter}"),
                    format!("argument(), {argument}"),
                    "",
                ),
            ] {
                let source = format!(
                    "{CALLBACK_IDENTITY}{ARGUMENT}fn invoke<T>({params}) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn wrapper() -> ()\n let id = identity\n let call = invoke\n let selected{annotation} = {callee}({args})\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "effect.missing_public");
                assert_eq!(
                    TypeEnvironment::from_module(&module)
                        .function("wrapper")
                        .unwrap()
                        .effects,
                    ["stdio", "time"],
                    "{source}"
                );
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 1);
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(instance.target_name, "invoke");
                assert_eq!(instance.result, Type::vec(Type::int()));
                assert!(!instance.params.iter().any(Type::contains_unknown));
                assert_eq!(checked.generic_values.len(), 1);
                let callback = checked.generic_values.values().next().unwrap();
                assert_eq!(callback.target_name, "identity");
                assert_eq!(callback.ty.render(), "fn(Int) -> Int");
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_result_only_pending_keeps_initializer_effects() {
    for callee in ["invoke", "call"] {
        let source = format!(
            "{ARGUMENT}fn invoke<T>(n: Int) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn wrapper() -> ()\n let call = invoke\n let pending = {callee}(argument())\n let fixed: Vec<Int> = pending\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["stdio", "time"]
        );
        let checked = facts(&module, "wrapper");
        assert_eq!(checked.generic.len(), 1);
        assert!(checked.generic_values.is_empty());
        let instance = checked.generic.values().next().unwrap();
        assert_eq!(instance.target_name, "invoke");
        assert_eq!(instance.params, vec![Type::int()]);
        assert_eq!(instance.result, Type::vec(Type::int()));
    }
}

#[test]
fn generic_local_scheme_aliases_keep_enclosing_callback_result_context_effects() {
    for (result, body) in [
        ("Vec<Int>", "call(id, argument())"),
        ("Vec<Int>", "begin\n call(id, argument())\n end"),
        (
            "Vec<Int>",
            "if true\n call(id, argument())\n else\n []\n end",
        ),
        ("{items: Vec<Int>}", "{items: call(id, argument())}"),
        ("Vec<Vec<Int>>", "[call(id, argument())]"),
        ("()", "consume(call(id, argument()))"),
        ("Vec<Int>", "transport(call(id, argument()))"),
    ] {
        let source = format!(
            "{CALLBACK_IDENTITY}{ARGUMENT}fn invoke<T>(callback: fn(T) -> T, n: Int) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn consume(value: Vec<Int>) -> ()\n ()\nend\nfn transport<T>(value: T) -> T\n value\nend\nfn wrapper() -> {result}\n let id = identity\n let call = invoke\n {body}\nend\npub fn entry() -> {result} effects [time]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public", "{source}");
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["stdio", "time"],
            "{source}"
        );
        let checked = facts(&module, "wrapper");
        assert_eq!(
            checked.generic.len(),
            if body.starts_with("transport") { 2 } else { 1 }
        );
        assert_eq!(checked.generic_values.len(), 1);
    }
}

#[test]
fn generic_local_scheme_aliases_phantom_callbacks_cannot_publish_callee_effects() {
    for (parameter, argument) in CALLBACK_SHAPES {
        let source = format!(
            "fn identity<U>(value: Int) -> Int\n value\nend\n{ARGUMENT}fn invoke<T>(callback: {parameter}, n: Int) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn wrapper() -> ()\n let id = identity\n let call = invoke\n let rejected = call({argument}, argument())\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.generic_ambiguity");
        assert_eq!(
            TypeEnvironment::from_module(&module)
                .function("wrapper")
                .unwrap()
                .effects,
            ["time"]
        );
        let checked = facts(&module, "wrapper");
        assert!(checked.generic.is_empty());
        assert!(checked.generic_values.is_empty());
    }
}

#[test]
fn generic_local_scheme_aliases_comparison_results_do_not_constrain_call_operands() {
    let source = format!(
        "{CALLBACK_IDENTITY}{ARGUMENT}fn invoke<T>(callback: fn(T) -> T, value: T) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn wrapper() -> Bool\n let id = identity\n let call = invoke\n call(id, argument()) == []\nend\npub fn entry() -> Bool effects [time]\n wrapper()\nend\n"
    );
    let (module, diagnostics) = analyze(&source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(
        TypeEnvironment::from_module(&module)
            .function("wrapper")
            .unwrap()
            .effects,
        ["stdio", "time"]
    );
    let checked = facts(&module, "wrapper");
    assert_eq!(checked.generic.len(), 1);
    assert_eq!(checked.generic_values.len(), 1);
}

#[test]
fn generic_local_scheme_aliases_argument_regions_keep_selected_callback_effects() {
    for callee in ["invoke", "call"] {
        for callback in ["identity", "id"] {
            let call = format!("{callee}({callback}, argument())");
            for argument in [
                call.clone(),
                format!("begin\n {call}\n end"),
                format!("if true\n {call}\n else\n []\n end"),
            ] {
                for invocation in [
                    format!("consume({argument})"),
                    format!("{argument} |> consume()"),
                    format!("0 |> consume_second({argument})"),
                ] {
                    let source = format!(
                        "{CALLBACK_IDENTITY}{ARGUMENT}fn invoke<T>(callback: fn(T) -> T, n: Int) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn consume(value: Vec<Int>) -> ()\n ()\nend\nfn consume_second(n: Int, value: Vec<Int>) -> ()\n ()\nend\nfn wrapper() -> ()\n let id = identity\n let call = invoke\n {invocation}\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
                    );
                    let (module, diagnostics) = analyze(&source);
                    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                    assert_eq!(diagnostics[0].id, "effect.missing_public");
                    assert_eq!(
                        TypeEnvironment::from_module(&module)
                            .function("wrapper")
                            .unwrap()
                            .effects,
                        ["stdio", "time"],
                        "{source}"
                    );
                    let checked = facts(&module, "wrapper");
                    assert_eq!(checked.generic.len(), 1);
                    let instance = checked.generic.values().next().unwrap();
                    assert_eq!(instance.target_name, "invoke");
                    assert_eq!(instance.result, Type::vec(Type::int()));
                    assert_eq!(checked.generic_values.len(), 1);
                    let selected = checked.generic_values.values().next().unwrap();
                    assert_eq!(selected.target_name, "identity");
                    assert_eq!(selected.ty.render(), "fn(Int) -> Int");
                }
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_nested_rejected_calls_do_not_authorize_outer_effects() {
    for outer in ["consume", "outer"] {
        for inner in ["unresolved", "inner"] {
            for explicit in ["", "<Int>"] {
                let source = format!(
                    "{CALLBACK_IDENTITY}{ARGUMENT}fn unresolved<T>(callback: fn(T) -> T, n: Int) -> Int\n n\nend\nfn consume<T>(n: T) -> T effects [stdio]\n stdio::println(\"body\")\n n\nend\nfn wrapper() -> ()\n let id = identity\n let inner = unresolved\n let outer = consume\n let rejected = {outer}({inner}{explicit}(id, argument()))\n let after = id(\"ok\")\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                let selected = !explicit.is_empty();
                assert_eq!(
                    diagnostics[0].id,
                    if selected {
                        "effect.missing_public"
                    } else {
                        "type.generic_ambiguity"
                    }
                );
                assert_eq!(
                    TypeEnvironment::from_module(&module)
                        .function("wrapper")
                        .unwrap()
                        .effects,
                    if selected {
                        vec!["stdio", "time"]
                    } else {
                        vec!["time"]
                    },
                    "{source}"
                );
                let checked = facts(&module, "wrapper");
                assert_eq!(
                    checked.generic.len(),
                    if selected {
                        2 + usize::from(inner == "inner")
                    } else {
                        1
                    },
                    "{source}"
                );
                let after = checked
                    .generic
                    .values()
                    .find(|i| i.target_name == "identity")
                    .unwrap();
                assert_eq!(after.params, vec![Type::string()]);
                assert_eq!(after.result, Type::string());
                assert_eq!(checked.generic_values.len(), usize::from(selected));
                if selected {
                    // Direct explicit calls live in the declaration-owned
                    // explicit-call index; alias calls publish checked facts.
                    let owners = if inner == "inner" {
                        vec!["unresolved", "consume"]
                    } else {
                        vec!["consume"]
                    };
                    for owner in owners {
                        let instance = checked
                            .generic
                            .values()
                            .find(|i| i.target_name == owner)
                            .unwrap();
                        assert_eq!(instance.result, Type::int());
                    }
                    if inner == "unresolved" {
                        assert_explicit_inner_instance(&module);
                    }
                    let callback = checked.generic_values.values().next().unwrap();
                    assert_eq!(callback.target_name, "identity");
                    assert_eq!(callback.ty.render(), "fn(Int) -> Int");
                }
            }
        }
    }
}

// Direct explicit calls use the declaration-owned index rather than alias facts.
fn assert_explicit_inner_instance(module: &SurfaceModule) {
    let env = TypeEnvironment::from_module(module);
    let signatures =
        ["identity", "unresolved", "consume"].map(|name| env.function(name).unwrap().clone());
    let explicit =
        crate::call_resolution::generic::ExplicitCallTypes::new(module, &signatures, &env);
    let wrapper = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("wrapper"))
        .unwrap();
    let BodyLineKind::Let { expr, .. } = &wrapper.body[3].kind else {
        panic!()
    };
    let ExprKind::Call { args, .. } = &expr.kind else {
        panic!()
    };
    let ExprKind::Call { callee, .. } = &args[0].kind else {
        panic!()
    };
    let instance = explicit.get(callee, None, None).unwrap();
    assert_eq!(instance.target_name, "unresolved");
    assert_eq!(instance.params[0].render(), "fn(Int) -> Int");
    assert_eq!(instance.params[1], Type::int());
    assert_eq!(instance.result, Type::int());
}

#[test]
fn generic_local_scheme_aliases_argument_region_bindings_remain_scoped() {
    let source = format!(
        "{CALLBACK_IDENTITY}{ARGUMENT}fn replacement<U>(value: U) -> U\n value\nend\nfn invoke<T>(callback: fn(T) -> T, n: Int) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn consume(value: Vec<Int>) -> ()\n ()\nend\nfn wrapper() -> ()\n let call = invoke\n consume(begin\n let identity = replacement\n call(identity, argument())\n end)\n let after = identity(\"ok\")\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
    );
    let (module, diagnostics) = analyze(&source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(
        TypeEnvironment::from_module(&module)
            .function("wrapper")
            .unwrap()
            .effects,
        ["stdio", "time"]
    );
    let checked = facts(&module, "wrapper");
    assert_eq!(checked.generic.len(), 2);
    assert_eq!(checked.generic_values.len(), 1);
    assert_eq!(
        checked.generic_values.values().next().unwrap().target_name,
        "replacement"
    );
    assert!(
        checked
            .generic
            .values()
            .any(|i| i.target_name == "identity" && i.result == Type::string())
    );
}

#[test]
fn generic_local_scheme_aliases_fixed_nested_shapes_retry_selection_in_complete_contexts() {
    // The independent probe has a complete first parameter, but must not fix
    // the inner call's concrete Int shape as accepted before sibling retry.
    for hint in ["42", "items()"] {
        let hint_type = if hint == "items()" { "Vec<T>" } else { "T" };
        for call in [
            "call(id, argument())".to_string(),
            "begin\n call(id, argument())\n end".to_string(),
            "if true\n call(id, argument())\n else\n 42\n end".to_string(),
        ] {
            for (params, args) in [
                (
                    format!("n: Int, hint: {hint_type}"),
                    format!("{call}, {hint}"),
                ),
                (
                    format!("hint: {hint_type}, n: Int"),
                    format!("{hint}, {call}"),
                ),
            ] {
                let source = format!(
                    "{CALLBACK_IDENTITY}{ARGUMENT}fn items() -> Vec<Int>\n [42]\nend\nfn inner<U>(callback: fn(U) -> U, value: U) -> Int\n 42\nend\nfn outer<T>({params}) -> () effects [stdio]\n stdio::println(\"body\")\n ()\nend\nfn wrapper() -> ()\n let id = identity\n let call = inner\n let selected = outer({args})\n ()\nend\npub fn entry() -> () effects [time]\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "effect.missing_public");
                assert_eq!(
                    TypeEnvironment::from_module(&module)
                        .function("wrapper")
                        .unwrap()
                        .effects,
                    ["stdio", "time"]
                );
                let checked = facts(&module, "wrapper");
                assert_eq!(checked.generic.len(), 2);
                assert_eq!(checked.generic_values.len(), 1);
            }
        }
    }
}

#[test]
fn generic_local_scheme_aliases_callback_regions_have_bounded_work() {
    let mut measurements = Vec::new();
    for count in [16, 32, 64] {
        let calls = " consume(begin\n call(id, argument())\n end)\n consume(if true\n call(id, argument())\n else\n []\n end)\n".repeat(count);
        let source = SourceFile::new(
            "main.veln",
            format!(
                "{CALLBACK_IDENTITY}{ARGUMENT}fn invoke<T>(callback: fn(T) -> T, n: Int) -> Vec<T> effects [stdio]\n stdio::println(\"body\")\n []\nend\nfn consume(value: Vec<Int>) -> ()\n ()\nend\nfn wrapper() -> ()\n let id = identity\n let call = invoke\n{calls} ()\nend\n"
            ),
        );
        let started = std::time::Instant::now();
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty());
        let parse_time = started.elapsed();
        let started = std::time::Instant::now();
        let module = lower_surface_ast(&parsed.tree);
        let lower_time = started.elapsed();
        crate::aggregate_type_join::reset_work();
        let started = std::time::Instant::now();
        let (diagnostics, clones) =
            crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let work = clones + crate::aggregate_type_join::take_work();
        eprintln!(
            "generic callback region pairs={count}: parse={parse_time:?}, lower={lower_time:?}, analyze={:?}, work={work}",
            started.elapsed()
        );
        measurements.push(work);
    }
    for pair in measurements.windows(2) {
        assert!(pair[1] <= pair[0] * 3, "{measurements:?}");
    }
}
