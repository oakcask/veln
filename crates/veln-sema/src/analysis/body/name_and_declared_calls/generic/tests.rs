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
