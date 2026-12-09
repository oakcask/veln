use super::*;

#[test]
fn nested_expression_effects_preserve_private_dependencies_and_order() {
    for expression in [
        "[first(), second()]",
        "{first: first(), second: second()}",
        "{first(): second()}",
        "-first() + second()",
        "if first() > 0\n  second()\nelse if second() > 0\n  first()\nelse\n  0\nend",
        "match first()\n  0 => second()\n  _ => first()\nend",
    ] {
        let source = SourceFile::new(
            "main.veln",
            format!(
                "fn first() -> Int\n  stdio::println(\"first\")\n  1\nend\n\
                 fn second() -> Int\n  time::monotonic_ms()\nend\n\
                 pub fn main() -> Int\n  {expression}\n  0\nend\n"
            ),
        );
        let parsed = parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{expression}: {:?}",
            parsed.diagnostics
        );
        let module = lower_surface_ast(&parsed.tree);
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(diagnostics.len(), 2, "{expression}: {diagnostics:#?}");
        for diagnostic in &diagnostics {
            assert_eq!(diagnostic.id, "effect.missing_public");
            let details = diagnostic.details.to_json();
            assert!(
                details.contains("\"inferred_effects\":[\"stdio\",\"time\"]"),
                "{expression}: {details}"
            );
        }
    }
}

#[test]
fn pipeline_dependencies_revisit_callers_without_changing_effect_order() {
    for (body, rejected_target) in [
        ("first() |> merge(second())", false),
        ("let alias = merge\nfirst() |> alias(second())", false),
        ("first() |> choose()(second())", true),
        ("identity<Int>(first()) |> merge(second())", false),
    ] {
        let caller = format!("pub fn main() -> Int\n{body}\nend\n");
        let helpers = concat!(
            "fn first() -> Int\nstdio::println(\"first\")\n1\nend\n",
            "fn second() -> Int\ntime::monotonic_ms()\nend\n",
            "fn merge(left: Int, right: Int) -> Int\nleft + right\nend\n",
            "fn choose() -> fn(Int, Int) -> Int\nmerge\nend\n",
            "fn identity<T>(value: T) -> T\nvalue\nend\n",
        );
        for text in [format!("{caller}{helpers}"), format!("{helpers}{caller}")] {
            let source = SourceFile::new("main.veln", text);
            let parsed = parse(&source);
            assert!(
                parsed.diagnostics.is_empty(),
                "{body}: {:?}",
                parsed.diagnostics
            );
            let module = lower_surface_ast(&parsed.tree);
            let diagnostics = analyze_surface_module(&module);
            assert_eq!(
                diagnostics.len(),
                2 + usize::from(rejected_target),
                "{body}: {diagnostics:#?}"
            );
            assert_eq!(
                diagnostics
                    .iter()
                    .filter(|diagnostic| diagnostic.id == "type.pipeline_target")
                    .count(),
                usize::from(rejected_target),
                "{body}: {diagnostics:#?}",
            );
            for diagnostic in diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.id != "type.pipeline_target")
            {
                assert_eq!(
                    diagnostic.id, "effect.missing_public",
                    "{body}: {diagnostic:#?}"
                );
                assert!(
                    diagnostic
                        .details
                        .to_json()
                        .contains("\"inferred_effects\":[\"stdio\",\"time\"]"),
                    "{body}: {diagnostic:#?}",
                );
            }
        }
    }
}

#[test]
fn nested_handler_effects_keep_argument_effects_outside_the_handler() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "effect Ask\n  value() -> Int\nend\n",
            "fn provide(value: Int) -> Int\n  stdio::println(\"provide\")\n  value\nend\n",
            "handler ask(value: Int) for Ask\n  value() => provide(value)\nend\n",
            "fn compute() -> Int\n  time::monotonic_ms()\n  perform Ask::value()\nend\n",
            "pub fn main() -> Int\n",
            "  [handle compute() with ask(perform Ask::value())]\n",
            "  0\nend\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 3, "{diagnostics:#?}");
    for diagnostic in &diagnostics {
        assert_eq!(diagnostic.id, "effect.missing_public");
        let details = diagnostic.details.to_json();
        assert!(
            details.contains("\"inferred_effects\":[\"Ask\",\"time\",\"stdio\"]"),
            "{details}"
        );
    }
}

#[test]
fn private_handler_effect_inference_collects_each_operation_clause() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "effect Ask\n",
            "  text(value: String) -> Int\n",
            "  number(value: Int) -> Int\n",
            "end\n",
            "fn print_value(value: String) -> Int\n",
            "  stdio::println(value)\n",
            "  1\n",
            "end\n",
            "fn timestamp(value: Int) -> Int\n",
            "  time::monotonic_ms()\n",
            "  value\n",
            "end\n",
            "handler ask(fallback: String) for Ask\n",
            "  text(value) => print_value(fallback)\n",
            "  number(value) => timestamp(value)\n",
            "end\n",
            "fn compute() -> Int effects [Ask]\n",
            "  perform Ask::text(\"value\")\n",
            "  perform Ask::number(1)\n",
            "end\n",
            "pub fn main() -> Int\n",
            "  handle compute() with ask(\"fallback\")\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);

    let diagnostics = analyze_surface_module(&module);

    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    for diagnostic in &diagnostics {
        assert_eq!(diagnostic.id, "effect.missing_public");
        let details = diagnostic.details.to_json();
        assert!(
            details.contains("\"inferred_effects\":[\"stdio\",\"time\"]"),
            "{details}"
        );
    }
}

#[test]
fn infers_transitive_private_helper_effects_from_body() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "pub fn say(text: String) -> () effects [stdio]\n",
            "  stdio::println(text)\n",
            "end\n",
            "fn greet(text: String) -> ()\n",
            "  say(text)\n",
            "end\n",
            "pub fn main() -> ()\n",
            "  greet(\"hello\")\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    let module = lower_surface_ast(&parsed.tree);

    let diagnostics = analyze_surface_module(&module);

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(
        diagnostics[0].message,
        "public function uses undeclared effect `stdio`"
    );
    let details = diagnostics[0].details.to_json();
    assert!(details.contains("\"inferred_effects\":[\"stdio\"]"));
    assert!(details.contains("\"symbol\":\"greet\""));
    assert_eq!(diagnostics[0].related.len(), 1);
}

#[test]
fn infers_import_alias_call_effects_from_function_body() {
    let main_source = SourceFile::new(
        "main.veln",
        concat!(
            "mod app.main\n",
            "use app.console\n",
            "pub fn main() -> ()\n",
            "  console::say(\"hello\")\n",
            "end\n",
        ),
    );
    let console_source = SourceFile::new(
        "console.veln",
        concat!(
            "mod app.console\n",
            "pub fn say(text: String) -> () effects [stdio]\n",
            "  stdio::println(text)\n",
            "end\n",
        ),
    );
    let main = lower_surface_ast(&parse(&main_source).tree);
    let console = lower_surface_ast(&parse(&console_source).tree);
    let module = SurfaceModule {
        module: main.module,
        uses: main.uses,
        aliases: Vec::new(),
        effects: Vec::new(),
        handlers: Vec::new(),
        schemas: Vec::new(),
        types: main.types.into_iter().chain(console.types).collect(),
        module_values: Vec::new(),
        functions: main
            .functions
            .into_iter()
            .chain(console.functions)
            .collect(),
        invalid_names: Vec::new(),
    };

    let diagnostics = analyze_surface_module(&module);

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(
        diagnostics[0].message,
        "public function uses undeclared effect `stdio`"
    );
    let details = diagnostics[0].details.to_json();
    assert!(details.contains("\"inferred_effects\":[\"stdio\"]"));
    assert!(details.contains("\"symbol\":\"console::say\""));
}

#[test]
fn function_typed_value_calls_infer_declared_effects() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "pub fn main(callback: fn(String) -> () effects [stdio]) -> ()\n",
            "  callback(\"hello\")\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    let module = lower_surface_ast(&parsed.tree);

    let diagnostics = analyze_surface_module(&module);

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(
        diagnostics[0].message,
        "public function uses undeclared effect `stdio`"
    );
    let details = diagnostics[0].details.to_json();
    assert!(details.contains("\"symbol\":\"callback\""));
}

#[test]
fn bounded_effect_inference_preserves_private_propagation_paths() {
    struct Case {
        name: &'static str,
        sources: Vec<SourceFile>,
        expected_symbol: &'static str,
        expected_effects: &'static str,
        expect_handler_work: bool,
    }

    let cases = vec![
        Case {
            name: "private helper chain",
            sources: vec![SourceFile::new(
                "main.veln",
                concat!(
                    "fn terminal() -> ()\n",
                    "  stdio::println(\"terminal\")\n",
                    "end\n",
                    "\n",
                    "fn middle() -> ()\n",
                    "  terminal()\n",
                    "end\n",
                    "\n",
                    "pub fn main() -> ()\n",
                    "  middle()\n",
                    "end\n",
                ),
            )],
            expected_symbol: "middle",
            expected_effects: "\"inferred_effects\":[\"stdio\"]",
            expect_handler_work: false,
        },
        Case {
            name: "private handler retained effects",
            sources: vec![SourceFile::new(
                "main.veln",
                concat!(
                    "effect Ask\n",
                    "  value() -> Int\n",
                    "end\n",
                    "\n",
                    "fn provide(offset: Int) -> Int\n",
                    "  stdio::println(\"provider\")\n",
                    "  offset + 1\n",
                    "end\n",
                    "\n",
                    "handler ask(offset: Int) for Ask\n",
                    "  value() => provide(offset)\n",
                    "end\n",
                    "\n",
                    "fn compute() -> Int effects [Ask]\n",
                    "  perform Ask::value()\n",
                    "end\n",
                    "\n",
                    "pub fn main() -> Int\n",
                    "  handle compute() with ask(1)\n",
                    "end\n",
                ),
            )],
            expected_symbol: "ask",
            expected_effects: "\"inferred_effects\":[\"stdio\"]",
            expect_handler_work: true,
        },
        Case {
            name: "cyclic dependency graph",
            sources: vec![SourceFile::new(
                "main.veln",
                concat!(
                    "fn left() -> ()\n",
                    "  right()\n",
                    "end\n",
                    "\n",
                    "fn right() -> ()\n",
                    "  left()\n",
                    "  stdio::println(\"cycle\")\n",
                    "end\n",
                    "\n",
                    "pub fn main() -> ()\n",
                    "  left()\n",
                    "end\n",
                ),
            )],
            expected_symbol: "left",
            expected_effects: "\"inferred_effects\":[\"stdio\"]",
            expect_handler_work: false,
        },
    ];

    for case in cases {
        crate::types::effect_inference_counters::reset();
        let module = merged_modules(case.sources);

        let diagnostics = analyze_surface_module(&module);
        let counters = crate::types::effect_inference_counters::snapshot();

        assert_eq!(diagnostics.len(), 1, "{}: {diagnostics:#?}", case.name);
        assert_eq!(diagnostics[0].id, "effect.missing_public", "{}", case.name);
        let details = diagnostics[0].details.to_json();
        assert!(
            details.contains(case.expected_symbol),
            "{}: {details}",
            case.name
        );
        assert!(
            details.contains(case.expected_effects),
            "{}: {details}",
            case.name
        );
        assert!(counters.dependency_discovery_scans > 0, "{counters:#?}");
        assert!(counters.function_body_collections > 0, "{counters:#?}");
        assert_eq!(
            counters.handler_operation_clause_evaluations > 0,
            case.expect_handler_work,
            "{}: {counters:#?}",
            case.name
        );
    }
}

#[test]
fn effect_inference_updates_shared_function_and_handler_dependents() {
    crate::types::effect_inference_counters::reset();
    let module = merged_modules(vec![SourceFile::new(
        "main.veln",
        concat!(
            "effect Ask\n",
            "  value() -> Int\n",
            "end\n",
            "\n",
            "fn terminal() -> Int\n",
            "  stdio::println(\"terminal\")\n",
            "  1\n",
            "end\n",
            "\n",
            "fn direct() -> Int\n",
            "  terminal()\n",
            "end\n",
            "\n",
            "handler ask() for Ask\n",
            "  value() => terminal()\n",
            "end\n",
            "\n",
            "fn compute() -> Int effects [Ask]\n",
            "  perform Ask::value()\n",
            "end\n",
            "\n",
            "pub fn main() -> Int\n",
            "  direct()\n",
            "  handle compute() with ask()\n",
            "end\n",
        ),
    )]);

    let diagnostics = analyze_surface_module(&module);
    let counters = crate::types::effect_inference_counters::snapshot();

    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    let details = diagnostics[0].details.to_json();
    assert!(
        details.contains("\"inferred_effects\":[\"stdio\"]"),
        "{details}"
    );
    assert!(
        counters.handler_operation_clause_evaluations > 0,
        "{counters:#?}"
    );
    // Dependencies settle before their acyclic users, without repeated scans.
    assert_eq!(counters.changed_reevaluations, 0, "{counters:#?}");
    assert_eq!(counters.function_body_collections, 4, "{counters:#?}");
}

#[test]
fn bounded_effect_inference_preserves_stable_order_in_multi_effect_cycle() {
    crate::types::effect_inference_counters::reset();
    let module = merged_modules(vec![SourceFile::new(
        "main.veln",
        concat!(
            "fn z() -> Int\n",
            "  a()\n",
            "  stdio::println(\"z\")\n",
            "  1\n",
            "end\n",
            "\n",
            "fn a() -> Int\n",
            "  z()\n",
            "  time::monotonic_ms()\n",
            "end\n",
            "\n",
            "pub fn main() -> Int\n",
            "  z()\n",
            "end\n",
        ),
    )]);

    let diagnostics = analyze_surface_module(&module);
    let counters = crate::types::effect_inference_counters::snapshot();

    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(
        diagnostics[0].message,
        "public function uses undeclared effect `stdio`"
    );
    assert_eq!(diagnostics[1].id, "effect.missing_public");
    assert_eq!(
        diagnostics[1].message,
        "public function uses undeclared effect `time`"
    );
    let details = diagnostics[0].details.to_json();
    assert!(details.contains("\"symbol\":\"main\""), "{details}");
    assert!(
        details.contains("\"inferred_effects\":[\"stdio\",\"time\"]"),
        "{details}"
    );
    assert!(counters.changed_reevaluations > 0, "{counters:#?}");
}

#[test]
fn bounded_effect_inference_work_grows_linearly_for_unrelated_annotated_modules() {
    fn fixture(unrelated_count: usize) -> SurfaceModule {
        let mut sources = vec![SourceFile::new(
            "base.veln",
            concat!(
                "mod base\n",
                "effect Ask\n",
                "  value() -> Int\n",
                "end\n",
                "\n",
                "fn terminal() -> ()\n",
                "  stdio::println(\"terminal\")\n",
                "end\n",
                "\n",
                "fn middle() -> ()\n",
                "  terminal()\n",
                "end\n",
                "\n",
                "fn provide(offset: Int) -> Int\n",
                "  middle()\n",
                "  offset + 1\n",
                "end\n",
                "\n",
                "handler ask(offset: Int) for Ask\n",
                "  value() => provide(offset)\n",
                "end\n",
                "\n",
                "fn compute() -> Int effects [Ask]\n",
                "  perform Ask::value()\n",
                "end\n",
                "\n",
                "pub fn main() -> Int\n",
                "  handle compute() with ask(1)\n",
                "end\n",
            ),
        )];
        for module_index in 0..unrelated_count {
            sources.push(SourceFile::new(
                format!("annotated_{module_index}.veln"),
                format!(
                    "mod annotated_{module_index}\n\
                     fn helper_{module_index}(value: Int) -> Int\n  value\nend\n"
                ),
            ));
        }
        merged_modules(sources)
    }

    fn work_count(unrelated_count: usize) -> (usize, usize) {
        crate::types::effect_inference_counters::reset();
        let module = fixture(unrelated_count);
        let diagnostics = analyze_surface_module(&module);
        let counters = crate::types::effect_inference_counters::snapshot();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "effect.missing_public");
        let total = counters.dependency_discovery_scans
            + counters.function_body_collections
            + counters.handler_operation_clause_evaluations
            + counters.changed_reevaluations;
        (total, counters.changed_reevaluations)
    }

    const N: usize = 6;
    let (work_0, reevaluations_0) = work_count(0);
    let (work_n, reevaluations_n) = work_count(N);
    let (work_2n, reevaluations_2n) = work_count(2 * N);

    assert!(
        work_2n - work_n <= work_n - work_0,
        "W(0)={work_0}, W(N)={work_n}, W(2N)={work_2n}"
    );
    assert_eq!(
        reevaluations_n, reevaluations_0,
        "unrelated annotated modules should not add base dependency reevaluations"
    );
    assert_eq!(
        reevaluations_2n, reevaluations_0,
        "unrelated annotated modules should not add base dependency reevaluations"
    );
}

#[test]
fn nested_handler_effect_stack_work_grows_linearly() {
    fn work_count(depth: usize) -> usize {
        let mut expression = "perform Ask::value()".to_string();
        for _ in 0..depth {
            expression = format!("handle {expression} with ask()");
        }
        let source = SourceFile::new(
            "main.veln",
            format!(
                "effect Ask\n  value() -> Int\nend\n\
                 handler ask() for Ask\n  value() => 1\nend\n\
                 pub fn main() -> Int\n  {expression}\nend\n"
            ),
        );
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);

        crate::types::effect_inference_counters::reset();
        let diagnostics = analyze_surface_module(&module);
        let counters = crate::types::effect_inference_counters::snapshot();

        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        counters.handled_effect_stack_work
    }

    const N: usize = 8;
    let work_n = work_count(N);
    let work_2n = work_count(2 * N);

    assert_eq!(work_n, N);
    assert_eq!(work_2n, 2 * N);
}

#[test]
fn nested_handler_effect_membership_work_grows_linearly() {
    fn work_count(effect_count: usize) -> usize {
        let mut source_text = String::new();
        for index in 0..effect_count {
            source_text.push_str(&format!(
                "effect Effect{index}\n  value() -> Int\nend\n\
                 handler handler{index}() for Effect{index}\n  value() => {index}\nend\n"
            ));
        }

        let mut expression = "begin\n".to_string();
        for index in 0..effect_count {
            expression.push_str(&format!("  perform Effect{index}::value()\n"));
        }
        expression.push_str("  0\nend");
        for index in 0..effect_count {
            expression = format!("handle {expression} with handler{index}()");
        }
        source_text.push_str(&format!("pub fn main() -> Int\n  {expression}\nend\n"));

        let source = SourceFile::new("main.veln", source_text);
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);

        crate::types::effect_inference_counters::reset();
        let diagnostics = analyze_surface_module(&module);
        let counters = crate::types::effect_inference_counters::snapshot();

        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        counters.handled_effect_membership_work
    }

    const N: usize = 8;
    let work_n = work_count(N);
    let work_2n = work_count(2 * N);

    assert!(work_2n <= 2 * work_n, "W(N)={work_n}, W(2N)={work_2n}");
    assert_eq!(work_n, N);
    assert_eq!(work_2n, 2 * N);
}

#[test]
fn ordered_handler_effect_work_grows_linearly_with_distinct_argument_effects() {
    fn work_count(effect_count: usize) -> usize {
        let mut source_text = concat!(
            "effect Ask\n  value() -> Int\nend\n",
            "handler ask(offset: Int) for Ask\n  value() => offset\nend\n",
        )
        .to_string();
        for index in 0..effect_count {
            source_text.push_str(&format!("effect Retained{index}\n  value() -> Int\nend\n"));
        }
        source_text.push_str("fn main() -> Int\n  handle 0 with\n");
        for index in 0..effect_count {
            let separator = if index + 1 == effect_count { "" } else { "," };
            source_text.push_str(&format!(
                "    ask(perform Retained{index}::value()){separator}\n"
            ));
        }
        source_text.push_str("  end\nend\n");

        let source = SourceFile::new("main.veln", source_text);
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);

        crate::analysis::reset_ordered_handler_effect_work();
        let diagnostics = analyze_surface_module(&module);
        let work = crate::analysis::take_ordered_handler_effect_work();

        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        work
    }

    const N: usize = 32;
    let work_n = work_count(N);
    let work_2n = work_count(2 * N);

    assert_eq!(work_n, N);
    assert_eq!(work_2n, 2 * N);
}

#[test]
fn effect_provenance_reports_omitted_equivalent_paths() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "pub fn main() -> ()\n",
            "  stdio::print(\"one\")\n",
            "  stdio::println(\"two\")\n",
            "  stdio::eprint(\"three\")\n",
            "  stdio::eprintln(\"four\")\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    let module = lower_surface_ast(&parsed.tree);

    let diagnostics = analyze_surface_module(&module);

    assert_eq!(diagnostics.len(), 1);
    let details = diagnostics[0].details.to_json();
    assert!(details.contains("\"provenance_truncated\":true"));
    assert!(details.contains("\"omitted_path_count\":1"));
}

#[test]
fn effect_argument_signature_copy_work_grows_linearly_across_calls() {
    fn copied_signatures(count: usize) -> usize {
        let mut source = String::from("fn consume(value: Int) -> Int\n  value\nend\n");
        for index in 0..count {
            source.push_str(&format!(
                "fn helper_{index}(value: Int) -> Int\n  consume(value + 1)\nend\n"
            ));
        }
        let parsed = parse(&SourceFile::new("main.veln", source));
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);
        crate::types::effect_inference_counters::reset();
        let environment = crate::types::TypeEnvironment::from_module(&module);
        assert!(environment.function("helper_0").unwrap().effects.is_empty());
        let copies = crate::types::effect_inference_counters::snapshot().argument_signature_copies;
        assert!(
            copies > 0,
            "binary arguments must exercise checked argument inference"
        );
        assert!(
            copies <= module.functions.len(),
            "copied {copies} signatures for {count} calls"
        );
        copies
    }

    let work_n = copied_signatures(16);
    let work_2n = copied_signatures(32);
    let work_4n = copied_signatures(64);
    assert!(work_4n - work_2n <= 2 * (work_2n - work_n));
}

#[test]
fn effect_argument_signatures_follow_recursive_dependency_updates() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "pub fn main() -> ()\n",
            "  consume(1 + 1)\n",
            "  invoke(later, 1 + 1)\n",
            "end\n",
            "fn consume(value: Int) -> Int\n  value\nend\n",
            "fn invoke<effect E>(callback: fn() -> () effects [...E], count: Int) -> () effects [...E]\n",
            "  callback()\nend\n",
            "fn later() -> ()\n  if false\n    main()\n  end\n  stdio::println(\"later\")\nend\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "effect.missing_public");
    assert_eq!(
        diagnostics[0].message,
        "public function uses undeclared effect `stdio`"
    );
    assert!(crate::types::effect_inference_counters::snapshot().changed_reevaluations > 0);
}

#[test]
fn effect_function_lookup_work_is_linear_for_same_leaf_module_calls() {
    fn measure(count: usize) -> usize {
        let module = merged_modules(
            (0..count)
                .map(|index| {
                    let effect = if index % 2 == 0 {
                        "  stdio::println(\"leaf\")\n"
                    } else {
                        ""
                    };
                    SourceFile::new(
                        format!("module_{index}.veln"),
                        format!(
                            "mod module_{index}\nfn leaf() -> Int\n{effect}  1\nend\n\
                             fn caller() -> Int\n  leaf()\nend\n"
                        ),
                    )
                })
                .collect(),
        );
        crate::types::effect_inference_counters::reset();
        let environment = crate::types::TypeEnvironment::from_module(&module);
        for function in module
            .functions
            .iter()
            .filter(|function| function.name.as_deref() == Some("caller"))
        {
            let index = function
                .module_name
                .as_ref()
                .unwrap()
                .strip_prefix("module_")
                .unwrap()
                .parse::<usize>()
                .unwrap();
            let expected = if index % 2 == 0 {
                vec!["stdio"]
            } else {
                vec![]
            };
            assert_eq!(
                environment.function_for(function).unwrap().effects,
                expected
            );
        }
        let work = crate::types::effect_inference_counters::snapshot().function_lookup_work;
        assert!(work >= count * 2, "index construction must be counted");
        eprintln!("effect function lookup: modules={count} work={work}");
        work
    }

    let work = [16, 32, 64].map(measure);
    assert_eq!(work[2] - work[1], 2 * (work[1] - work[0]), "{work:?}");
}

#[test]
fn recursive_effect_components_revisit_only_changed_dependencies() {
    for count in [16, 32, 64] {
        let mut source = String::new();
        for index in 0..count {
            source.push_str(&format!(
                "fn cycle_{index}() -> ()\n cycle_{}()\n {}\nend\n",
                (index + 1) % count,
                if index + 1 == count {
                    "stdio::println(\"cycle\")"
                } else {
                    "()"
                }
            ));
        }
        let parsed = parse(&SourceFile::new("main.veln", source));
        assert!(parsed.diagnostics.is_empty());
        let module = lower_surface_ast(&parsed.tree);
        crate::types::effect_inference_counters::reset();
        let started = std::time::Instant::now();
        let environment = crate::types::TypeEnvironment::from_module(&module);
        let counters = crate::types::effect_inference_counters::snapshot();
        for index in 0..count {
            assert_eq!(
                environment
                    .function(&format!("cycle_{index}"))
                    .unwrap()
                    .effects,
                ["stdio"]
            );
        }
        assert!(
            counters.function_body_collections <= 4 * count,
            "{counters:?}"
        );
        assert_eq!(counters.dependency_discovery_scans, count);
        eprintln!(
            "effect cycle size={count}: analyze={:?}, counters={counters:?}",
            started.elapsed()
        );
    }
}
