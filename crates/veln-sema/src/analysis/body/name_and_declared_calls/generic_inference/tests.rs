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
