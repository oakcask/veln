use super::*;

#[test]
fn dictionary_value_expected_type_infers_private_callback_parameters() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "type CallbackGroup\n",
            "  Handlers(callbacks: Dict<String, fn(Int) -> Option<Vec<String>>>)\n",
            "end\n",
            "fn direct_value(value)\n",
            "  let checked: Int = value\n",
            "  Some([\"direct\"])\n",
            "end\n",
            "fn returned_value(value)\n",
            "  let checked: Int = value\n",
            "  Some([\"return\"])\n",
            "end\n",
            "fn local_value(value)\n",
            "  let checked: Int = value\n",
            "  Some([\"local\"])\n",
            "end\n",
            "fn alias_value(value)\n",
            "  let checked: Int = value\n",
            "  Some([\"alias\"])\n",
            "end\n",
            "fn nested_value(value)\n",
            "  let checked: Int = value\n",
            "  Some([\"nested\"])\n",
            "end\n",
            "fn returned_callbacks() -> Dict<String, fn(Int) -> Option<Vec<String>>>\n",
            "  {\"returned\": returned_value}\n",
            "end\n",
            "fn local_callbacks() -> Dict<String, fn(Int) -> Option<Vec<String>>>\n",
            "  let callbacks: Dict<String, fn(Int) -> Option<Vec<String>>> = {\"local\": local_value}\n",
            "  callbacks\n",
            "end\n",
            "fn alias_callbacks() -> Dict<String, fn(Int) -> Option<Vec<String>>>\n",
            "  let callback = alias_value\n",
            "  {\"alias\": callback}\n",
            "end\n",
            "fn nested_callbacks() -> CallbackGroup\n",
            "  Handlers({\"nested\": nested_value})\n",
            "end\n",
            "pub fn main() -> {direct: Dict<String, fn(Int) -> Option<Vec<String>>>, returned: Dict<String, fn(Int) -> Option<Vec<String>>>, local: Dict<String, fn(Int) -> Option<Vec<String>>>, alias: Dict<String, fn(Int) -> Option<Vec<String>>>, nested: CallbackGroup}\n",
            "  {direct: {\"direct\": direct_value}, returned: returned_callbacks(), local: local_callbacks(), alias: alias_callbacks(), nested: nested_callbacks()}\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    let module = lower_surface_ast(&parsed.tree);

    let lowered = lower_checked_surface_module(&module);

    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.expect("checked core should be built");
    for name in [
        "direct_value",
        "returned_value",
        "local_value",
        "alias_value",
        "nested_value",
    ] {
        let callback = core
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap_or_else(|| panic!("{name} should be lowered"));
        assert_eq!(callback.params[0].ty, CoreType::int(), "{name}");
        assert_eq!(
            callback.return_type,
            CoreType::option(CoreType::vec(CoreType::string())),
            "{name}"
        );
    }
}

#[test]
fn dictionary_value_callback_expected_type_reports_missing_context() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn missing_context(value)\n",
            "  \"ok\"\n",
            "end\n",
            "type GenericGroup<A>\n",
            "  GenericHandlers(callbacks: Dict<String, fn(A, Int) -> String>)\n",
            "end\n",
            "fn missing_generic_context(value, fixed) -> String\n",
            "  \"ok\"\n",
            "end\n",
            "pub fn unconstrained_value() -> String\n",
            "  let callbacks = {\"missing\": missing_context}\n",
            "  \"ok\"\n",
            "end\n",
            "pub fn non_concrete_value() -> String\n",
            "  let group = GenericHandlers({\"missing\": missing_generic_context})\n",
            "  \"ok\"\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    let module = lower_surface_ast(&parsed.tree);

    let diagnostics = analyze_surface_module(&module);

    assert_eq!(diagnostics.len(), 5, "{diagnostics:#?}");
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.id == "type.private_inference_incomplete"
            && diagnostic.message == "private parameter `value` has no inferred type"
    }));
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.id == "type.local_inference_incomplete"
            && diagnostic.message
                == "omitted local binding `callbacks` has no concrete inferred type"
    }));
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.id == "type.private_inference_incomplete"
            && diagnostic.message == "private parameter `fixed` has no inferred type"
    }));
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.id == "type.inference_ambiguous"
            && diagnostic.message == "constructor `GenericHandlers` needs type context"
    }));
}

#[test]
fn match_arm_expected_function_type_infers_private_callback_returns() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn first_item(value: Int)\n",
            "  Some([value])\n",
            "end\n",
            "fn next_item(value: Int)\n",
            "  Some([value + 1])\n",
            "end\n",
            "fn choose_item(flag: Bool) -> fn(Int) -> Option<Vec<Int>>\n",
            "  match flag\n",
            "    true => first_item\n",
            "    false => next_item\n",
            "  end\n",
            "end\n",
            "pub fn main() -> Option<Vec<Int>>\n",
            "  let callback: fn(Int) -> Option<Vec<Int>> = choose_item(false)\n",
            "  callback(1)\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    let module = lower_surface_ast(&parsed.tree);

    let lowered = lower_checked_surface_module(&module);

    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.expect("checked core should be built");
    for name in ["first_item", "next_item"] {
        let callback = core
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap_or_else(|| panic!("{name} should be lowered"));
        assert_eq!(
            callback.return_type,
            CoreType::option(CoreType::vec(CoreType::int())),
            "{name}"
        );
    }
}

#[test]
fn nested_conditional_collections_keep_each_callback_expected_type() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn first(value)\n  Some([value])\nend\n",
            "fn second(value)\n  Some([value])\nend\n",
            "fn third(value)\n  Some([value])\nend\n",
            "fn label(value)\n  Some([value])\nend\n",
            "fn predicate(value)\n  Some([value])\nend\n",
            "pub fn callbacks(flag: Bool, backup: Bool) -> {items: Dict<String, Vec<fn(Int) -> Option<Vec<Int>>>>, label: fn(String) -> Option<Vec<String>>, predicate: fn(Bool) -> Option<Vec<Bool>>}\n",
            "  {items: if flag\n",
            "    {\"first\": [first]}\n",
            "  else if backup\n",
            "    {\"second\": [second]}\n",
            "  else\n",
            "    begin\n",
            "      let callback = third\n",
            "      {\"third\": [callback]}\n",
            "    end\n",
            "  end, label: label, predicate: predicate}\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered
        .core
        .expect("callbacks should lower to checked core");
    for (name, expected) in [
        ("first", CoreType::int()),
        ("second", CoreType::int()),
        ("third", CoreType::int()),
        ("label", CoreType::string()),
        ("predicate", CoreType::bool()),
    ] {
        let function = core
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap();
        assert_eq!(function.params[0].ty, expected, "{name}");
        assert_eq!(
            function.return_type,
            CoreType::option(CoreType::vec(expected)),
            "{name}"
        );
    }
}

#[test]
fn callback_collection_context_does_not_constrain_unrelated_local() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn inferred(value)\n  Some([value])\nend\n",
            "fn unconstrained(value)\n  Some([value])\nend\n",
            "pub fn callbacks() -> Vec<fn(Int) -> Option<Vec<Int>>>\n",
            "  let unrelated = unconstrained\n",
            "  begin\n",
            "    let callback = inferred\n",
            "    let checked: Vec<fn(Int) -> Option<Vec<Int>>> = [callback]\n",
            "    ()\n",
            "  end\n",
            "  [inferred]\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 4, "{diagnostics:#?}");
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.id == "type.local_inference_incomplete"
                && diagnostic.message
                    == "omitted local binding `unrelated` has no concrete inferred type"
        }),
        "{diagnostics:#?}"
    );
    let missing_parameters = diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.id == "type.private_inference_incomplete"
                && diagnostic.message == "private parameter `value` has no inferred type"
        })
        .collect::<Vec<_>>();
    assert_eq!(missing_parameters.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        missing_parameters[0].span.as_ref().unwrap().start.line,
        4,
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics.iter().all(|diagnostic| {
            diagnostic
                .span
                .as_ref()
                .is_some_and(|span| span.start.line >= 4 && span.end.line <= 8)
        }),
        "contextual callback and explicit scope should remain valid: {diagnostics:#?}"
    );
}

#[test]
fn callback_return_discovery_keeps_collecting_after_first_conditional_branch() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn first(value)\n  Some([])\nend\n",
            "fn second(value)\n  Some([])\nend\n",
            "fn third(value)\n  Some([])\nend\n",
            "fn flags(value)\n  Some([])\nend\n",
            "pub fn results(flag: Bool, backup: Bool) -> {groups: Dict<String, Vec<Option<Vec<String>>>>, flags: Vec<Option<Vec<Bool>>>}\n",
            "  {groups: if flag\n",
            "    {\"first\": vec_map([1], first)}\n",
            "  else if backup\n",
            "    {\"second\": vec_map([2], second)}\n",
            "  else\n",
            "    {\"third\": vec_map([3], third)}\n",
            "  end, flags: vec_map([false], flags)}\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered
        .core
        .expect("callback results should lower to checked core");
    for (name, input, output) in [
        ("first", CoreType::int(), CoreType::string()),
        ("second", CoreType::int(), CoreType::string()),
        ("third", CoreType::int(), CoreType::string()),
        ("flags", CoreType::bool(), CoreType::bool()),
    ] {
        let function = core
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap();
        assert_eq!(function.params[0].ty, input, "{name}");
        assert_eq!(
            function.return_type,
            CoreType::option(CoreType::vec(output)),
            "{name}"
        );
    }
}

#[test]
fn callback_return_constraints_follow_scoped_aliases_and_module_owners() {
    use crate::semantic_model::Type;
    use crate::types::TypeEnvironment;
    for reversed in [false, true] {
        let mut sources = [("left", "Int", "String"), ("right", "String", "Bool")].map(
            |(owner, outer, inner)| {
                SourceFile::new(
                    format!("{owner}.veln"),
                    format!(
                        "mod {owner}\n\
                     fn outer(value: Int)\n []\nend\n\
                     fn inner(value: Int)\n []\nend\n\
                     pub fn results() -> Vec<Vec<{outer}>>\n\
                       let callback = outer\n\
                       begin\n\
                         let inner_callback = inner\n\
                         let checked: Vec<Vec<{inner}>> = vec_map([1], inner_callback)\n\
                         ()\n\
                       end\n\
                       vec_map([1], callback)\n\
                     end\n"
                    ),
                )
            },
        );
        if reversed {
            sources.reverse();
        }
        let module = merged_modules(sources.into());
        let diagnostics = analyze_surface_module(&module);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let environment = TypeEnvironment::from_module(&module);
        for (owner, callback, expected) in [
            ("left", "outer", Type::int()),
            ("left", "inner", Type::string()),
            ("right", "outer", Type::string()),
            ("right", "inner", Type::bool()),
        ] {
            let signature = environment
                .function_path_in_owner(&[callback.to_string()], Some(owner), None)
                .expect("callback should be inferred in its own module");
            assert_eq!(
                signature.return_type,
                Type::vec(expected),
                "{owner}::{callback}, reversed={reversed}"
            );
        }
    }
}

#[test]
fn private_callback_aliases_keep_the_terminal_declaration() {
    let cases = [
        ("two aliases", "  let f = cb\n  let g = f\n  g\n"),
        (
            "three aliases",
            "  let f = cb\n  let g = f\n  let h = g\n  h\n",
        ),
        (
            "annotated alias",
            "  let f = cb\n  let g: fn(Int) -> Int = f\n  let h = g\n  h\n",
        ),
    ];
    assert_source_cases(&cases.map(|(label, body)| (label, body, ())), |body, ()| {
        let source = SourceFile::new(
            "main.veln",
            format!("fn cb(x)\n  x\nend\npub fn sample() -> fn(Int) -> Int\n{body}end\n"),
        );
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let lowered = lower_checked_surface_module(&lower_surface_ast(&parsed.tree));
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.expect("checked callback must lower");
        let callback = core.functions.iter().find(|f| f.name == "cb").unwrap();
        assert_eq!(callback.params[0].ty, CoreType::int());
        assert_eq!(callback.return_type, CoreType::int());
    });
}

#[test]
fn a_shadowed_callback_name_does_not_constrain_the_private_declaration() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn cb(x)\n  x\nend\n",
            "pub fn sample(cb: fn(String) -> String) -> fn(String) -> String\n",
            "  let f = cb\n  let g = f\n  g\nend\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let diagnostics = analyze_surface_module(&lower_surface_ast(&parsed.tree));
    assert!(!diagnostics.is_empty());
    assert!(
        diagnostics
            .iter()
            .all(|d| d.id == "type.private_inference_incomplete"
                && d.span.as_ref().is_some_and(|span| span.start.line == 1)),
        "{diagnostics:#?}"
    );
}
