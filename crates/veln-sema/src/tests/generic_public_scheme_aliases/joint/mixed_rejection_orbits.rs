use super::*;

const ROUTES: [&str; 5] = ["public", "local", "direct", "ordinary", "monomorphic"];

fn source(route: &str, control: &str, names: [&str; 2], reverse: bool) -> String {
    let [a, b] = names;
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
        "direct" | "ordinary" | "monomorphic" => "consume",
        "local" => "local",
        _ => "sink",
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
    let first = format!(
        "fn {a}() -> Int{}\n{local}{} 1\nend\n",
        if control == "written" {
            " effects [net]"
        } else {
            ""
        },
        if control == "no_ordinary" {
            String::new()
        } else {
            format!(" {callee}{types}({b}())\n")
        },
    );
    let second = format!(
        "fn {b}() -> Int\n{local}{} {}\nend\n",
        if control == "no_callback" {
            String::new()
        } else {
            format!(" {callee}{types}({b})\n")
        },
        if control == "literal_tail" { "1" } else { a }.to_owned()
            + if control == "literal_tail" { "" } else { "()" },
    );
    let alias = if ["public", "local"].contains(&route) {
        "pub fn sink = consume\n"
    } else {
        ""
    };
    format!(
        "{consumer}{}\n 1\nend\n{alias}{}{}",
        if control == "pure" {
            ""
        } else {
            " effects [net]"
        },
        if reverse { &second } else { &first },
        if reverse { &first } else { &second },
    )
}

fn assert_effects(module: &SurfaceModule, names: &[&str], expected: &[&str]) {
    let environment = TypeEnvironment::from_module(module);
    for name in names {
        let signature = environment.function(name).unwrap();
        assert_eq!(signature.effects, expected, "{name}");
        assert_eq!(signature.return_type, Type::int(), "{name}");
        assert!(signature.params.is_empty(), "{name}");
    }
}

#[test]
fn mixed_rejection_orbits_recompute_after_retaining_callback_evidence() {
    for route in ROUTES {
        for names in [["a", "b"], ["zeta", "alpha"]] {
            for reverse in [false, true] {
                let source = source(route, "mixed", names, reverse);
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 2, "{source}\n{diagnostics:#?}");
                for diagnostic in &diagnostics {
                    assert_eq!(diagnostic.id, "type.mismatch", "{source}");
                    let span = diagnostic.span.as_ref().unwrap();
                    let argument = &source[span.start.offset..span.end.offset];
                    assert!(
                        [names[1].to_owned(), format!("{}()", names[1])]
                            .contains(&argument.to_owned()),
                        "{source}\n{diagnostic:#?}"
                    );
                    if route == "monomorphic" {
                        continue;
                    }
                    let kind = if argument == names[1] {
                        "expected_type_origin"
                    } else {
                        "explicit_instantiation"
                    };
                    assert!(
                        diagnostic.related.iter().any(|note| {
                            note.as_object().is_some_and(|fields| {
                                fields.iter().any(|(key, value)| {
                                    key == "kind" && value.as_text() == Some(kind)
                                })
                            })
                        }),
                        "{route}: {source}\n{diagnostic:#?}"
                    );
                }
                assert_effects(&module, &names, &[]);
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

#[test]
fn mixed_rejection_orbit_controls_keep_accepted_calls_and_written_effects() {
    for route in ROUTES {
        for reverse in [false, true] {
            for control in [
                "pure",
                "no_ordinary",
                "no_callback",
                "literal_tail",
                "widened",
                "written",
            ] {
                let source = source(route, control, ["a", "b"], reverse);
                let (module, diagnostics) = analyze(&source);
                let callback_rejected =
                    ["no_ordinary", "written", "literal_tail"].contains(&control);
                assert_eq!(
                    diagnostics.len(),
                    usize::from(control != "no_ordinary") + usize::from(callback_rejected),
                    "{control}: {source}\n{diagnostics:#?}"
                );
                assert!(
                    diagnostics.iter().all(|d| d.id == "type.mismatch"),
                    "{source}\n{diagnostics:#?}"
                );
                let effectful = ["widened", "written"].contains(&control);
                assert_effects(&module, &["a", "b"], if effectful { &["net"] } else { &[] });
                let checked = facts(&module, "b");
                assert_eq!(
                    checked.generic.len(),
                    usize::from(
                        !callback_rejected
                            && control != "no_callback"
                            && !["ordinary", "monomorphic"].contains(&route)
                    ),
                    "{source}"
                );
                assert!(checked.row_calls.is_empty(), "{source}");
            }
        }
    }
}

#[test]
fn mixed_rejection_orbits_preserve_evaluation_completion_and_independent_instances() {
    for route in ROUTES {
        for reverse in [false, true] {
            for omitted_results in [false, true] {
                let mut source = source(route, "mixed", ["a", "b"], reverse)
                    .replace("fn() -> Int>", "fn() -> Int effects [fs, db]>")
                    .replace("x: fn() -> Int)", "x: fn() -> Int effects [fs, db])");
                let callee = match route {
                    "direct" | "ordinary" | "monomorphic" => "consume",
                    "local" => "local",
                    _ => "sink",
                };
                let types = if route == "monomorphic" {
                    ""
                } else {
                    "<fn() -> Int effects [fs, db]>"
                };
                // The rejected callback block tentatively fixes xs to Int.
                // Only its later accepted String instance may complete xs.
                source = source.replace(
                    &format!(" {callee}{types}(b)\n"),
                    &format!(" let xs = []\n {callee}{types}(begin\n identity<Vec<Int>>(xs)\n b\n end)\n evaluate()\n kept<String>(text, xs)\n let fixed: Vec<String> = xs\n"),
                );
                if omitted_results {
                    source = source
                        .replace("fn a() -> Int", "fn a()")
                        .replace("fn b() -> Int", "fn b()");
                }
                source.push_str(
                    "fn evaluate() -> () effects [fs]\n ()\nend\n\
                     fn identity<T>(x: T) -> T\n x\nend\n\
                     fn text(x: String) -> String effects [db]\n x\nend\n\
                     fn keep<T, effect R>(f: fn(T) -> T effects [...R], xs: Vec<T>) -> Vec<T> effects [...R]\n xs\nend\npub fn kept = keep\n\
                     fn pure() -> Int\n 1\nend\n",
                );
                source.push_str(&format!(
                    "fn later() -> Int effects [net]\n {}\nend\npub fn caller() -> Int effects [fs, db]\n a()\nend\n",
                    if route == "monomorphic" {
                        "consume(pure)"
                    } else {
                        "consume<String>(\"independent\")"
                    }
                ));
                let (module, diagnostics) = analyze(&source);
                assert_eq!(diagnostics.len(), 2, "{source}\n{diagnostics:#?}");
                assert!(
                    diagnostics.iter().all(|d| d.id == "type.mismatch"),
                    "{source}\n{diagnostics:#?}"
                );
                let environment = TypeEnvironment::from_module(&module);
                for name in ["a", "b", "caller"] {
                    let signature = environment.function(name).unwrap();
                    let mut effects = signature.effects.clone();
                    effects.sort();
                    assert_eq!(effects, ["db", "fs"], "{name}: {source}");
                    assert_eq!(signature.return_type, Type::int(), "{name}: {source}");
                }
                assert_eq!(environment.function("later").unwrap().effects, ["net"]);
                assert!(facts(&module, "a").generic.is_empty(), "{source}");
                let checked = facts(&module, "b");
                assert_eq!(checked.generic.len(), 1, "{source}");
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
                let checked = facts(&module, "later");
                assert_eq!(
                    checked.generic.len(),
                    usize::from(!["ordinary", "monomorphic"].contains(&route)),
                    "{source}"
                );
                if let Some(instance) = checked.generic.values().next() {
                    assert_eq!(instance.target_name, "consume");
                    assert_eq!(instance.params.as_slice(), &[Type::string()]);
                    assert_eq!(instance.result, Type::int());
                }
            }
        }
    }
}

#[test]
fn mixed_rejection_single_owner_and_valid_widened_recursion_keep_their_boundaries() {
    for route in ROUTES {
        let source = source(route, "mixed", ["a", "b"], false)
            .replace(" 1\nend\nfn b() -> Int\n let local = ((sink))\n", "")
            .replace(" 1\nend\nfn b() -> Int\n", "")
            .replace(" a()\nend\n", " 1\nend\n")
            .replace("b()", "a()")
            .replace("(b)", "(a)");
        let (module, diagnostics) = analyze(&source);
        assert_eq!(diagnostics.len(), 2, "{source}\n{diagnostics:#?}");
        assert!(diagnostics.iter().all(|d| d.id == "type.mismatch"));
        // Unlike the two-owner orbit, this control reaches a fixed point:
        // the independent recursive argument evaluation still requires net.
        // Neither rejected consumer has an accepted instance fact.
        assert_effects(&module, &["a"], &["net"]);
        assert!(facts(&module, "a").generic.is_empty());
        for reverse in [false, true] {
            let source = self::source(route, "widened", ["a", "b"], reverse);
            // Keep a genuine two-owner recursion, but replace the ordinary
            // mismatch with an accepted peer call. Widening admits net.
            let source = source.replace("(b())", "(b)");
            let (module, diagnostics) = analyze(&source);
            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
            assert_effects(&module, &["a", "b"], &["net"]);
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
                "{source}\n{:#?}",
                lowered.diagnostics
            );
            assert!(lowered.core.is_some());
            assert!(lowered.ir.is_some());
        }
    }
}
