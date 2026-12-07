use super::*;

fn analyze(text: &str) -> (SurfaceModule, Vec<Diagnostic>) {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let diagnostics = analyze_surface_module(&module);
    (module, diagnostics)
}

#[test]
fn surplus_constructor_arguments_keep_payload_inference_and_independent_errors() {
    for extra in ["\"spare\"", "needs_bool(7)"] {
        let text = format!(
            "type Box<T>\n  Boxed(T)\nend\n\
             fn needs_int(value: Box<Int>) -> ()\n  ()\nend\n\
             fn needs_bool(value: Bool) -> ()\n  ()\nend\n\
             fn private_result()\n  Boxed(42, {extra})\nend\n\
             fn ordinary_result() -> ()\n  let value = Boxed(42, {extra})\n  needs_int(value)\nend\n"
        );
        let (module, diagnostics) = analyze(&text);
        if extra == "needs_bool(7)" {
            assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
            assert!(
                diagnostics.iter().all(|diagnostic| {
                    diagnostic.id == "type.mismatch"
                        && diagnostic.message == "expected `Bool`, but found `Int`"
                        && diagnostic
                            .span
                            .as_ref()
                            .is_some_and(|span| &text[span.start.offset..span.end.offset] == "7")
                }),
                "{diagnostics:#?}"
            );
        } else {
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
            let lowered = lower_checked_surface_module(&module);
            assert_eq!(lowered.diagnostics.len(), 2, "{:#?}", lowered.diagnostics);
            assert!(
                lowered.diagnostics.iter().all(|diagnostic| {
                    diagnostic.id == "core.constructor_arity_mismatch"
                        && diagnostic.span.as_ref().is_some_and(|span| {
                            &text[span.start.offset..span.end.offset] == "Boxed(42, \"spare\")"
                        })
                }),
                "{:#?}",
                lowered.diagnostics
            );
        }
        let environment = TypeEnvironment::from_module(&module);
        assert_eq!(
            environment
                .function("private_result")
                .unwrap()
                .return_type
                .render(),
            "Box<Int>::Boxed",
        );
    }
}

#[test]
fn fixed_constructor_callback_context_agrees_with_private_return_inference() {
    let text = concat!(
        "type Box<T>\n  Boxed(T)\nend\n",
        "type Callback<T>\n  CallbackValue(fn(T) -> T)\nend\n",
        "fn identity<T>(value: T) -> T\n  value\nend\n",
        "fn private_result()\n",
        "  let value: Callback<Box<Int>> = CallbackValue(identity)\n  value\nend\n",
        "fn ordinary_result() -> Callback<Box<Int>>\n",
        "  CallbackValue(identity)\nend\n",
    );
    let (module, diagnostics) = analyze(text);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let environment = TypeEnvironment::from_module(&module);
    assert_eq!(
        environment
            .function("private_result")
            .unwrap()
            .return_type
            .render(),
        "Callback<Box<Int>>",
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    for name in ["private_result", "ordinary_result"] {
        let checked = core.functions.iter().find(|f| f.name == name).unwrap();
        let typed = ir.functions.iter().find(|f| f.name == name).unwrap();
        assert_eq!(
            checked.return_type,
            crate::type_lowering::core_type(&environment.function(name).unwrap().return_type),
        );
        assert_eq!(typed.return_type, checked.return_type);
    }
}
