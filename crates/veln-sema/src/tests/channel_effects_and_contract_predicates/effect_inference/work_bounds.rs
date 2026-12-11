use super::*;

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
    for count in [64, 128, 256] {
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
        // Body-visit counts do not account for state snapshots. Pure growth
        // must not copy, hash, compare or retain a component orbit history.
        assert_eq!(counters.orbit_snapshots, 0, "{counters:?}");
        assert_eq!(counters.orbit_snapshot_entries, 0, "{counters:?}");
        assert_eq!(counters.orbit_hash_work, 0, "{counters:?}");
        assert_eq!(counters.orbit_equality_work, 0, "{counters:?}");
        assert_eq!(counters.orbit_peak_entries, 0, "{counters:?}");
        eprintln!(
            "effect cycle size={count}: analyze={:?}, counters={counters:?}",
            started.elapsed()
        );
    }
}

fn callback_effect_ring(count: usize, allowed: &str) -> SurfaceModule {
    let mut source = String::from(
        "pub effect Other\n value() -> Int\nend\nfn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\n",
    );
    for index in 0..count {
        source.push_str(&format!("fn cycle_{index:04}() -> Int\n"));
        if index + 1 == count {
            source.push_str(&format!(
                " sink<{{ cb: fn() -> Int effects [{allowed}] }}>({{ cb: cycle_0000 }})\n 1\nend\n",
            ));
        } else {
            source.push_str(&format!(" cycle_{:04}()\nend\n", index + 1));
        }
    }
    let parsed = parse(&SourceFile::new("main.veln", &source));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

fn measure_callback_effect_ring(
    count: usize,
    allowed: &str,
) -> crate::types::effect_inference_counters::Snapshot {
    let module = callback_effect_ring(count, allowed);
    crate::types::effect_inference_counters::reset();
    let started = std::time::Instant::now();
    let environment = crate::types::TypeEnvironment::from_module(&module);
    let counters = crate::types::effect_inference_counters::snapshot();
    let rejected = allowed == "Other";
    for index in 0..count {
        let effects = &environment
            .function(&format!("cycle_{index:04}"))
            .unwrap()
            .effects;
        let expected = if rejected {
            vec![]
        } else {
            vec!["net".to_owned()]
        };
        assert_eq!(effects, &expected);
    }
    // Exact functional evidence also runs the final checker, separately
    // from the measured environment pass.
    let diagnostics = analyze_surface_module(&module);
    assert_eq!(
        diagnostics.len(),
        usize::from(rejected),
        "{allowed}: {diagnostics:#?}"
    );
    if rejected {
        assert_eq!(diagnostics[0].id, "type.mismatch");
        assert!(counters.orbit_snapshots > 0, "{counters:?}");
    } else {
        assert_eq!(counters.orbit_snapshots, 0, "{counters:?}");
    }
    assert_callback_ring_checkpoint_bounds(count, counters);
    eprintln!(
        "callback effect ring size={count} allowed={allowed}: analyze={:?}, counters={counters:?}",
        started.elapsed()
    );
    counters
}

fn assert_callback_ring_checkpoint_bounds(
    count: usize,
    counters: crate::types::effect_inference_counters::Snapshot,
) {
    // Doubling checkpoints copy O(N log N) entries on this one-ring
    // workload, retain O(N), and hash only dirty/changed nodes. These
    // counters include the work omitted by the body-visit metric.
    let levels = count.ilog2() as usize + 1;
    assert!(counters.orbit_snapshots <= 8 * levels, "{counters:?}");
    assert!(
        counters.orbit_snapshot_entries <= 16 * count * levels,
        "{counters:?}"
    );
    assert!(counters.orbit_peak_entries <= 4 * count, "{counters:?}");
    assert!(counters.orbit_hash_work <= 64 * count, "{counters:?}");
    assert!(counters.orbit_equality_work <= 8 * count, "{counters:?}");
}

#[test]
fn callback_effect_rings_keep_one_checkpoint_and_bounded_snapshot_work() {
    for allowed in ["Other", "Other, net"] {
        let measurements =
            [16usize, 32, 64].map(|count| measure_callback_effect_ring(count, allowed));
        for adjacent in measurements.windows(2) {
            assert!(adjacent[1].orbit_snapshot_entries <= 3 * adjacent[0].orbit_snapshot_entries);
            assert!(adjacent[1].orbit_peak_entries <= 2 * adjacent[0].orbit_peak_entries);
            assert!(adjacent[1].orbit_hash_work <= 3 * adjacent[0].orbit_hash_work);
        }
    }
}
