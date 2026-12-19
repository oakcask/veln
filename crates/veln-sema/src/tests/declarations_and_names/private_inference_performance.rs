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
fn unseeded_recursive_vector_returns_do_not_start_type_growth() {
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
    // Neither vector has an element independent of the cycle. No tentative
    // vector result is available to trigger another scan. An unchanged
    // call-site pass does not need a fresh body snapshot either.
    assert_eq!(counters.body_return_scans, 2, "{counters:#?}");
}

#[test]
fn reverse_order_divisor_return_replay_checks_each_body_a_bounded_number_of_times() {
    fn work(wrappers: usize) -> usize {
        // A declaration-order replay sees each caller before the callee that
        // invalidates its result. Keep this chain in reverse dependency order.
        let mut text = String::new();
        for index in (1..=wrappers).rev() {
            text.push_str(&format!(
                "fn wrap_{index}(x: Int)\n wrap_{}(x) + 1\nend\n",
                index - 1,
            ));
        }
        text.push_str("fn wrap_0(x: Int)\n x / 0\nend\n");
        let source = SourceFile::new("main.veln", text);
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);
        private_inference_counters::reset();
        let diagnostics = analyze_surface_module(&module);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.division_by_zero");
        private_inference_counters::snapshot().body_return_scans
    }

    let (small, large) = (work(32), work(64));
    assert!(
        small > 0 && large <= 2 * small,
        "32 wrappers: {small}; 64 wrappers: {large}"
    );
}

#[derive(Clone, Copy, Debug)]
enum RingDivisor {
    Nonzero,
    ZeroWithRecursiveDividend,
    ZeroWithKnownDividend,
}

fn deferred_return_ring(
    width: usize,
    divisor: RingDivisor,
    independent: Option<usize>,
) -> (
    TypeEnvironment,
    Vec<veln_diagnostics::Diagnostic>,
    private_inference_counters::Snapshot,
) {
    use std::fmt::Write as _;

    let mut source = String::new();
    for index in 0..width {
        let next = (index + 1) % width;
        let call = format!("f{next}(true)");
        let (dividend, divisor) = match (index, divisor) {
            (0, RingDivisor::ZeroWithRecursiveDividend) => (call.as_str(), 0),
            (0, RingDivisor::ZeroWithKnownDividend) => ("1", 0),
            _ => (call.as_str(), 1),
        };
        let tail = if Some(index) == independent {
            "2"
        } else {
            "alias"
        };
        writeln!(
            source,
            "fn f{index}(flag: Bool)
  let alias = begin
    let seed = if flag
      1
    else
      {call}
    end
    defer
      {dividend} / {divisor}
      ()
    end
    seed
  end
  {tail}
end"
        )
        .unwrap();
    }
    let parsed = parse(&SourceFile::new("main.veln", source));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    private_inference_counters::reset();
    let environment = TypeEnvironment::from_module(&module);
    let diagnostics =
        crate::pipeline::analyze_surface_module_with_environment_for_test(&module, &environment);
    (
        environment,
        diagnostics,
        private_inference_counters::snapshot(),
    )
}

#[test]
fn recursive_divisor_return_replay_bounds_body_and_dependency_work() {
    for width in [64, 128] {
        for (divisor, return_type) in [
            (RingDivisor::Nonzero, Type::int()),
            (RingDivisor::ZeroWithRecursiveDividend, Type::Unknown),
            (RingDivisor::ZeroWithKnownDividend, Type::Unknown),
        ] {
            let (environment, diagnostics, work) = deferred_return_ring(width, divisor, None);
            let label = format!("{width} functions, {divisor:?}");
            eprintln!(
                "{label}: {} body scans, {} reverse dependency edges",
                work.body_return_scans, work.body_return_dependent_edges
            );
            for index in 0..width {
                assert_eq!(
                    environment
                        .function(&format!("f{index}"))
                        .unwrap()
                        .return_type,
                    return_type,
                    "{label}: f{index}"
                );
            }
            match divisor {
                RingDivisor::Nonzero => {
                    assert!(diagnostics.is_empty(), "{label}: {diagnostics:#?}")
                }
                RingDivisor::ZeroWithKnownDividend => {
                    assert_eq!(diagnostics.len(), 1, "{label}: {diagnostics:#?}");
                    assert_eq!(diagnostics[0].id, "type.division_by_zero", "{label}");
                }
                // The final check does not know this dividend is Int. The
                // temporary candidate must not manufacture a divisor error.
                RingDivisor::ZeroWithRecursiveDividend => assert!(
                    diagnostics.iter().all(|d| d.id != "type.division_by_zero"),
                    "{label}: {diagnostics:#?}"
                ),
            }
            // Allow several passes over the sparse component. Count visits
            // as well as scans so work spent in a deduplicated queue counts.
            assert!(
                work.body_return_scans <= 6 * width + 8,
                "{label}: {work:#?}"
            );
            assert!(
                work.body_return_dependent_edges <= 8 * width + 8,
                "{label}: {work:#?}"
            );
        }
    }
}

#[test]
fn recursive_divisor_return_replay_preserves_an_independent_tail() {
    let (environment, diagnostics, _) =
        deferred_return_ring(3, RingDivisor::ZeroWithKnownDividend, Some(1));
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.division_by_zero");
    for (name, ty) in [
        ("f0", Type::Unknown),
        ("f1", Type::int()),
        ("f2", Type::Unknown),
    ] {
        assert_eq!(
            environment.function(name).unwrap().return_type,
            ty,
            "{name}"
        );
    }
}

#[test]
fn reverse_order_admitted_returns_only_recheck_callers_of_settled_results() {
    fn work(wrappers: usize) -> private_inference_counters::Snapshot {
        let mut text = String::new();
        for index in (1..=wrappers).rev() {
            // The written result of fixed does not admit the call until the
            // omitted return of its argument is known.
            text.push_str(&format!(
                "fn wrap_{index}(x: Int)\n fixed(wrap_{}(x))\nend\n",
                index - 1,
            ));
        }
        text.push_str("fn wrap_0(x: Int)\n x / 1\nend\nfn fixed(x: Int) -> Int\n x\nend\n");
        let source = SourceFile::new("main.veln", text);
        let parsed = parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);

        private_inference_counters::reset();
        let environment = TypeEnvironment::from_module(&module);
        let diagnostics = crate::pipeline::analyze_surface_module_with_environment_for_test(
            &module,
            &environment,
        );
        assert!(
            diagnostics.is_empty(),
            "{wrappers} wrappers: {diagnostics:#?}"
        );
        for index in 0..=wrappers {
            let name = format!("wrap_{index}");
            let signature = environment
                .function(&name)
                .unwrap_or_else(|| panic!("{name} missing"));
            assert_eq!(
                signature.return_type,
                crate::semantic_model::Type::int(),
                "{wrappers} wrappers: {name}"
            );
        }
        private_inference_counters::snapshot()
    }

    let (small, large) = (work(32), work(64));
    eprintln!(
        "admitted reverse chains (32/64 wrappers): body scans {}/{}, full snapshots {}/{}, signatures in full snapshots {}/{}",
        small.body_return_scans,
        large.body_return_scans,
        small.body_return_snapshots,
        large.body_return_snapshots,
        small.body_return_snapshot_signatures,
        large.body_return_snapshot_signatures,
    );
    assert!(
        small.body_return_scans >= 33 && large.body_return_scans <= 2 * small.body_return_scans,
        "body scans must grow at most linearly: 32 wrappers: {small:#?}; 64 wrappers: {large:#?}"
    );
    assert!(
        small.body_return_snapshots > 0
            && large.body_return_snapshots == small.body_return_snapshots
            && large.body_return_snapshot_signatures <= 2 * small.body_return_snapshot_signatures,
        "full signature rebuilds must not grow with depth: 32 wrappers: {small:#?}; 64 wrappers: {large:#?}"
    );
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
    assert_eq!(counters.body_return_snapshots, 0, "{counters:#?}");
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
    // Neither body reads a changing private return. The partial callback
    // result does not trigger a rescan of its own body.
    assert_eq!(counters.body_return_scans, 2, "{counters:#?}");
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
fn tentative_parameter_rechecks_bound_work_across_lexical_dependencies() {
    use std::fmt::Write as _;

    fn work(size: usize, chain: bool, divide: bool) -> private_inference_counters::Snapshot {
        let mut text = String::from(
            "fn f(flag: Bool)\n  let seed = if flag\n    1.0\n  else\n    f(true)\n  end\n  defer\n",
        );
        for i in 0..size {
            let argument = if chain && i > 0 {
                format!("a{}", i - 1)
            } else {
                "f(true)".to_owned()
            };
            writeln!(text, "    let a{i} = g{i}({argument})").unwrap();
        }
        if divide {
            writeln!(text, "    a{} / 0.0", size - 1).unwrap();
        }
        text.push_str("    ()\n  end\n  seed\nend\n");
        for i in 0..size {
            writeln!(text, "fn g{i}(n)\n  n\nend").unwrap();
        }
        let parsed = parse(&SourceFile::new("main.veln", text));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);
        private_inference_counters::reset();
        let environment = TypeEnvironment::from_module(&module);
        let diagnostics = crate::pipeline::analyze_surface_module_with_environment_for_test(
            &module,
            &environment,
        );
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        assert_eq!(
            environment.function("f").unwrap().return_type,
            Type::float()
        );
        for i in 0..size {
            let name = format!("g{i}");
            let signature = environment.function(&name).unwrap();
            assert_eq!(signature.params.as_slice(), &[Type::float()], "{name}");
            assert_eq!(signature.return_type, Type::float(), "{name}");
        }
        private_inference_counters::snapshot()
    }

    let mut failures = Vec::new();
    for (name, chain, divide) in [
        ("dependency chain", true, true),
        ("independent arguments", false, true),
        ("chain without division", true, false),
    ] {
        eprintln!("{name}: 80 and 160 parameters");
        let small = work(80, chain, divide);
        let large = work(160, chain, divide);
        for (metric, a, b) in [
            (
                "body scans",
                small.body_return_scans,
                large.body_return_scans,
            ),
            (
                "reverse visits",
                small.body_return_dependent_edges,
                large.body_return_dependent_edges,
            ),
            (
                "body snapshot signatures",
                small.body_return_snapshot_signatures,
                large.body_return_snapshot_signatures,
            ),
            (
                "call-site snapshot signatures",
                small.call_site_snapshot_signatures,
                large.call_site_snapshot_signatures,
            ),
            (
                "call-site discovery",
                small.call_site_discovery_scans,
                large.call_site_discovery_scans,
            ),
            (
                "call-site lines",
                small.call_site_lines,
                large.call_site_lines,
            ),
            (
                "trial contributor index scans",
                small.trial_call_site_index_scans,
                large.trial_call_site_index_scans,
            ),
            (
                "signature lookups",
                small.signature_lookup_steps,
                large.signature_lookup_steps,
            ),
        ] {
            if b > 2 * a {
                failures.push(format!(
                    "{name}: {metric}, expected at most {}, got {b} (80: {a})",
                    2 * a
                ));
            }
        }
        eprintln!("{name}: {small:?} → {large:?}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
