use super::fixture::{analyze, facts};
use super::*;

const ROUTES: [&str; 5] = ["public", "local", "direct", "ordinary", "monomorphic"];
const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

fn source(route: &str, control: &str, names: [&str; 3], order: [usize; 3]) -> String {
    let [a, b, c] = names;
    let callback = if control == "widened" {
        "fn() -> Int effects [net]"
    } else {
        "fn() -> Int"
    };
    let consumer = match route {
        "ordinary" => "fn consume<T>(x: T) -> Int".to_owned(),
        "monomorphic" => format!("fn consume(x: {callback}) -> Int"),
        _ => "fn consume<T, effect E>(x: T) -> Int".to_owned(),
    };
    let callee = match route {
        "public" => "sink",
        "local" => "local",
        _ => "consume",
    };
    let types = if route == "monomorphic" {
        String::new()
    } else {
        format!("<{callback}>")
    };
    let local = if route == "local" {
        " let local = ((sink))\n"
    } else {
        ""
    };
    let bodies = [
        format!("fn {a}() -> Int\n{local} {c}()\n {b}()\n {callee}{types}({a})\nend\n"),
        format!("fn {b}() -> Int\n{local} {c}()\n {callee}{types}({a})\nend\n"),
        format!("fn {c}() -> Int\n {b}()\nend\n"),
    ];
    format!(
        "{consumer}{}\n 1\nend\n{}{}",
        if control == "pure" {
            ""
        } else {
            " effects [net]"
        },
        if ["public", "local"].contains(&route) {
            "pub fn sink = consume\n"
        } else {
            ""
        },
        order.map(|index| bodies[index].as_str()).concat(),
    )
}

#[test]
fn constant_comparison_orbits_reject_without_order_or_route_dependent_panics() {
    // Both consumers compare a throughout the repeated propagation interval.
    // Meanwhile b and c exchange net: comparison variation is not necessary
    // evidence of a non-monotone admission orbit.
    for route in ROUTES {
        for names in [["a", "b", "c"], ["zeta", "alpha", "middle"]] {
            for order in ORDERS {
                let source = source(route, "rejected", names, order);
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 2, "{source}\n{diagnostics:#?}");
                for diagnostic in &diagnostics {
                    assert_eq!(diagnostic.id, "type.mismatch", "{source}");
                    let span = diagnostic.span.as_ref().unwrap();
                    assert_eq!(&source[span.start.offset..span.end.offset], names[0]);
                    for kind in ["nested_type_incompatibility", "expected_type_origin"] {
                        assert!(
                            diagnostic.related.iter().any(|note| {
                                note.as_object().is_some_and(|fields| {
                                    fields.iter().any(|(key, value)| {
                                        key == "kind" && value.as_text() == Some(kind)
                                    })
                                })
                            }),
                            "{source}\n{diagnostic:#?}"
                        );
                    }
                }
                assert_signatures(&module, &names, &[], &source);
                for name in names {
                    let checked = facts(&module, name);
                    assert!(checked.generic.is_empty(), "{source}");
                    assert!(checked.row_calls.is_empty(), "{source}");
                    assert!(checked.generic_values.is_empty(), "{source}");
                }
            }
        }
    }
}

fn assert_signatures(
    module: &super::fixture::Fixture,
    names: &[&str],
    expected: &[&str],
    source: &str,
) {
    let environment = &module.environment;
    for name in names {
        let signature = environment.function(name).unwrap();
        let mut effects = signature.effects.clone();
        effects.sort();
        assert_eq!(effects, expected, "{name}: {source}");
        assert_eq!(signature.return_type, Type::int(), "{name}: {source}");
        assert!(signature.params.is_empty(), "{name}: {source}");
    }
}

#[test]
fn constant_comparison_orbit_controls_accept_pure_and_widened_consumers() {
    for route in ROUTES {
        for control in ["pure", "widened"] {
            for order in ORDERS {
                let source = source(route, control, ["a", "b", "c"], order);
                let (module, diagnostics) = analyze(&source);
                assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                assert_signatures(
                    &module,
                    &["a", "b", "c"],
                    if control == "pure" { &[] } else { &["net"] },
                    &source,
                );
                for name in ["a", "b"] {
                    assert_eq!(
                        facts(&module, name).generic.len(),
                        usize::from(!["ordinary", "monomorphic"].contains(&route)),
                        "{source}"
                    );
                }
                let lowered = lower_checked_surface_module(&module);
                assert!(
                    lowered.diagnostics.is_empty(),
                    "{source}\n{:?}",
                    lowered.diagnostics
                );
                assert!(lowered.core.is_some());
                assert!(lowered.ir.is_some());
            }
        }
    }
}

#[test]
fn constant_comparison_orbits_preserve_evaluation_locals_and_later_instances() {
    for route in ROUTES {
        for omitted_results in [false, true] {
            for order in ORDERS {
                let source = preservation_source(route, omitted_results, order);
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 2, "{source}\n{diagnostics:#?}");
                assert!(diagnostics.iter().all(|d| d.id == "type.mismatch"));
                assert_signatures(&module, &["a", "b", "c", "caller"], &["db", "fs"], &source);
                assert_signatures(&module, &["later"], &["net"], &source);
                for name in ["a", "b"] {
                    let checked = facts(&module, name);
                    assert_eq!(checked.generic.len(), 1, "{name}: {source}");
                    let instance = checked.generic.values().next().unwrap();
                    assert_eq!(instance.target_name, "keep", "{source}");
                    assert_eq!(instance.params[1], Type::vec(Type::string()), "{source}");
                    assert_eq!(instance.result, Type::vec(Type::string()), "{source}");
                    assert_eq!(
                        instance.params[0],
                        Type::function(vec![Type::string()], Type::string(), vec!["db".to_owned()]),
                        "{source}"
                    );
                    assert!(checked.row_calls.is_empty(), "{source}");
                    assert!(checked.generic_values.is_empty(), "{source}");
                }
                let checked = facts(&module, "later");
                assert_eq!(
                    checked.generic.len(),
                    usize::from(!["ordinary", "monomorphic"].contains(&route)),
                    "{source}"
                );
                if let Some(instance) = checked.generic.values().next() {
                    assert_eq!(instance.target_name, "consume");
                    assert_eq!(instance.params, [Type::string()]);
                    assert_eq!(instance.result, Type::int());
                }
            }
        }
    }
}

fn preservation_source(route: &str, omitted_results: bool, order: [usize; 3]) -> String {
    let source = source(route, "rejected", ["a", "b", "c"], order)
        .replace("fn() -> Int>", "fn() -> Int effects [fs, db]>")
        .replace("x: fn() -> Int)", "x: fn() -> Int effects [fs, db])");
    let callee = match route {
        "public" => "sink",
        "local" => "local",
        _ => "consume",
    };
    let types = if route == "monomorphic" {
        ""
    } else {
        "<fn() -> Int effects [fs, db]>"
    };
    let source = source.replace(
        &format!(" {callee}{types}(a)\n"),
        &format!(" let xs = []\n {callee}{types}(begin\n evaluate()\n identity<Vec<Int>>(xs)\n a\n end)\n kept<String>(text, xs)\n let fixed: Vec<String> = xs\n 1\n"),
    );
    let source = if omitted_results {
        source
            .replace("fn a() -> Int", "fn a()")
            .replace("fn b() -> Int", "fn b()")
            .replace("fn c() -> Int", "fn c()")
    } else {
        source
    };
    format!(
        "{source}fn evaluate() -> () effects [fs]\n ()\nend\n\
         fn identity<T>(x: T) -> T\n x\nend\n\
         fn text(x: String) -> String effects [db]\n x\nend\n\
         fn keep<T, effect R>(f: fn(T) -> T effects [...R], xs: Vec<T>) -> Vec<T> effects [...R]\n xs\nend\npub fn kept = keep\n\
         fn pure() -> Int\n 1\nend\n\
         pub fn caller() -> Int effects [fs, db]\n a()\nend\n\
         fn later() -> Int effects [net]\n {}\nend\n",
        if route == "monomorphic" {
            "consume(pure)"
        } else {
            "consume<String>(\"independent\")"
        },
    )
}

#[test]
fn constant_comparison_orbits_release_collateral_without_reviving_rejected_effects() {
    for route in ROUTES {
        for order in ORDERS {
            for core_bound in ["", " effects [db]"] {
                let source = source(route, "rejected", ["a", "b", "c"], order)
                    .replace("fn() -> Int>", &format!("fn() -> Int{core_bound}>"))
                    .replace("x: fn() -> Int)", &format!("x: fn() -> Int{core_bound})"))
                    .replace(
                        " c()\n b()",
                        " harmless<fn() -> Int effects [db]>(a)\n c()\n b()",
                    );
                let source = format!(
                    "{source}fn harmless<T, effect E>(callback: T) -> () effects [db]\n ()\nend\npub fn caller() -> Int effects [db]\n a()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 2, "{source}\n{diagnostics:#?}");
                assert!(diagnostics.iter().all(|d| d.id == "type.mismatch"));
                assert_signatures(&module, &["a", "caller"], &["db"], &source);
                assert_signatures(&module, &["b", "c"], &[], &source);
                let checked = facts(&module, "a");
                assert_eq!(checked.generic.len(), 1, "{source}");
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(instance.target_name, "harmless");
                assert_eq!(
                    instance.params,
                    [Type::function(vec![], Type::int(), vec!["db".to_owned()])]
                );
                assert!(facts(&module, "b").generic.is_empty(), "{source}");
            }
        }
    }
}

#[test]
fn constant_comparison_orbits_keep_written_effects_without_rejected_net() {
    for route in ROUTES {
        for order in ORDERS {
            let source = source(route, "rejected", ["a", "b", "c"], order)
                .replace("fn c() -> Int", "fn c() -> Int effects [fs]")
                .replace("fn() -> Int>", "fn() -> Int effects [fs]>")
                .replace("x: fn() -> Int)", "x: fn() -> Int effects [fs])");
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 2, "{source}\n{diagnostics:#?}");
            assert!(diagnostics.iter().all(|d| d.id == "type.mismatch"));
            assert_signatures(&module, &["a", "b", "c"], &["fs"], &source);
            assert!(facts(&module, "a").generic.is_empty());
            assert!(facts(&module, "b").generic.is_empty());
        }
    }
}

#[test]
fn constant_comparison_rejection_cannot_supply_private_parameter_constraints() {
    for order in ORDERS {
        let source = source("public", "rejected", ["a", "b", "c"], order)
            .replace(
                "<T, effect E>(x: T)",
                "<T, U, effect E>(x: T, callback: fn(U) -> Int)",
            )
            .replace("sink<fn() -> Int>(a)", "sink<fn() -> Int, Int>(a, latent)");
        let source = format!("{source}fn latent(value) -> Int\n 1\nend\n");
        let (module, diagnostics) = analyze(&source);
        assert!(
            diagnostics
                .iter()
                .all(|d| ["type.mismatch", "type.private_inference_incomplete"]
                    .contains(&d.id.as_str())),
            "{source}\n{diagnostics:#?}"
        );
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.id == "type.mismatch")
                .count(),
            2,
            "{source}\n{diagnostics:#?}"
        );
        let environment = &module.environment;
        assert_eq!(
            environment.function("latent").unwrap().params,
            [Type::Unknown],
            "{source}"
        );
        assert_signatures(&module, &["a", "b", "c"], &[], &source);
    }
}
