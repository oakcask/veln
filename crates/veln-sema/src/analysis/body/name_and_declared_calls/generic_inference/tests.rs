use super::*;

#[test]
fn incomplete_fallback_passes_do_not_duplicate_argument_or_declaration_effects() {
    let parsed = veln_syntax::parse(&veln_source::SourceFile::new(
        "main.veln",
        concat!(
            "fn empty<T>() -> Vec<T>\n []\nend\n",
            "fn hint() -> Result<Int, String> effects [stdio]\n Ok(42)\nend\n",
            "fn step<T, U>(value: {items: Vec<T>, marker: Vec<U>}, hint: U) -> Vec<T> effects [fs]\n value.items\nend\n",
            "fn caller() -> Result<(), String> effects [stdio, fs]\n",
            " let value = step({items: step({items: empty<Int>(), marker: empty()}, hint()?), marker: empty()}, hint()?)\n Ok(())\nend\n",
        ),
    ));
    assert!(parsed.diagnostics.is_empty());
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let environment = TypeEnvironment::from_module(&module);
    let caller = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("caller"))
        .unwrap();
    let mut interner = VariantDiagnosticInterner::default();
    let mut checker = FunctionChecker::for_source_declaration(caller, &environment, &mut interner);
    checker.check_body();
    assert!(checker.diagnostics.is_empty(), "{:#?}", checker.diagnostics);
    assert_eq!(checker.inferred_effects.len(), 4);
    for effect in ["stdio", "fs"] {
        let uses = checker
            .inferred_effects
            .iter()
            .filter(|e| e.effect == effect)
            .collect::<Vec<_>>();
        assert_eq!(uses.len(), 2);
        assert_ne!(uses[0].node_id, uses[1].node_id);
    }
    assert_eq!(checker.checked_call_types.generic.len(), 4);
}

#[test]
fn pending_completion_rolls_back_with_rejected_outer_instances_without_losing_effects() {
    for call in ["take(alias, 1, 7)", "take<Int>(alias, 1, 7)"] {
        let parsed = veln_syntax::parse(&veln_source::SourceFile::new(
            "main.veln",
            format!(
                "fn keep<T>(value: T) -> T\n value\nend\nfn hint() -> Bool effects [stdio]\n true\nend\nfn make<T>(fixed: Bool) -> Vec<T> effects [fs]\n []\nend\nfn take<T>(items: Vec<T>, value: T, fixed: Bool) -> T effects [concurrency]\n value\nend\nfn caller() -> () effects [stdio, fs]\n let pending = make(hint())\n let alias = pending\n let untouched = keep(true)\n let bad = {call}\n let good: Vec<String> = alias\n let original: Vec<String> = pending\n ()\nend\n"
            ),
        ));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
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
            if index == 3 {
                assert_rejected_call_preserves_pending_and_existing_instances(&checker);
            }
        }
        checker.check_omitted_local_inference_complete();
        assert_eq!(checker.diagnostics.len(), 1, "{:#?}", checker.diagnostics);
        assert_eq!(checker.diagnostics[0].id, "type.mismatch");
        assert_eq!(
            checker
                .inferred_effects
                .iter()
                .map(|e| e.effect.as_str())
                .collect::<Vec<_>>(),
            ["stdio", "fs"]
        );
        assert_eq!(checker.checked_call_types.generic.len(), 2);
        let instance = checker
            .checked_call_types
            .generic
            .values()
            .find(|instance| instance.target_name == "make")
            .unwrap();
        assert_eq!(instance.params, [Type::bool()]);
        assert_eq!(instance.result, Type::vec(Type::string()));
    }
}

fn assert_pending_aliases_uncompleted(checker: &FunctionChecker<'_>) {
    for name in ["pending", "alias"] {
        let index = checker.visible_binding_index(name).unwrap();
        assert_eq!(checker.binding_type(index), Type::vec(Type::Unknown));
        let group = checker.bindings[index].transparent_alias_group.unwrap();
        assert!(
            checker.transparent_alias_groups[group]
                .pending_generic_call
                .is_some()
        );
    }
}

fn assert_rejected_call_preserves_pending_and_existing_instances(checker: &FunctionChecker<'_>) {
    assert_eq!(checker.checked_call_types.generic.len(), 1);
    assert_eq!(
        checker
            .checked_call_types
            .generic
            .values()
            .next()
            .unwrap()
            .result,
        Type::bool()
    );
    assert_pending_aliases_uncompleted(checker);
}
