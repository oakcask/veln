use super::*;

const SUPPORT: &str = "fn discard<T>(value: T) -> ()\n ()\nend\n\
    fn make<T>(value: T) -> fn(T) -> ()\n discard\nend\n\
    fn consume<T, effect E>(accept: fn(fn() -> Int effects [...E]) -> (), value: fn() -> Int effects [...E]) -> () effects [net]\n ()\nend\npub fn sink = consume\n";

fn source(callee: &str, reverse: bool, written: bool, pure: bool) -> String {
    let clause = if written { " effects [net]" } else { "" };
    let wrappers = [
        format!(
            "fn w0() -> Int{clause}\n let local = ((sink))\n {callee}<Int>(make(w1), w0)\n 1\nend\n"
        ),
        format!(
            "fn w1() -> Int{clause}\n let local = ((sink))\n {callee}<Int>(make(w2), fixed)\n 1\nend\n"
        ),
        format!(
            "fn w2() -> Int{clause}\n let local = ((sink))\n {callee}<Int>(make(w0), w1)\n 1\nend\n"
        ),
    ];
    let wrappers = if reverse {
        wrappers.into_iter().rev().collect::<String>()
    } else {
        wrappers.concat()
    };
    format!(
        "{SUPPORT}fn fixed() -> Int{}\n 1\nend\n{wrappers}pub fn caller() -> Int{clause}\n w0()\nend\n",
        if pure { "" } else { " effects [net]" }
    )
}

#[test]
fn shared_row_orbits_keep_recursive_rejection_in_all_call_routes_and_orders() {
    for callee in ["consume", "sink", "local"] {
        for order in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let source = source(callee, false, false, false);
            let starts = [
                source.find("fn w0()").unwrap(),
                source.find("fn w1()").unwrap(),
                source.find("fn w2()").unwrap(),
                source.find("pub fn caller()").unwrap(),
            ];
            let source = format!(
                "{}{}{}",
                &source[..starts[0]],
                order
                    .into_iter()
                    .map(|index| &source[starts[index]..starts[index + 1]])
                    .collect::<String>(),
                &source[starts[3]..]
            );
            let (module, diagnostics) = analyze(&source);
            // Each invocation feeds its net requirement back into a callback
            // bound. Preserve those actual contravariant conflicts, not net in
            // a rejected signature nor the provisional pure/pure acceptance.
            assert_eq!(diagnostics.len(), 3, "{source}\n{diagnostics:#?}");
            for diagnostic in &diagnostics {
                assert_eq!(diagnostic.id, "type.mismatch", "{source}\n{diagnostics:#?}");
                assert_eq!(
                    diagnostic.message,
                    "expected `fn(fn() -> Int effects [net]) -> ()`, but found `fn(fn() -> Int) -> ()`"
                );
                let span = diagnostic.span.as_ref().unwrap();
                assert!(source[span.start.offset..span.end.offset].starts_with("make(w"));
            }
            let environment = TypeEnvironment::from_module(&module);
            for name in ["w0", "w1", "w2", "caller"] {
                assert!(
                    environment.function(name).unwrap().effects.is_empty(),
                    "{name}: {source}"
                );
                let checked = facts(&module, name);
                assert!(
                    checked
                        .generic
                        .values()
                        .all(|instance| instance.target_name != "consume")
                );
                assert!(checked.row_calls.is_empty());
            }
        }
    }
}

#[test]
fn shared_row_orbits_keep_written_and_pure_controls() {
    for callee in ["consume", "sink", "local"] {
        for reverse in [false, true] {
            for written in [false, true] {
                let source = source(callee, reverse, written, !written);
                let (module, diagnostics) = analyze(&source);
                if written {
                    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                } else {
                    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                    assert_eq!(diagnostics[0].id, "effect.missing_public");
                }
                let environment = TypeEnvironment::from_module(&module);
                for name in ["w0", "w1", "w2", "caller"] {
                    assert_eq!(
                        environment.function(name).unwrap().effects,
                        ["net"],
                        "{name}: {source}"
                    );
                }
                for name in ["w0", "w1", "w2"] {
                    assert!(
                        facts(&module, name)
                            .generic
                            .values()
                            .any(|instance| instance.target_name == "consume"),
                        "{name}: {source}"
                    );
                }
                if written {
                    let lowered = lower_checked_surface_module(&module);
                    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
                    assert!(lowered.core.is_some());
                    assert!(lowered.ir.is_some());
                }
            }
        }
    }
}

#[test]
fn shared_row_orbits_rollback_completion_but_keep_evaluation_and_later_instances() {
    for callee in ["consume", "sink", "local"] {
        for reverse in [false, true] {
            let source = source(callee, reverse, false, false)
                .replace(
                    "value: fn() -> Int effects [...E])",
                    "value: fn() -> Int effects [...E], xs: Vec<T>)",
                )
                .replace(
                    " let local = ((sink))",
                    " let local = ((sink))\n let xs = []",
                )
                .replace(
                    "make(w1), w0)",
                    "begin\n evaluate()\n identity<Vec<Int>>(xs)\n make(w1)\n end, w0, xs)",
                )
                .replace(
                    "make(w2), fixed)",
                    "begin\n evaluate()\n identity<Vec<Int>>(xs)\n make(w2)\n end, fixed, xs)",
                )
                .replace(
                    "make(w0), w1)",
                    "begin\n evaluate()\n identity<Vec<Int>>(xs)\n make(w0)\n end, w1, xs)",
                )
                .replace(
                    ", xs)\n 1\nend",
                    ", xs)\n kept<String>(xs)\n let fixed: Vec<String> = xs\n 1\nend",
                );
            let source = format!(
                "fn evaluate() -> () effects [fs]\n ()\nend\nfn identity<T>(x: T) -> T\n x\nend\nfn keep<T, effect E>(xs: Vec<T>) -> Vec<T>\n xs\nend\npub fn kept = keep\n{}",
                source.replace(
                    "pub fn caller() -> Int",
                    "pub fn caller() -> Int effects [fs]"
                )
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 3, "{source}\n{diagnostics:#?}");
            assert!(
                diagnostics.iter().all(|d| d.id == "type.mismatch"),
                "{source}\n{diagnostics:#?}"
            );
            let environment = TypeEnvironment::from_module(&module);
            for name in ["w0", "w1", "w2", "caller"] {
                assert_eq!(
                    environment.function(name).unwrap().effects,
                    ["fs"],
                    "{name}: {source}"
                );
            }
            for name in ["w0", "w1", "w2"] {
                let checked = facts(&module, name);
                assert_eq!(checked.generic.len(), 1, "{name}: {source}");
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(instance.target_name, "keep");
                assert_eq!(instance.result, Type::vec(Type::string()));
                assert!(checked.row_calls.is_empty());
            }
        }
    }
}

#[test]
fn shared_row_orbits_have_bounded_comparison_work_at_adjacent_sizes() {
    let work = [2, 4, 8].map(|groups| {
        let mut source = SUPPORT.to_string();
        source.push_str("fn fixed() -> Int effects [net]\n 1\nend\n");
        for index in 0..groups {
            let group = self::source("sink", index % 2 == 1, false, false);
            let start = group.find("fn w").unwrap();
            let mut group = group[start..].to_owned();
            for name in ["w0", "w1", "w2", "caller"] {
                group = group.replace(name, &format!("{name}_{index}"));
            }
            source.push_str(&group);
        }
        let parsed = parse(&SourceFile::new("main.veln", &source));
        assert!(parsed.diagnostics.is_empty());
        let module = lower_surface_ast(&parsed.tree);
        let started = std::time::Instant::now();
        // Unlike checkpoint-only metrics, this counts ordinary type clones in
        // the real tuple observations, retaining and collateral release too.
        let (diagnostics, work) =
            crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
        assert_eq!(diagnostics.len(), 3 * groups, "{diagnostics:#?}");
        assert!(diagnostics.iter().all(|d| d.id == "type.mismatch"));
        eprintln!(
            "shared row groups={groups}: analyze={:?}, type clone nodes={work}",
            started.elapsed()
        );
        work
    });
    for adjacent in work.windows(2) {
        assert!(adjacent[1] <= 3 * adjacent[0], "{work:?}");
    }
}

#[test]
fn shared_row_pipeline_stages_keep_distinct_occurrences_and_independent_effects() {
    for bound in [false, true] {
        let pipeline = if bound {
            "let first = accept_fs |> stage(pure)\n first |> consume(wrapper)"
        } else {
            "accept_fs |> stage(pure) |> consume(wrapper)"
        };
        let source = format!(
            "fn pure() -> Int\n 1\nend\n\
             fn accept_fs(callback: fn() -> Int effects [fs]) -> ()\n ()\nend\n\
             fn stage<effect E>(accept: fn(fn() -> Int effects [...E]) -> (), value: fn() -> Int effects [...E]) -> fn(fn() -> Int effects [fs]) -> () effects [] effects [fs]\n accept_fs\nend\n\
             fn consume<effect E>(accept: fn(fn() -> Int effects [...E]) -> (), value: fn() -> Int effects [...E]) -> fn(fn() -> Int effects [fs]) -> () effects [] effects [net]\n accept_fs\nend\n\
             fn wrapper() -> Int\n {pipeline}\n 1\nend\n\
             pub fn caller() -> Int effects [fs]\n wrapper()\nend\n"
        );
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.mismatch");
        let span = diagnostics[0].span.as_ref().unwrap();
        assert_eq!(
            &source[span.start.offset..span.end.offset],
            if bound {
                "first"
            } else {
                "accept_fs |> stage(pure)"
            }
        );
        let environment = TypeEnvironment::from_module(&module);
        for name in ["wrapper", "caller"] {
            assert_eq!(
                environment.function(name).unwrap().effects,
                ["fs"],
                "{name}: {source}"
            );
        }
        let checked = facts(&module, "wrapper");
        // An earlier accepted statement has a fact; a nested statement's fact
        // is rolled back with the outer invocation, but its fs evaluation stays.
        assert_eq!(checked.row_calls.len(), usize::from(bound));
    }
}

#[test]
fn shared_row_stable_admission_uses_one_snapshot_in_every_order_and_call_route() {
    for callee in ["consume", "sink", "local"] {
        for names in [["w2", "w3", "w4"], ["zeta", "alpha", "middle"]] {
            for order in [
                [0, 1, 2],
                [0, 2, 1],
                [1, 0, 2],
                [1, 2, 0],
                [2, 0, 1],
                [2, 1, 0],
            ] {
                let [a, b, c] = names;
                let bodies = [
                    format!(
                        "fn {a}() -> Int\n let local = ((sink))\n {callee}<Int>(make({b}), {c})\n 1\nend\n"
                    ),
                    format!(
                        "fn {b}() -> Int\n let local = ((sink))\n {callee}<Int>(make({a}), pure)\n 1\nend\n"
                    ),
                    format!(
                        "fn {c}() -> Int\n let local = ((sink))\n {callee}<Int>(make({c}), {b})\n 1\nend\n"
                    ),
                ];
                let source = format!(
                    "{SUPPORT}fn pure() -> Int\n 1\nend\n{}pub fn caller() -> Int effects [net]\n {c}()\nend\n",
                    order
                        .into_iter()
                        .map(|i| bodies[i].as_str())
                        .collect::<String>()
                );
                // From the shared pure base every invocation is compatible;
                // all three then require net and remain mutually compatible.
                // Another stable snapshot exists, but no observed rejection
                // justifies selecting it by declaration or lexical name order.
                let (module, diagnostics) = analyze(&source);
                assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                let environment = TypeEnvironment::from_module(&module);
                for name in names.into_iter().chain(["caller"]) {
                    assert_eq!(
                        environment.function(name).unwrap().effects,
                        ["net"],
                        "{name}: {source}"
                    );
                }
                for name in names {
                    let checked = facts(&module, name);
                    assert_eq!(
                        checked
                            .generic
                            .values()
                            .filter(|i| i.target_name == "consume")
                            .count(),
                        1,
                        "{name}: {source}"
                    );
                    assert!(checked.row_calls.is_empty(), "{name}: {source}");
                    let instance = checked
                        .generic
                        .values()
                        .find(|i| i.target_name == "consume")
                        .unwrap();
                    assert_eq!(instance.result, Type::unit());
                    assert_eq!(
                        instance.params[1],
                        Type::function(
                            vec![],
                            Type::int(),
                            if name == b {
                                vec![]
                            } else {
                                vec!["net".to_owned()]
                            }
                        ),
                        "{source}"
                    );
                }
                let lowered = lower_checked_surface_module(&module);
                assert!(
                    lowered.diagnostics.is_empty(),
                    "{source}\n{:#?}",
                    lowered.diagnostics
                );
                assert!(lowered.core.is_some());
                assert!(lowered.ir.is_some());
            }
        }
    }
}
