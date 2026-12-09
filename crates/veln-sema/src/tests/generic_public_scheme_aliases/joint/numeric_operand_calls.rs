use super::producer_regressions::assert_producer_admission;
use super::*;

#[test]
fn joint_producers_reject_contextually_selected_ordinary_operand_calls() {
    for expression in [
        "identity(1) + 1.0",
        "1.0 + identity(1)",
        "identity(1) < 1.0",
        "1.0 >= identity(1)",
        "-identity(1)",
        "(begin\n identity(1)\nend) + 1.0",
        "1.0 + (begin\n identity(1)\nend)",
        "(begin\n identity(1)\nend) < 1.0",
        "-(begin\n identity(1)\nend)",
    ] {
        // A complete Float result context selects identity<Float>, whose Int
        // argument is invalid. Widening cannot admit that rejected invocation.
        let annotation = if expression.contains('<') || expression.contains('>') {
            ""
        } else {
            ": Float"
        };
        assert_producer_admission(
            &format!("let value{annotation} = {expression}"),
            "()",
            Some("type.mismatch"),
        );
    }
}

#[test]
fn fixed_operand_instances_keep_numeric_widening_and_invocation_effects() {
    for (binder, application) in [("<T, effect E>", "<Int>"), ("<T>", "<Int>"), ("", "")] {
        for inner in ["produce", "renamed", "alias"] {
            let call = format!("{inner}{application}(1)");
            for expression in [
                format!("{call} + 1.0"),
                format!("1.0 + {call}"),
                format!("{call} < 1.0"),
                format!("1.0 >= {call}"),
                format!("-{call}"),
                format!("(begin\n {call}\nend) + 1.0"),
                format!("1.0 + (begin\n {call}\nend)"),
                format!("(begin\n {call}\nend) < 1.0"),
                format!("-(begin\n {call}\nend)"),
            ] {
                for outer in ["consume", "sink", "local"] {
                    let ty = if binder.is_empty() { "Int" } else { "T" };
                    let annotation = if expression.contains(" < ") || expression.contains(" >= ") {
                        "Bool"
                    } else {
                        "Float"
                    };
                    let source = format!(
                        "fn produce{binder}(x: {ty}) -> {ty} effects [stdio]\n x\nend\n\
                         pub fn renamed = produce\n\
                         fn consume<T, effect E>(value: T) -> () effects [net]\n ()\nend\n\
                         pub fn sink = consume\n\
                         fn identity<T>(x: T) -> T\n x\nend\n\
                         fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\n\
                         pub fn kept = keep\nfn argument() -> () effects [fs]\n ()\nend\n\
                         fn wrapper() -> ()\n let alias = renamed\n let local = sink\n let xs = []\n\
                         {outer}<Int>(begin\n argument()\n let value: {annotation} = {expression}\n\
                         identity<Vec<String>>(xs)\n 0\nend)\n\
                         kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                         pub fn caller() -> ()\n wrapper()\nend\n"
                    );
                    let (module, diagnostics) = analyze(&source);
                    assert!(
                        diagnostics.iter().all(|d| d.id == "effect.missing_public"),
                        "{source}\n{diagnostics:#?}"
                    );
                    assert_eq!(diagnostics.len(), 4, "{source}\n{diagnostics:#?}");
                    super::argument_admission::assert_effects(
                        &module,
                        &["db", "fs", "net", "stdio"],
                        &source,
                    );
                    let checked = facts(&module, "wrapper");
                    if !binder.is_empty() {
                        // Ordinary-only explicit declaration calls may use the
                        // signature index instead of a retained checked instance.
                        if let Some(instance) = checked
                            .generic
                            .values()
                            .find(|i| i.target_name == "produce")
                        {
                            assert_eq!(instance.params.as_slice(), &[Type::int()]);
                            assert_eq!(instance.result, Type::int());
                        } else {
                            assert_eq!(binder, "<T>");
                        }
                    }
                    assert!(checked.generic.values().any(|i| i.target_name == "consume"));
                    let keep = checked
                        .generic
                        .values()
                        .find(|i| i.target_name == "keep")
                        .unwrap();
                    assert_eq!(keep.params.as_slice(), &[Type::vec(Type::string())]);
                    let (declared, diagnostics) = analyze(&source.replace(
                        "pub fn caller() -> ()",
                        "pub fn caller() -> () effects [db, fs, net, stdio]",
                    ));
                    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                    let lowered = lower_checked_surface_module(&declared);
                    assert!(
                        lowered.diagnostics.is_empty(),
                        "{source}\n{:#?}",
                        lowered.diagnostics
                    );
                }
            }
        }
    }
}

#[test]
fn inferred_operand_rejection_discards_its_invocation_but_not_argument_evaluation() {
    for outer in ["consume", "sink", "local"] {
        for (argument, completion, accepted) in [("1", "Int", false), ("1.0", "String", true)] {
            for float in [
                "1.0",
                "fixed<Float>(1.0)",
                "renamed<Float>(1.0)",
                "operand<Float>(1.0)",
            ] {
                for expression in [
                    format!("inferred(argument({argument})) + {float}"),
                    format!("{float} + inferred(argument({argument}))"),
                    format!("inferred(argument({argument})) < {float}"),
                    format!("{float} >= inferred(argument({argument}))"),
                    format!("-inferred(argument({argument}))"),
                ] {
                    let annotation = if expression.starts_with('-') {
                        ": Float"
                    } else {
                        ""
                    };
                    let source = format!(
                        "fn consume<T, effect E>(value: T) -> () effects [net]\n ()\nend\n\
                     pub fn sink = consume\nfn inferred<T>(x: T) -> T effects [stdio]\n x\nend\n\
                     fn fixed<T, effect E>(x: T) -> T\n x\nend\npub fn renamed = fixed\n\
                     fn identity<T>(x: T) -> T\n x\nend\n\
                     fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\npub fn kept = keep\n\
                     fn argument<T>(value: T) -> T effects [fs]\n value\nend\n\
                     fn wrapper() -> ()\n let operand = renamed\n let local = sink\n let xs = []\n\
                     {outer}<Int>(begin\n let value{annotation} = {expression}\n\
                     identity<Vec<{completion}>>(xs)\n 0\nend)\n\
                     kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                     pub fn caller() -> ()\n wrapper()\nend\n"
                    );
                    let (module, diagnostics) = analyze(&source);
                    let expected: &[&str] = if accepted {
                        &["db", "fs", "net", "stdio"]
                    } else {
                        &["db", "fs"]
                    };
                    super::argument_admission::assert_effects(&module, expected, &source);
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
                        assert_eq!(
                            mismatches[0]
                                .details
                                .as_object()
                                .unwrap()
                                .iter()
                                .find(|(name, _)| name == "constraint")
                                .and_then(|(_, value)| value.as_text()),
                            Some("call_argument")
                        );
                    }
                    assert_eq!(
                        diagnostics.len(),
                        expected.len() + mismatches.len(),
                        "{source}\n{diagnostics:#?}"
                    );
                    let checked = facts(&module, "wrapper");
                    assert_eq!(
                        checked
                            .generic
                            .values()
                            .filter(|i| i.target_name == "consume")
                            .count(),
                        usize::from(accepted),
                        "{source}"
                    );
                    let keep = checked
                        .generic
                        .values()
                        .find(|i| i.target_name == "keep")
                        .unwrap();
                    assert_eq!(keep.params.as_slice(), &[Type::vec(Type::string())]);
                }
            }
        }
    }
}

#[test]
fn widened_joint_operands_retain_inferred_callback_rows() {
    for inner in ["produce", "renamed", "alias"] {
        for expression in [
            format!("{inner}<Int>(noisy, 1) + 1.0"),
            format!("1.0 + {inner}<Int>(noisy, 1)"),
            format!("{inner}<Int>(noisy, 1) < 1.0"),
            format!("-{inner}<Int>(noisy, 1)"),
        ] {
            let ty = if expression.contains(" < ") {
                "Bool"
            } else {
                "Float"
            };
            let source = format!(
                "fn produce<T, effect E>(f: fn(T) -> T effects [...E], x: T) -> T effects [...E]\n f(x)\nend\n\
                 pub fn renamed = produce\nfn noisy(x: Int) -> Int effects [stdio]\n x\nend\n\
                 pub fn wrapper() -> {ty} effects [stdio]\n let alias = renamed\n {expression}\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
            let checked = facts(&module, "wrapper");
            let instance = checked
                .generic
                .values()
                .find(|i| i.target_name == "produce")
                .unwrap();
            assert_eq!(instance.result, Type::int());
            assert_eq!(instance.params[1], Type::int());
            assert_eq!(
                instance.params[0].function_effects().unwrap(),
                &["stdio".to_owned()]
            );
            let lowered = lower_checked_surface_module(&module);
            assert!(
                lowered.diagnostics.is_empty(),
                "{source}\n{:#?}",
                lowered.diagnostics
            );
        }
    }
}

#[test]
fn explicit_int_instances_do_not_widen_outside_numeric_operands() {
    for target in ["produce", "renamed", "alias"] {
        for (body, result) in [
            (format!("let value: Float = {target}<Int>(1)\n ()"), "()"),
            (format!("take({target}<Int>(1))"), "()"),
            (format!("{target}<Int>(1)"), "Float"),
        ] {
            let source = format!(
                "fn produce<T, effect E>(x: T) -> T\n x\nend\npub fn renamed = produce\n\
                 fn take(x: Float) -> ()\n ()\nend\n\
                 fn wrapper() -> {result}\n let alias = renamed\n {body}\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "type.mismatch");
            assert!(facts(&module, "wrapper").generic.is_empty(), "{source}");
        }
    }
}

#[test]
fn numeric_operand_context_probes_have_bounded_work() {
    let measurements = [16, 32, 64].map(|depth| {
        let mut expression = "operand<Float>(1.0)".to_owned();
        for _ in 0..depth {
            // No literal Float peer or outer Float annotation bypasses the
            // independent shape query. The local joint scheme has a fixed
            // Float result, while the ordinary call remains contextual.
            expression = format!("identity({expression}) + operand<Float>(0.0)");
        }
        let parsed = parse(&SourceFile::new(
            "main.veln",
            format!(
                "fn fixed<T, effect E>(x: T) -> T\n x\nend\npub fn renamed = fixed\n\
                 fn identity<T>(x: T) -> T\n x\nend\n\
                 fn wrapper() -> ()\n let operand = renamed\n let value = {expression}\n ()\nend\n"
            ),
        ));
        assert!(parsed.diagnostics.is_empty());
        let module = lower_surface_ast(&parsed.tree);
        crate::aggregate_type_join::reset_work();
        crate::aggregate_type_join::reset_bounded_frames();
        let started = std::time::Instant::now();
        let (diagnostics, clones) =
            crate::semantic_model::measure_type_clone_nodes(|| analyze_surface_module(&module));
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let work = clones
            + crate::aggregate_type_join::take_work()
            + crate::aggregate_type_join::take_bounded_frames();
        eprintln!(
            "numeric operand probes depth={depth}: analyze={:?}, work={work}",
            started.elapsed()
        );
        work
    });
    for pair in measurements.windows(2) {
        // Match the structural-numeric query bound: no branching speculative
        // full-body admission at each operator level. Wall time is descriptive.
        assert!(pair[1] <= pair[0] * 5, "{measurements:?}");
    }
}

#[test]
fn rejected_float_shapes_still_contextualize_sibling_invocations() {
    for outer in ["consume", "sink", "local"] {
        for expression in [
            "(inferred(argument()) + 1.0) + noisy(argument())",
            "noisy(argument()) + (inferred(argument()) + 1.0)",
            "(inferred(argument()) + 1.0) + (begin\n noisy(argument())\nend)",
            "(begin\n noisy(argument())\nend) + (inferred(argument()) + 1.0)",
            "produce<Float>(argument()) + noisy(argument())",
            "noisy(argument()) + produce<Float>(argument())",
            "operand<Float>(argument()) + noisy(argument())",
        ] {
            let source = format!(
                "fn produce<T, effect E>(x: T) -> T effects [stdio]\n x\nend\npub fn renamed = produce\n\
                 fn inferred<T>(x: T) -> T effects [time]\n x\nend\n\
                 fn noisy<T>(x: T) -> T effects [random]\n x\nend\n\
                 fn consume<T, effect E>(value: T) -> () effects [net]\n ()\nend\npub fn sink = consume\n\
                 fn identity<T>(x: T) -> T\n x\nend\n\
                 fn keep<T, effect E>(xs: Vec<T>) -> Vec<T> effects [db]\n xs\nend\npub fn kept = keep\n\
                 fn argument() -> Int effects [fs]\n 1\nend\n\
                 fn wrapper() -> ()\n let operand = renamed\n let local = sink\n let xs = []\n\
                 {outer}<Int>(begin\n let value = {expression}\n identity<Vec<Int>>(xs)\n 0\nend)\n\
                 kept<String>(xs)\n let fixed: Vec<String> = xs\n ()\nend\n\
                 pub fn caller() -> ()\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            super::argument_admission::assert_effects(&module, &["db", "fs"], &source);
            assert_eq!(diagnostics.len(), 4, "{source}\n{diagnostics:#?}");
            assert_eq!(
                diagnostics
                    .iter()
                    .filter(|d| d.id == "type.mismatch")
                    .count(),
                2,
                "{source}\n{diagnostics:#?}"
            );
            let checked = facts(&module, "wrapper");
            assert!(
                !checked.generic.values().any(|i| i.target_name == "consume"),
                "{source}"
            );
            let keep = checked
                .generic
                .values()
                .find(|i| i.target_name == "keep")
                .unwrap();
            assert_eq!(keep.params.as_slice(), &[Type::vec(Type::string())]);
        }
    }
}
