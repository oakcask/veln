use super::*;
use crate::semantic_model::Type;

fn invalid_callsite_binding_presence_work(binding_pairs: usize) -> usize {
    let mut text = String::from("fn subject() callsite\n");
    for index in 0..binding_pairs {
        text.push_str(&format!("  let value_{index} = 1\n  let callsite = 1\n"));
    }
    text.push_str("  callsite\nend\n");
    let source = SourceFile::new("main.veln", text);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);

    private_inference_counters::reset();
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(
        diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.id == "name.callsite_shadow")
            .count(),
        binding_pairs,
        "{diagnostics:#?}"
    );
    private_inference_counters::snapshot().callsite_builtin_presence_steps
}

#[test]
fn rejected_callsite_binding_presence_work_grows_linearly() {
    let smaller_size = 800;
    let larger_size = 1_000;
    let smaller_work = invalid_callsite_binding_presence_work(smaller_size);
    let larger_work = invalid_callsite_binding_presence_work(larger_size);

    assert!(
        larger_work * smaller_size <= smaller_work * larger_size,
        "callsite built-in presence work must grow linearly across adjacent invalid inputs: \
         {smaller_size} pairs required {smaller_work} steps, while {larger_size} pairs required \
         {larger_work} steps"
    );
}

#[test]
fn private_function_may_omit_boundary_annotations_when_inference_is_complete() {
    let source = SourceFile::new("main.veln", "fn answer()\n  1\nend\n");
    let parsed = parse(&source);
    let module = lower_surface_ast(&parsed.tree);

    let diagnostics = analyze_surface_module(&module);

    assert!(diagnostics.is_empty());
}

#[test]
fn recursive_begin_return_inference_stops_at_recursive_type_growth() {
    private_inference_counters::reset();
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn left()\n",
            "  begin\n",
            "    [right()]\n",
            "  end\n",
            "end\n",
            "\n",
            "fn right()\n",
            "  begin\n",
            "    [left()]\n",
            "  end\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    let module = lower_surface_ast(&parsed.tree);

    let diagnostics = analyze_surface_module(&module);
    let counters = private_inference_counters::snapshot();

    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(diagnostics.iter().all(|diagnostic| {
        diagnostic.id == "type.private_inference_incomplete"
            && diagnostic.message.contains("return type")
    }));
    assert_eq!(counters.body_return_scans, 6, "{counters:#?}");
}

#[test]
fn fully_annotated_private_modules_skip_private_inference_preparation() {
    private_inference_counters::reset();
    let module = merged_modules(
        (0..8)
            .map(|module_index| {
                let mut source = format!("mod annotated_{module_index}\n");
                for function_index in 0..6 {
                    source.push_str(&format!(
                        "fn helper_{function_index}(value: Int) -> Int\n  value\nend\n"
                    ));
                }
                SourceFile::new(format!("annotated_{module_index}.veln"), source)
            })
            .collect(),
    );

    let diagnostics = analyze_surface_module(&module);
    let counters = private_inference_counters::snapshot();

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(counters.signature_lookup_steps, 0, "{counters:#?}");
    assert_eq!(counters.body_return_scans, 0, "{counters:#?}");
    assert_eq!(counters.call_site_discovery_scans, 0, "{counters:#?}");
    assert_eq!(counters.call_site_scans, 0, "{counters:#?}");
    assert_eq!(
        counters.private_reference_candidate_scans, 0,
        "{counters:#?}"
    );
    assert_eq!(counters.private_reference_index_scans, 0, "{counters:#?}");
    assert_eq!(
        counters.prelude_callback_discovery_scans, 0,
        "{counters:#?}"
    );
    assert_eq!(counters.prelude_callback_scans, 0, "{counters:#?}");
}

#[test]
fn omitted_private_signature_chain_skips_unrelated_annotated_modules() {
    private_inference_counters::reset();
    let mut sources = vec![SourceFile::new(
        "target.veln",
        concat!(
            "mod target\n",
            "fn identity(value)\n",
            "  value\n",
            "end\n",
            "\n",
            "fn pass(value)\n",
            "  identity(value)\n",
            "end\n",
            "\n",
            "fn main() -> Int\n",
            "  pass(1)\n",
            "end\n",
        ),
    )];
    for module_index in 0..10 {
        sources.push(SourceFile::new(
            format!("unrelated_{module_index}.veln"),
            format!(
                "mod unrelated_{module_index}\n\
                 fn helper(value: Int) -> Int\n  value\nend\n"
            ),
        ));
    }
    let module = merged_modules(sources);

    let diagnostics = analyze_surface_module(&module);
    let counters = private_inference_counters::snapshot();

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert!(counters.body_return_scans > 0, "{counters:#?}");
    assert_eq!(counters.call_site_discovery_scans, 3, "{counters:#?}");
    assert!(counters.call_site_scans > 0, "{counters:#?}");
    assert_eq!(
        counters.private_reference_candidate_scans, 1,
        "{counters:#?}"
    );
    assert_eq!(counters.private_reference_index_scans, 3, "{counters:#?}");
    assert_eq!(
        counters.prelude_callback_discovery_scans, 0,
        "{counters:#?}"
    );
    assert_eq!(counters.prelude_callback_scans, 0, "{counters:#?}");
    assert!(
        counters.call_site_scans < 10,
        "call-site inference should not scan unrelated modules: {counters:#?}"
    );

    let environment = TypeEnvironment::from_module(&module);
    for name in ["identity", "pass"] {
        let function = environment
            .function(name)
            .unwrap_or_else(|| panic!("{name} should be present"));
        assert_eq!(
            function.params[0],
            crate::semantic_model::Type::int(),
            "{name}"
        );
        assert_eq!(
            function.return_type,
            crate::semantic_model::Type::int(),
            "{name}"
        );
    }
}

#[test]
fn omitted_private_reference_index_finds_calls_nested_in_collections() {
    private_inference_counters::reset();
    let source = SourceFile::new(
        "target.veln",
        concat!(
            "mod target\n",
            "fn identity(value)\n",
            "  value\n",
            "end\n",
            "\n",
            "fn main() -> {items: Vec<Int>}\n",
            "  {items: [identity(1)]}\n",
            "end\n",
        ),
    );
    let module = merged_modules(vec![source]);

    let diagnostics = analyze_surface_module(&module);
    let counters = private_inference_counters::snapshot();

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(
        counters.private_reference_candidate_scans, 1,
        "{counters:#?}"
    );
    assert_eq!(counters.private_reference_index_scans, 2, "{counters:#?}");
}

#[test]
fn omitted_private_signature_chain_skips_unrelated_annotated_functions_in_same_module() {
    private_inference_counters::reset();
    let mut source = String::from(
        "mod target\n\
         fn identity(value)\n  value\nend\n\
         \n\
         fn pass(value)\n  identity(value)\nend\n\
         \n\
         fn main() -> Int\n  pass(1)\nend\n",
    );
    for function_index in 0..12 {
        source.push_str(&format!(
            "\nfn annotated_{function_index}(value: Int) -> Int\n  value\nend\n"
        ));
    }
    let module = merged_modules(vec![SourceFile::new("target.veln", source)]);

    let diagnostics = analyze_surface_module(&module);
    let counters = private_inference_counters::snapshot();

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(counters.body_return_scans, 2, "{counters:#?}");
    assert_eq!(counters.call_site_discovery_scans, 15, "{counters:#?}");
    assert_eq!(counters.call_site_scans, 6, "{counters:#?}");
    assert_eq!(
        counters.private_reference_candidate_scans, 13,
        "{counters:#?}"
    );
    assert_eq!(counters.private_reference_index_scans, 3, "{counters:#?}");
    assert_eq!(
        counters.prelude_callback_discovery_scans, 0,
        "{counters:#?}"
    );
    assert_eq!(counters.prelude_callback_scans, 0, "{counters:#?}");

    let environment = TypeEnvironment::from_module(&module);
    for name in ["identity", "pass"] {
        let function = environment
            .function(name)
            .unwrap_or_else(|| panic!("{name} should be present"));
        assert_eq!(
            function.params[0],
            crate::semantic_model::Type::int(),
            "{name}"
        );
        assert_eq!(
            function.return_type,
            crate::semantic_model::Type::int(),
            "{name}"
        );
    }
}

#[test]
fn omitted_private_signature_index_ignores_local_candidate_name_shadows() {
    private_inference_counters::reset();
    let source = SourceFile::new(
        "target.veln",
        concat!(
            "mod target\n",
            "fn identity(value)\n",
            "  value\n",
            "end\n",
            "\n",
            "fn pass(value)\n",
            "  identity(value)\n",
            "end\n",
            "\n",
            "fn main() -> Int\n",
            "  pass(1)\n",
            "end\n",
            "\n",
            "fn parameter_shadow(identity: Int) -> Int\n",
            "  identity\n",
            "end\n",
            "\n",
            "fn local_shadow(value: Int) -> Int\n",
            "  let identity = value\n",
            "  identity\n",
            "end\n",
            "\n",
            "fn match_shadow(input: Option<Int>) -> Int\n",
            "  match input\n",
            "    Some(identity) => identity\n",
            "    None => 0\n",
            "  end\n",
            "end\n",
        ),
    );
    let module = merged_modules(vec![source]);

    let diagnostics = analyze_surface_module(&module);
    let counters = private_inference_counters::snapshot();

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(counters.body_return_scans, 2, "{counters:#?}");
    assert_eq!(counters.call_site_discovery_scans, 6, "{counters:#?}");
    assert_eq!(counters.call_site_scans, 6, "{counters:#?}");
    assert_eq!(
        counters.private_reference_candidate_scans, 4,
        "{counters:#?}"
    );
    assert_eq!(counters.private_reference_index_scans, 3, "{counters:#?}");
    assert_eq!(
        counters.prelude_callback_discovery_scans, 0,
        "{counters:#?}"
    );
    assert_eq!(counters.prelude_callback_scans, 0, "{counters:#?}");

    let environment = TypeEnvironment::from_module(&module);
    for name in ["identity", "pass"] {
        let function = environment
            .function(name)
            .unwrap_or_else(|| panic!("{name} should be present"));
        assert_eq!(
            function.params[0],
            crate::semantic_model::Type::int(),
            "{name}"
        );
        assert_eq!(
            function.return_type,
            crate::semantic_model::Type::int(),
            "{name}"
        );
    }
}

#[test]
fn prelude_callback_return_inference_skips_unrelated_annotated_helpers() {
    private_inference_counters::reset();
    let mut source = String::from(
        "mod target\n\
         fn nested(value)\n  Some([])\nend\n\
         \n\
         fn fixed(value)\n  \"ok\"\nend\n\
         \n\
         fn main() -> {nested: Vec<Option<Vec<String>>>, fixed: Vec<String>}\n\
           {\n\
             nested: vec_map([1], nested),\n\
             fixed: vec_map([1], fixed)\n\
           }\n\
         end\n",
    );
    for function_index in 0..12 {
        source.push_str(&format!(
            "\nfn annotated_{function_index}(value: Int) -> Int\n  value\nend\n"
        ));
    }
    let module = merged_modules(vec![SourceFile::new("target.veln", source)]);

    let diagnostics = analyze_surface_module(&module);
    let counters = private_inference_counters::snapshot();

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(counters.body_return_scans, 3, "{counters:#?}");
    assert_eq!(counters.call_site_discovery_scans, 15, "{counters:#?}");
    assert_eq!(counters.call_site_scans, 3, "{counters:#?}");
    assert_eq!(
        counters.private_reference_candidate_scans, 27,
        "{counters:#?}"
    );
    assert_eq!(counters.private_reference_index_scans, 5, "{counters:#?}");
    assert_eq!(
        counters.prelude_callback_discovery_scans, 1,
        "{counters:#?}"
    );
    assert_eq!(counters.prelude_callback_scans, 1, "{counters:#?}");

    let environment = TypeEnvironment::from_module(&module);
    let nested = environment
        .function("nested")
        .expect("nested callback should be present");
    assert_eq!(nested.params[0], crate::semantic_model::Type::int());
    assert_eq!(
        nested.return_type,
        crate::semantic_model::Type::option(crate::semantic_model::Type::vec(
            crate::semantic_model::Type::string(),
        ))
    );
    let fixed = environment
        .function("fixed")
        .expect("fixed callback should be present");
    assert_eq!(fixed.params[0], crate::semantic_model::Type::int());
    assert_eq!(fixed.return_type, crate::semantic_model::Type::string());
}

#[test]
fn prelude_callback_return_inference_has_zero_scan_when_helper_return_is_fixed() {
    private_inference_counters::reset();
    let mut source = String::from(
        "mod target\n\
         fn fixed(value)\n  \"ok\"\nend\n\
         \n\
         fn main() -> Vec<String>\n\
           vec_map([1], fixed)\n\
         end\n",
    );
    for function_index in 0..12 {
        source.push_str(&format!(
            "\nfn annotated_{function_index}(value: Int) -> Int\n  value\nend\n"
        ));
    }
    let module = merged_modules(vec![SourceFile::new("target.veln", source)]);

    let diagnostics = analyze_surface_module(&module);
    let counters = private_inference_counters::snapshot();

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(counters.body_return_scans, 1, "{counters:#?}");
    assert_eq!(counters.call_site_discovery_scans, 14, "{counters:#?}");
    assert_eq!(counters.call_site_scans, 2, "{counters:#?}");
    assert_eq!(
        counters.private_reference_candidate_scans, 13,
        "{counters:#?}"
    );
    assert_eq!(counters.private_reference_index_scans, 2, "{counters:#?}");
    assert_eq!(
        counters.prelude_callback_discovery_scans, 0,
        "{counters:#?}"
    );
    assert_eq!(counters.prelude_callback_scans, 0, "{counters:#?}");

    let environment = TypeEnvironment::from_module(&module);
    let fixed = environment
        .function("fixed")
        .expect("fixed callback should be present");
    assert_eq!(fixed.params[0], crate::semantic_model::Type::int());
    assert_eq!(fixed.return_type, crate::semantic_model::Type::string());
}

#[test]
fn fixed_calls_do_not_increase_initializer_revalidation_along_a_private_chain() {
    for helpers in [8, 24] {
        let plain = private_chain_work(helpers, "plain", "value");
        assert_eq!(plain.call_argument_rechecks, 0, "{helpers}: {plain:?}");
        for (case, expression) in [
            ("fixed call", "pass(value)"),
            ("lexical call", "local(value)"),
            ("lexical pipeline", "value |> local()"),
            ("qualified call", "fixed::pass(value)"),
            ("qualified pipeline", "value |> fixed::pass()"),
        ] {
            let work = private_chain_work(helpers, case, expression);
            assert_eq!(
                work.annotated_initializer_rechecks, 0,
                "{helpers} {case}: {work:?}"
            );
            assert_eq!(work.call_argument_rechecks, 0, "{helpers} {case}: {work:?}");
            assert_eq!(
                work.body_return_scans, plain.body_return_scans,
                "{helpers} {case}"
            );
            assert_eq!(
                work.call_site_scans, plain.call_site_scans,
                "{helpers} {case}"
            );
        }
        let refused = private_chain_work(helpers, "refused", "value / (1 - 1)");
        assert!(
            refused.annotated_initializer_rechecks >= helpers
                && refused.call_argument_rechecks >= helpers,
            "{helpers}: {refused:?}"
        );
    }
}

fn private_chain_work(
    helpers: usize,
    case: &str,
    expression: &str,
) -> private_inference_counters::Snapshot {
    let mut chain = String::from(
        "use fixed\nfn identity(value)\n  value\nend\nfn consume(value: Int) -> ()\n  ()\nend\n\
         fn pass(value: Int) -> Int\n  value\nend\n",
    );
    for index in 0..helpers {
        let preceding = if index == 0 {
            "value".to_owned()
        } else {
            format!("helper_{}(value)", index - 1)
        };
        let binding = if case.starts_with("lexical") {
            "  let local = pass\n"
        } else {
            ""
        };
        chain.push_str(&format!(
            "fn helper_{index}(value: Int)\n{binding}  let checked: Int = {expression}\n  consume(identity(checked))\n  {preceding}\nend\n",
        ));
    }
    // A clean source-ordered contribution remains; a refusal cannot replace or
    // conflict with it just because `checked` has a written Int annotation.
    chain.push_str("fn clean() -> Int\n  identity(2)\nend\n");
    let module = merged_modules_with_identities(vec![
        (
            "fixed",
            SourceFile::new(
                "fixed.veln",
                "pub fn pass(value: Int) -> Int\n  value\nend\n",
            ),
        ),
        ("chain", SourceFile::new("chain.veln", chain)),
    ]);
    private_inference_counters::reset();
    let (fixture, diagnostics) = crate::tests::analysis_fixture::from_module(module);
    let counters = private_inference_counters::snapshot();
    if case == "refused" {
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "type.division_by_zero")
                .count(),
            helpers,
            "{case}: {diagnostics:#?}"
        );
    } else {
        assert!(diagnostics.is_empty(), "{helpers} {case}: {diagnostics:#?}");
    }
    let identity = fixture.environment.function("identity").unwrap();
    assert_eq!(identity.params, [Type::int()], "{helpers} {case}");
    assert_eq!(identity.return_type, Type::int(), "{helpers} {case}");
    for index in 0..helpers {
        let helper = fixture
            .environment
            .function(&format!("helper_{index}"))
            .unwrap();
        assert_eq!(
            helper.return_type,
            Type::int(),
            "{helpers} {case} helper_{index}"
        );
    }
    eprintln!(
        "{helpers} {case}: {} return scans, {} call-site scans, {} initializer rechecks, {} call argument rechecks",
        counters.body_return_scans,
        counters.call_site_scans,
        counters.annotated_initializer_rechecks,
        counters.call_argument_rechecks
    );
    counters
}

#[test]
fn fixed_calls_preserve_the_first_independent_private_bound() {
    for (form, boolean, integer) in [
        ("plain", "true", "1"),
        ("lexical", "pass_bool(true)", "pass_int(1)"),
        ("lexical pipeline", "true |> pass_bool()", "1 |> pass_int()"),
        ("qualified", "fixed::pass_bool(true)", "fixed::pass_int(1)"),
        (
            "piped",
            "true |> fixed::pass_bool()",
            "1 |> fixed::pass_int()",
        ),
    ] {
        for (first, second, ty) in [
            (boolean, integer, Type::bool()),
            (integer, boolean, Type::int()),
        ] {
            let bindings = if form.starts_with("lexical") {
                "  let pass_bool = fixed::pass_bool\n  let pass_int = fixed::pass_int\n"
            } else {
                ""
            };
            let source = format!(
                "use fixed\nfn relay(value, divisor: Int) -> ()\n ()\nend\n\
                 fn caller(x: Int) -> ()\n{bindings} relay(\"not a bound\", x / 0)\n\
                 relay({first}, 1)\n relay({second}, 1)\n ()\nend\n"
            );
            let module = merged_modules_with_identities(vec![
                (
                    "fixed",
                    SourceFile::new(
                        "fixed.veln",
                        "pub fn pass_bool(value: Bool) -> Bool\n value\nend\npub fn pass_int(value: Int) -> Int\n value\nend\n",
                    ),
                ),
                ("chain", SourceFile::new("chain.veln", source)),
            ]);
            private_inference_counters::reset();
            let (fixture, diagnostics) = crate::tests::analysis_fixture::from_module(module);
            let work = private_inference_counters::snapshot();
            let label = format!("{form}, first argument {first}");
            assert_eq!(
                fixture.environment.function("relay").unwrap().params,
                [ty, Type::int()],
                "{label}: {diagnostics:?}"
            );
            assert_eq!(work.call_argument_rechecks, 1, "{label}: {work:?}");
            assert_eq!(
                diagnostics
                    .iter()
                    .map(|d| d.id.as_str())
                    .collect::<Vec<_>>(),
                ["type.division_by_zero", "type.mismatch"],
                "{label}: {diagnostics:?}"
            );
        }
    }
}
