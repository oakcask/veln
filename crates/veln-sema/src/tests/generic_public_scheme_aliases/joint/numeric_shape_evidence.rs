use super::*;

fn assert_numeric_evidence(source: &str, constraints: &[&str], effects: &[&str], accepted: bool) {
    let (module, diagnostics) = analyze(source);
    let actual = diagnostics
        .iter()
        .filter(|d| d.id != "effect.missing_public")
        .map(|d| {
            assert!(
                matches!(d.id.as_str(), "type.mismatch" | "core.call_arity_mismatch"),
                "{source}\n{diagnostics:#?}"
            );
            d.details
                .as_object()
                .unwrap()
                .iter()
                .find(|(key, _)| key == "constraint")
                .and_then(|(_, value)| value.as_text())
                .unwrap_or(&d.id)
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, constraints, "{source}\n{diagnostics:#?}");
    super::argument_admission::assert_effects(&module, effects, source);
    assert_eq!(
        diagnostics.len(),
        constraints.len() + effects.len(),
        "{source}\n{diagnostics:#?}"
    );
    let checked = facts(&module, "wrapper");
    assert_eq!(
        checked.generic.values().any(|i| i.target_name == "consume"),
        accepted,
        "{source}"
    );
    let keep = checked
        .generic
        .values()
        .find(|i| i.target_name == "keep")
        .unwrap();
    assert_eq!(
        keep.params.as_slice(),
        &[Type::vec(Type::string())],
        "{source}"
    );
}

const CONTEXT: &str = "fn noisy<T>(x: T) -> T effects [random]\n x\nend\n\
    fn argument() -> Int effects [fs]\n 1\nend\n\
    fn float_argument() -> Float effects [fs]\n 1.0\nend\n\
    fn consume<T, effect E>(x: T) -> () effects [net]\n ()\nend\npub fn sink = consume\n\
    fn identity<T>(x: T) -> T\n x\nend\n\
    fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\npub fn kept = keep\n";

#[test]
fn propagation_operand_shape_agrees_with_admission_and_rollback() {
    for producer in ["produce", "renamed", "operand"] {
        for shape in [
            format!("{producer}<Float>(1.0)?"),
            format!("begin\n {producer}<Float>(1.0)?\nend"),
        ] {
            for explicit in [false, true] {
                let noisy = if explicit {
                    "noisy<Float>(float_argument())"
                } else {
                    "noisy(argument())"
                };
                for expression in [
                    format!("{noisy} + ({shape})"),
                    format!("({shape}) + {noisy}"),
                ] {
                    let completion = if explicit { "String" } else { "Int" };
                    let source = format!(
                        "{CONTEXT}fn produce<T, effect E>(x: T) -> Result<T, String>\n Ok(x)\nend\npub fn renamed = produce\n\
                         fn wrapper() -> Result<(), String>\n let operand = renamed\n let xs = []\n\
                         sink<Int>(begin\n let value = {expression}\n identity<Vec<{completion}>>(xs)\n 0\nend)\n\
                         kept<String>(xs)\n let fixed: Vec<String> = xs\n Ok(())\nend\n\
                         pub fn caller() -> ()\n wrapper()\n ()\nend\n"
                    );
                    assert_numeric_evidence(
                        &source,
                        if explicit { &[] } else { &["call_argument"] },
                        if explicit {
                            &["db", "fs", "net", "random"]
                        } else {
                            &["db", "fs"]
                        },
                        explicit,
                    );
                    let checked = facts(&analyze(&source).0, "wrapper");
                    if !explicit {
                        assert!(
                            !checked.generic.values().any(|i| i.target_name == "noisy"),
                            "{source}"
                        );
                    }
                    if explicit {
                        let declared = source.replace(
                            "pub fn caller() -> ()",
                            "pub fn caller() -> () effects [db, fs, net, random]",
                        );
                        assert!(analyze(&declared).1.is_empty(), "{declared}");
                    }
                }
            }
        }
    }
}

#[test]
fn block_local_schemes_preserve_fixed_numeric_instances() {
    for target in ["produce", "renamed"] {
        for bindings in [
            "",
            "let f = TARGET\n",
            "let first = TARGET\n let f = first\n",
        ] {
            let callee = if bindings.is_empty() { target } else { "f" };
            let operand = format!(
                "(begin\n {} {callee}<Float>(1.0)\nend)",
                bindings.replace("TARGET", target)
            );
            for expression in [format!("{operand} + 1.0"), format!("1.0 + {operand}")] {
                let source = format!(
                    "{CONTEXT}fn produce<T, effect E>(x: T) -> T effects [stdio]\n x\nend\npub fn renamed = produce\n\
                     fn wrapper() -> ()\n let xs = []\n sink<Int>(begin\n let value = {expression}\n\
                     identity<Vec<String>>(xs)\n 0\nend)\n kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                     pub fn caller() -> ()\n wrapper()\nend\n"
                );
                assert_numeric_evidence(&source, &[], &["db", "net", "stdio"], true);
                let (module, _) = analyze(&source);
                let checked = facts(&module, "wrapper");
                let instance = checked
                    .generic
                    .values()
                    .find(|i| i.target_name == "produce")
                    .unwrap();
                assert_eq!(instance.result, Type::float(), "{source}");
                assert_eq!(instance.params.as_slice(), &[Type::float()], "{source}");
                let declared = source.replace(
                    "pub fn caller() -> ()",
                    "pub fn caller() -> () effects [db, net, stdio]",
                );
                let (module, diagnostics) = analyze(&declared);
                assert!(diagnostics.is_empty(), "{declared}\n{diagnostics:#?}");
                assert!(lower_checked_surface_module(&module).diagnostics.is_empty());
            }
        }
    }
}

#[test]
fn explicit_operand_shape_survives_value_arity_rejection() {
    for target in ["produce", "renamed", "operand"] {
        for (arguments, ty, accepted, effects, constraints) in [
            (
                "",
                "Float",
                false,
                &["db", "fs"][..],
                &["core.call_arity_mismatch", "call_argument"][..],
            ),
            (
                "1.0, argument()",
                "Float",
                false,
                &["db", "fs"][..],
                &["core.call_arity_mismatch", "call_argument"][..],
            ),
            (
                "1.0",
                "Float",
                false,
                &["db", "fs", "stdio"][..],
                &["call_argument"][..],
            ),
            (
                "1",
                "Int",
                true,
                &["db", "fs", "net", "random", "stdio"][..],
                &[][..],
            ),
        ] {
            for reversed in [false, true] {
                let fixed = format!("{target}<{ty}>({arguments})");
                let expression = if reversed {
                    format!("noisy(argument()) + {fixed}")
                } else {
                    format!("{fixed} + noisy(argument())")
                };
                let completion = if accepted { "String" } else { "Int" };
                let source = format!(
                    "{CONTEXT}fn produce<T, effect E>(x: T) -> T effects [stdio]\n x\nend\npub fn renamed = produce\n\
                     fn wrapper() -> ()\n let operand = renamed\n let xs = []\n\
                     sink<Int>(begin\n let value = {expression}\n identity<Vec<{completion}>>(xs)\n 0\nend)\n\
                     kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                     pub fn caller() -> ()\n wrapper()\nend\n"
                );
                let constraints = if reversed && constraints.len() == 2 {
                    &["call_argument", "core.call_arity_mismatch"][..]
                } else {
                    constraints
                };
                assert_numeric_evidence(&source, constraints, effects, accepted);
                let (module, _) = analyze(&source);
                let checked = facts(&module, "wrapper");
                assert_eq!(
                    checked.generic.values().any(|i| i.target_name == "produce"),
                    accepted,
                    "{source}"
                );
                if !accepted {
                    assert!(
                        !checked.generic.values().any(|i| i.target_name == "noisy"),
                        "{source}"
                    );
                }
            }
        }
    }
}

#[test]
fn numeric_shape_prefix_completion_is_scoped_and_source_ordered() {
    for prefix in ["let concrete: Vec<SHAPE> = xs", "identity<Vec<SHAPE>>(xs)"] {
        for shape in ["Float", "Int"] {
            for explicit in [false, true] {
                for nested in [false, true] {
                    for reverse in [false, true] {
                        let fixed = format!(
                            "(begin\n {}\n head(xs)\nend)",
                            prefix.replace("SHAPE", shape)
                        );
                        let noisy = if explicit && shape == "Float" {
                            "noisy<Float>(float_argument())"
                        } else {
                            "noisy(argument())"
                        };
                        let expression = if reverse {
                            format!("{noisy} + {fixed}")
                        } else {
                            format!("{fixed} + {noisy}")
                        };
                        let accepted = explicit || shape == "Int";
                        let later = if accepted || !nested { shape } else { "String" };
                        let body = format!("let value = {expression}");
                        let body = if nested {
                            format!("sink<Int>(begin\n {body}\n 0\nend)")
                        } else {
                            body
                        };
                        let source = format!(
                            "{CONTEXT}fn head<T>(xs: Vec<T>) -> T\n head<T>(xs)\nend\n\
                             fn wrapper() -> ()\n let xs = []\n let before = kept<String>([\"before\"])\n\
                             {body}\n kept<{later}>(xs)\n let fixed: Vec<{later}> = xs\n ()\nend\n\
                             pub fn caller() -> ()\n wrapper()\nend\n"
                        );
                        assert_numeric_prefix_admission(&source, accepted, nested, later);
                    }
                }
            }
        }
    }
}

fn assert_numeric_prefix_admission(source: &str, accepted: bool, nested: bool, later: &str) {
    let (module, diagnostics) = analyze(source);
    let mismatches = diagnostics
        .iter()
        .filter(|d| d.id == "type.mismatch")
        .collect::<Vec<_>>();
    assert_eq!(
        mismatches.len(),
        usize::from(!accepted),
        "{source}\n{diagnostics:#?}"
    );
    if !accepted {
        assert!(
            format!("{:?}", mismatches[0].details).contains("call_argument"),
            "{diagnostics:#?}"
        );
        assert_eq!(
            &source[mismatches[0].span.as_ref().unwrap().start.offset
                ..mismatches[0].span.as_ref().unwrap().end.offset],
            "argument()"
        );
    }
    let effects: &[&str] = if accepted && nested {
        &["db", "fs", "net", "random"]
    } else if accepted {
        &["db", "fs", "random"]
    } else {
        &["db", "fs"]
    };
    super::argument_admission::assert_effects(&module, effects, source);
    assert_eq!(
        diagnostics.len(),
        effects.len() + mismatches.len(),
        "{source}\n{diagnostics:#?}"
    );
    let checked = facts(&module, "wrapper");
    assert_eq!(
        checked
            .generic
            .values()
            .filter(|i| i.target_name == "keep")
            .count(),
        2,
        "{source}"
    );
    assert!(
        checked
            .generic
            .values()
            .any(|i| i.target_name == "keep" && i.params.as_slice() == [Type::vec(Type::string())]),
        "{source}"
    );
    assert!(
        checked.generic.values().any(|i| i.target_name == "keep"
            && i.params.as_slice()
                == [Type::vec(if later == "String" {
                    Type::string()
                } else if later == "Float" {
                    Type::float()
                } else {
                    Type::int()
                })]),
        "{source}"
    );
    assert_eq!(
        checked.generic.values().any(|i| i.target_name == "consume"),
        accepted && nested,
        "{source}"
    );
    if accepted {
        let declared = source.replace(
            "pub fn caller() -> ()",
            &format!("pub fn caller() -> () effects [{}]", effects.join(", ")),
        );
        assert!(analyze(&declared).1.is_empty(), "{declared}");
    }
}

#[test]
fn numeric_prefix_shape_queries_have_bounded_work() {
    let measurements = [16, 32, 64].map(|depth| {
        let mut expression = "head(xs)".to_owned();
        for _ in 0..depth {
            expression = format!("identity({expression}) + (begin\n let alias = xs\n identity<Vec<Float>>(alias)\n head(alias)\nend)");
        }
        let source = format!(
            "fn identity<T>(x: T) -> T\n x\nend\n\
             fn head<T>(xs: Vec<T>) -> T\n head<T>(xs)\nend\n\
             fn wrapper() -> ()\n let xs = []\n let value = {expression}\n let fixed: Vec<Float> = xs\n ()\nend\n"
        );
        let parsed = parse(&SourceFile::new("main.veln", source));
        assert!(parsed.diagnostics.is_empty());
        let module = lower_surface_ast(&parsed.tree);
        crate::aggregate_type_join::reset_work();
        crate::aggregate_type_join::reset_bounded_frames();
        let started = std::time::Instant::now();
        let (diagnostics, clones) = crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let work = clones + crate::aggregate_type_join::take_work() + crate::aggregate_type_join::take_bounded_frames();
        eprintln!("numeric prefix depth={depth}: analyze={:?}, work={work}", started.elapsed());
        work
    });
    for pair in measurements.windows(2) {
        // Like the other structural numeric workload, cap doubling growth,
        // not noisy wall time. Prefix replay must not reopen full-body retries.
        assert!(pair[1] <= pair[0] * 5, "{measurements:?}");
    }
}

#[test]
fn numeric_shape_queries_capture_referenced_locals_not_the_whole_scope() {
    let measurements = [32, 64, 128].map(|count| {
        let mut source =
            "fn identity<T>(x: T) -> T\n x\nend\nfn wrapper() -> ()\n let value = 1.0\n".to_owned();
        for index in 0..count {
            source.push_str(&format!(" let unrelated{index} = [1, 2, 3]\n"));
        }
        for index in 0..32 {
            source.push_str(&format!(
                " let result{index} = identity(value) + identity(value)\n"
            ));
        }
        source.push_str(" ()\nend\n");
        let parsed = parse(&SourceFile::new("main.veln", source));
        assert!(parsed.diagnostics.is_empty());
        let module = lower_surface_ast(&parsed.tree);
        crate::semantic_model::reset_binding_clone_count();
        let diagnostics = analyze_surface_module(&module);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let clones = crate::semantic_model::binding_clone_count();
        eprintln!("numeric shape unrelated locals={count}: binding clones={clones}");
        clones
    });
    assert_eq!(measurements[0], measurements[1], "{measurements:?}");
    assert_eq!(measurements[1], measurements[2], "{measurements:?}");
}

#[test]
fn invalid_type_applications_do_not_invent_float_operand_evidence() {
    for target in ["produce", "renamed", "operand"] {
        for (types, diagnostic) in [
            ("Float, String", "type.type_argument_count"),
            ("Missing", "name.unresolved"),
        ] {
            let source = format!(
                "{CONTEXT}fn produce<T, effect E>(x: T) -> T effects [stdio]\n x\nend\npub fn renamed = produce\n\
                 fn wrapper() -> ()\n let operand = renamed\n let xs = []\n\
                 sink<Int>(begin\n let value = {target}<{types}>(1.0) + noisy(argument())\n identity<Vec<Int>>(xs)\n 0\nend)\n\
                 kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                 pub fn caller() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(
                diagnostics.iter().filter(|d| d.id == diagnostic).count(),
                1,
                "{source}\n{diagnostics:#?}"
            );
            assert!(
                diagnostics.iter().all(|d| d.id == diagnostic
                    || d.id == "effect.missing_public"
                    || (diagnostic == "name.unresolved" && d.id == "type.mismatch")),
                "{source}\n{diagnostics:#?}"
            );
            for mismatch in diagnostics.iter().filter(|d| d.id == "type.mismatch") {
                // The existing unresolved-type recovery can independently
                // reject the producer's Float value, not the sibling call.
                let span = mismatch.span.as_ref().unwrap();
                assert_eq!(&source[span.start.offset..span.end.offset], "1.0");
                assert!(format!("{:?}", mismatch.details).contains("Missing"));
            }
            // With no independently fixed Float shape, noisy<Int> is valid.
            // Only the rejected producer/enclosing sink lose invocation effects.
            super::argument_admission::assert_effects(&module, &["db", "fs", "random"], &source);
            let checked = facts(&module, "wrapper");
            assert!(!checked.generic.values().any(|i| i.target_name == "consume"));
            let keep = checked
                .generic
                .values()
                .find(|i| i.target_name == "keep")
                .unwrap();
            assert_eq!(keep.params.as_slice(), &[Type::vec(Type::string())]);
        }
    }
}

#[test]
fn rejected_prefix_calls_cannot_supply_tentative_numeric_shapes() {
    for binders in ["<T>", "<T, effect E>"] {
        for target in ["discard", "exported", "alias"] {
            for (bad, diagnostic) in [
                ("identity<Int, String>(1)", "type.type_argument_count"),
                ("missing()", "name.unresolved"),
            ] {
                let source = format!(
                    "{CONTEXT}fn discard{binders}(x: T, y: ()) -> () effects [stdio]\n ()\nend\npub fn exported = discard\n\
                     fn head<T>(xs: Vec<T>) -> T\n head<T>(xs)\nend\n\
                     fn wrapper() -> ()\n let alias = exported\n let xs = []\n let before = kept<String>([\"before\"])\n\
                     sink<Int>(begin\n let value = (begin\n {target}<Vec<Float>>(xs, {bad})\n\
                     identity<Vec<Int>>(xs)\n head(xs)\nend) + noisy(argument())\n 0\nend)\n\
                     kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                     pub fn caller() -> ()\n wrapper()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(
                    diagnostics.iter().filter(|d| d.id == diagnostic).count(),
                    1,
                    "{source}\n{diagnostics:#?}"
                );
                assert_eq!(diagnostics.len(), 4, "{source}\n{diagnostics:#?}");
                assert!(
                    !diagnostics.iter().any(|d| d.id == "type.mismatch"),
                    "{source}\n{diagnostics:#?}"
                );
                super::argument_admission::assert_effects(
                    &module,
                    &["db", "fs", "random"],
                    &source,
                );
                let checked = facts(&module, "wrapper");
                assert!(
                    !checked
                        .generic
                        .values()
                        .any(|i| i.target_name == "discard" || i.target_name == "consume"),
                    "{source}"
                );
                let keeps = checked
                    .generic
                    .values()
                    .filter(|i| i.target_name == "keep")
                    .collect::<Vec<_>>();
                assert_eq!(keeps.len(), 2, "{source}");
                assert!(
                    keeps
                        .iter()
                        .all(|i| i.params.as_slice() == [Type::vec(Type::string())]),
                    "{source}"
                );
            }
        }
    }
}

// The retained place shape only selects numeric mode. Rejection still discards
// invocation/completion while a deferred reference keeps its lexical identity.
#[test]
fn deferred_field_shapes_preserve_joint_admission_and_pending_rollback() {
    for peer in [
        // The independent Float leaf supplies the first capture needed to make
        // the later Float leaf's same-name replacement legal. Retained shapes
        // still cannot admit noisy or complete xs after a rejected call.
        "((begin\n x.value\n 1.0\nend) + (if true\n let x = {value: 1.5}\n x.value\nelse\n let x = {value: 1.5}\n x.value\nend))",
        "x.value",
        "(if true\n x.value\nelse\n x.value\nend)",
        "(match x\n {value: item} => item\nend)",
    ] {
        for explicit in [false, true] {
            let noisy = if explicit {
                "noisy<Float>(float_argument())"
            } else {
                "noisy(argument())"
            };
            let later = if explicit { "Int" } else { "String" };
            let source = format!(
                "{CONTEXT}fn wrapper() -> ()\n let x = {{value: 1.5}}\n let xs = []\n\
             defer\n sink<Int>(begin\n let value = {peer} + {noisy} + {peer}\n\
             identity<Vec<Int>>(xs)\n 0\nend)\n ()\nend\n\
             let x = {{value: 1}}\n let current: Int = x.value + x.value\n\
             kept<{later}>(xs)\n let fixed: Vec<{later}> = xs\n ()\nend\n\
             pub fn caller() -> ()\n wrapper()\nend\n"
            );
            // This helper checks the later String instance; use the successful
            // control's own Int completion separately below.
            if !explicit {
                assert_numeric_evidence(&source, &["call_argument"], &["db", "fs"], false);
            } else {
                let (module, diagnostics) = analyze(&source);
                super::argument_admission::assert_effects(
                    &module,
                    &["db", "fs", "net", "random"],
                    &source,
                );
                assert_eq!(diagnostics.len(), 4, "{diagnostics:#?}");
                let checked = facts(&module, "wrapper");
                assert!(checked.generic.values().any(|i| i.target_name == "consume"));
                let keep = checked
                    .generic
                    .values()
                    .find(|i| i.target_name == "keep")
                    .unwrap();
                assert_eq!(keep.params.as_slice(), &[Type::vec(Type::int())]);
                let declared = source.replace(
                    "pub fn caller() -> ()",
                    "pub fn caller() -> () effects [db, fs, net, random]",
                );
                let (module, diagnostics) = analyze(&declared);
                assert!(diagnostics.is_empty(), "{diagnostics:#?}");
                assert!(lower_checked_surface_module(&module).diagnostics.is_empty());
            }
        }
    }
}
