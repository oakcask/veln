use super::*;

#[test]
fn joint_explicit_instances_publish_types_rows_and_completions_only_together() {
    for (aliases, target, rejected_index) in
        [("", "choose", 1), (" let call = ((choose))\n", "call", 2)]
    {
        for bad in [
            "let bad = choose<Vec<Int>>(noisy, xs, [\"bad\"])",
            "let bad: Bool = choose<Vec<Int>>(noisy, xs, [1])",
            "let bad = choose<Vec<Int>>(noisy, xs, [1], argument())",
            "let bad = choose<Vec<Int>>(noisy, begin\n let alias = xs\n identity<Vec<Int>>(alias)\nend, [\"bad\"])",
        ] {
            let bad = bad.replace("choose<", &format!("{target}<"));
            let source = veln_source::SourceFile::new(
                "main.veln",
                format!(
                    "fn identity<T>(x: T) -> T\n x\nend\n\
             fn choose<T, effect E>(f: fn(T) -> T effects [...E], x: T, y: T) -> T effects [...E]\n f(x)\nend\n\
             fn noisy(x: Vec<Int>) -> Vec<Int> effects [stdio]\n x\nend\n\
             fn quiet(x: Vec<String>) -> Vec<String>\n x\nend\n\
             fn argument() -> Bool effects [fs]\n true\nend\n\
             fn caller() -> ()\n{aliases} let xs = []\n {bad}\n let good = {target}<Vec<String>>(quiet, xs, [\"ok\"])\n ()\nend\n"
                ),
            );
            let parsed = veln_syntax::parse(&source);
            assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
            let module = veln_ast::lower_surface_ast(&parsed.tree);
            let env = TypeEnvironment::from_module(&module);
            let caller = module
                .functions
                .iter()
                .find(|f| f.name.as_deref() == Some("caller"))
                .unwrap();
            let mut interner = VariantDiagnosticInterner::default();
            let mut checker = FunctionChecker::for_source_declaration(caller, &env, &mut interner);
            checker.check_function_annotations();
            for (index, line) in caller.body.iter().enumerate() {
                checker.check_body_line(index, line);
                if index == rejected_index {
                    assert_rejected_instance_rolled_back(&checker, bad.contains(": Bool"));
                }
            }
            assert_accepted_instance_published(&checker);
        }
    }
}

fn assert_rejected_instance_rolled_back(checker: &FunctionChecker<'_>, annotated_result: bool) {
    assert_eq!(checker.diagnostics.len(), 1, "{:#?}", checker.diagnostics);
    assert!(checker.checked_call_types.is_empty());
    let xs = checker.visible_binding_index("xs").unwrap();
    assert_eq!(checker.binding_type(xs), Type::vec(Type::Unknown));
    let binding = checker.visible_binding_index("bad").unwrap();
    assert_eq!(
        checker.binding_type(binding),
        if annotated_result {
            Type::bool()
        } else {
            Type::Unknown
        }
    );
    assert!(checker.inferred_effects.iter().all(|e| e.effect == "fs"));
}

fn assert_accepted_instance_published(checker: &FunctionChecker<'_>) {
    assert_eq!(checker.checked_call_types.generic.len(), 1);
    assert!(checker.checked_call_types.row_calls.is_empty());
    let instance = checker.checked_call_types.generic.values().next().unwrap();
    assert_eq!(instance.target_name, "choose");
    assert_eq!(instance.result, Type::vec(Type::string()));
    let Type::Function {
        effects, params, ..
    } = &instance.params[0]
    else {
        panic!("{:?}", instance.params)
    };
    assert!(effects.is_empty());
    assert_eq!(params, &[Type::vec(Type::string())]);
}

#[test]
fn cyclic_rejections_do_not_complete_locals_or_private_slots() {
    for callee in ["consume", "sink", "local"] {
        let source = veln_source::SourceFile::new(
            "main.veln",
            format!(
                "pub effect Other\n value() -> Int\nend\nfn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\nfn keep<T, effect E>(x: T) -> T\n x\nend\nfn identity<T>(x: T) -> T\n x\nend\nfn callback() -> Int\n let ignored = wrapper()\n 1\nend\nfn wrapper()\n let local = ((sink))\n let xs = []\n let rejected = {callee}<Int>(begin\n identity<Vec<Int>>(xs)\n let cb: fn() -> Int effects [Other] = callback\n cb()\n end)\n let later: Vec<String> = keep<Vec<String>>(xs)\n rejected\nend\nfn relay(value)\n value\nend\npub fn caller() -> () effects [Other]\n let value = relay(wrapper())\n ()\nend\n"
            ),
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty());
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let env = TypeEnvironment::from_module(&module);
        assert_cyclic_private_slots_unpublished(&env);
        for name in ["wrapper", "caller"] {
            let function = module
                .functions
                .iter()
                .find(|f| f.name.as_deref() == Some(name))
                .unwrap();
            let mut interner = VariantDiagnosticInterner::default();
            let mut checker =
                FunctionChecker::for_source_declaration(function, &env, &mut interner);
            checker.check_function_annotations();
            for (index, line) in function.body.iter().enumerate() {
                checker.check_body_line(index, line);
                if name == "wrapper" && index == 2 {
                    let xs = checker.visible_binding_index("xs").unwrap();
                    assert_eq!(checker.binding_type(xs), Type::vec(Type::Unknown));
                    let rejected = checker.visible_binding_index("rejected").unwrap();
                    assert_eq!(checker.binding_type(rejected), Type::Unknown);
                    assert!(checker.checked_call_types.is_empty());
                }
            }
            assert_cyclic_function_final_state(&checker, name);
            assert!(!checker.inferred_effects.iter().any(|e| e.effect == "net"));
        }
    }
}

fn assert_cyclic_private_slots_unpublished(env: &TypeEnvironment) {
    for name in ["wrapper", "relay"] {
        assert_eq!(env.function(name).unwrap().return_type, Type::Unknown);
    }
    assert_eq!(
        env.function("relay").unwrap().params.as_slice(),
        &[Type::Unknown]
    );
}

fn assert_cyclic_function_final_state(checker: &FunctionChecker<'_>, name: &str) {
    if name == "wrapper" {
        assert_eq!(checker.checked_call_types.generic.len(), 1);
        let later = checker.checked_call_types.generic.values().next().unwrap();
        assert_eq!(later.result, Type::vec(Type::string()));
    } else {
        let value = checker.visible_binding_index("value").unwrap();
        assert_eq!(checker.binding_type(value), Type::Unknown);
    }
}

#[test]
fn invalid_explicit_effect_annotations_rollback_argument_completion() {
    for callee in ["consume", "sink", "local"] {
        let source = veln_source::SourceFile::new(
            "main.veln",
            format!(
                "fn pure() -> Int\n 1\nend\nfn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\nfn keep<T, effect E>(x: T) -> T\n x\nend\nfn identity<T>(x: T) -> T\n x\nend\nfn evaluate() -> () effects [fs]\n ()\nend\nfn caller() -> ()\n let local = ((sink))\n let xs = []\n {callee}<fn() -> Int effects [ghost::Absent]>(begin\n evaluate()\n identity<Vec<Int>>(xs)\n pure\n end)\n let later: Vec<String> = keep<Vec<String>>(xs)\n ()\nend\n"
            ),
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty());
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let env = TypeEnvironment::from_module(&module);
        let function = module
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some("caller"))
            .unwrap();
        let mut interner = VariantDiagnosticInterner::default();
        let mut checker = FunctionChecker::for_source_declaration(function, &env, &mut interner);
        checker.check_function_annotations();
        for (index, line) in function.body.iter().enumerate() {
            checker.check_body_line(index, line);
            if index == 2 {
                let xs = checker.visible_binding_index("xs").unwrap();
                assert_eq!(checker.binding_type(xs), Type::vec(Type::Unknown));
                assert!(checker.checked_call_types.is_empty());
            }
        }
        assert_eq!(checker.diagnostics.len(), 1, "{:#?}", checker.diagnostics);
        assert_eq!(checker.diagnostics[0].id, "effect.unknown");
        assert_eq!(checker.checked_call_types.generic.len(), 1);
        assert!(checker.inferred_effects.iter().all(|e| e.effect == "fs"));
    }
}

#[test]
fn compiler_known_annotation_failure_rolls_back_joint_local_and_instance_facts() {
    for valid in [false, true] {
        let element = if valid { "Int" } else { "String" };
        let source = veln_source::SourceFile::new(
            "main.veln",
            format!(
                "fn consume<T, effect E>(value: Vec<T>) -> () effects [net]\n ()\nend\n\
                 pub fn sink = consume\nfn keep<T, effect E>(value: Vec<T>) -> ()\n ()\nend\n\
                 pub fn kept = keep\nfn caller() -> ()\n let xs = []\n\
                 sink<Int>(begin\n channel::bounded<{}>(1)\n xs\n end)\n\
                 kept<{element}>(xs)\n let fixed: Vec<{element}> = xs\n ()\nend\n",
                if valid { "Int" } else { "Missing" }
            ),
        );
        let parsed = veln_syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty());
        let module = veln_ast::lower_surface_ast(&parsed.tree);
        let environment = TypeEnvironment::from_module(&module);
        let caller = module
            .functions
            .iter()
            .find(|f| f.name.as_deref() == Some("caller"))
            .unwrap();
        let mut interner = VariantDiagnosticInterner::default();
        let mut checker =
            FunctionChecker::for_source_declaration(caller, &environment, &mut interner);
        checker.check_function_annotations();
        for (index, line) in caller.body.iter().enumerate() {
            checker.check_body_line(index, line);
            let xs = checker.visible_binding_index("xs").unwrap();
            if index == 1 {
                assert_eq!(
                    checker.binding_type(xs),
                    Type::vec(if valid { Type::int() } else { Type::Unknown })
                );
                assert_eq!(checker.checked_call_types.generic.len(), usize::from(valid));
                assert!(
                    checker
                        .inferred_effects
                        .iter()
                        .any(|effect| effect.effect == "concurrency")
                );
                assert_eq!(
                    checker
                        .inferred_effects
                        .iter()
                        .any(|effect| effect.effect == "net"),
                    valid
                );
            }
            if index >= 2 {
                assert_eq!(
                    checker.binding_type(xs),
                    Type::vec(if valid { Type::int() } else { Type::string() })
                );
                assert_eq!(
                    checker.checked_call_types.generic.len(),
                    1 + usize::from(valid)
                );
            }
        }
        // Unresolved type diagnostics belong to name checking, not this body
        // pass; no false downstream mismatch is permitted in either pass.
        assert!(checker.diagnostics.is_empty(), "{:#?}", checker.diagnostics);
    }
}
