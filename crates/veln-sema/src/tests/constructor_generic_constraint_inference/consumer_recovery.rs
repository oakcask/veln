use super::*;
use crate::semantic_model::Type;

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

#[test]
fn expected_imported_payload_constructor_agrees_across_private_inference_passes() {
    let module = merged_modules_with_identities(vec![
        (
            "remote",
            SourceFile::new(
                "remote.veln",
                "pub type Foreign\n  pub Pack(fn(Int) -> String)\nend\n",
            ),
        ),
        (
            "app",
            SourceFile::new(
                "app.veln",
                concat!(
                    "use remote\n",
                    "type Local\n  Pack(fn(Bool) -> String)\nend\n",
                    "fn imported_callback(value) -> String\n  \"imported\"\nend\n",
                    "fn local_callback(value) -> String\n  \"local\"\nend\n",
                    "fn qualified_callback(value) -> String\n  \"qualified\"\nend\n",
                    "fn imported_result()\n",
                    "  let value: remote::Foreign = Pack(imported_callback)\n  value\nend\n",
                    "fn local_result()\n  Pack(local_callback)\nend\n",
                    "fn qualified_result()\n  remote::Foreign::Pack(qualified_callback)\nend\n",
                ),
            ),
        ),
    ]);
    let diagnostics = analyze_surface_module(&module);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let environment = TypeEnvironment::from_module(&module);
    for (callback, parameter) in [
        ("imported_callback", Type::int()),
        ("local_callback", Type::bool()),
        ("qualified_callback", Type::int()),
    ] {
        assert_eq!(environment.function(callback).unwrap().params[0], parameter);
    }
    let foreign = &environment
        .function("qualified_result")
        .unwrap()
        .return_type;
    assert_eq!(
        environment
            .function("imported_result")
            .unwrap()
            .return_type
            .render(),
        "Foreign",
    );
    assert_eq!(foreign.render(), "Foreign::Pack");
    let Type::VariantRefinement { identity, .. } = foreign else {
        panic!("expected a selected foreign constructor: {foreign:?}");
    };
    assert_eq!(identity.as_ref(), "remote::Foreign");
    assert_eq!(
        environment
            .function("local_result")
            .unwrap()
            .return_type
            .render(),
        "Local::Pack",
    );
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let ir = lowered.ir.unwrap();
    for name in ["imported_result", "local_result", "qualified_result"] {
        let checked = core.functions.iter().find(|f| f.name == name).unwrap();
        let typed = ir.functions.iter().find(|f| f.name == name).unwrap();
        assert_eq!(
            checked.return_type,
            crate::type_lowering::core_type(&environment.function(name).unwrap().return_type),
        );
        assert_eq!(typed.return_type, checked.return_type);
    }
}

#[test]
fn payload_constructor_context_disambiguates_without_retargeting_qualified_calls() {
    let declarations = concat!(
        "type Left\n  Build(fn(Int) -> String)\nend\n",
        "type Right\n  Build(fn(Bool) -> String)\nend\n",
        "fn callback(value) -> String\n  \"ok\"\nend\n",
    );
    let (module, diagnostics) = analyze(&format!(
        "{declarations}fn result()\n  let value: Left = Build(callback)\n  value\nend\n",
    ));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let environment = TypeEnvironment::from_module(&module);
    assert_eq!(
        environment.function("callback").unwrap().params[0],
        Type::int()
    );
    assert_eq!(
        environment.function("result").unwrap().return_type.render(),
        "Left"
    );

    let (rejected, diagnostics) = analyze(&format!(
        "{declarations}fn result()\n  let value: Left = Right::Build(callback)\n  value\nend\n",
    ));
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.id == "type.mismatch"
                && diagnostic.message == "expected `Left`, but found `Right::Build`"
        }),
        "{diagnostics:#?}"
    );
    assert_eq!(
        TypeEnvironment::from_module(&rejected)
            .function("callback")
            .unwrap()
            .params[0],
        Type::Unknown
    );

    let (_, diagnostics) = analyze(&format!(
        "{declarations}fn result()\n  Build(callback)\nend\n",
    ));
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.id == "name.ambiguous"),
        "{diagnostics:#?}"
    );
}
