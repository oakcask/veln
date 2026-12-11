use super::*;

pub(super) fn numeric_branch_leaf(leaf: &str) -> String {
    let (kind, result) = leaf.split_once('-').unwrap();
    let (left, right) = if result == "literal" {
        ("1", "2")
    } else {
        ("x.value", "x.value")
    };
    let branch = match kind {
        "if" => format!("if true\n {left}\nelse\n {right}\nend"),
        "match" => format!("match true\n true => {left}\n false => {right}\nend"),
        _ => unreachable!("{leaf}"),
    };
    if result == "begin" {
        format!("(begin\n {branch}\nend)")
    } else {
        format!("({branch})")
    }
}

// Keep both empty-capture and fixed-place inputs, and compare the same branch
// with/without defer and a block wrapper. Count work before query-cache lookup,
// not just private query misses. These bounds match the structured-leaf suite.
#[test]
fn branch_numeric_chains_have_linear_shape_discovery_work() {
    for kind in ["if", "match"] {
        for result in ["field", "literal", "begin"] {
            for prefix in ["", "deferred-"] {
                let leaf = format!("{prefix}{kind}-{result}");
                let mut measurements = Vec::<[usize; 5]>::new();
                for terms in [16, 32, 64, 128, 256] {
                    let work = measure_structured_numeric_work(&leaf, terms);
                    if let Some(previous) = measurements.last() {
                        for category in 0..work.len() {
                            assert!(
                                work[category] <= previous[category] * 2 + 64,
                                "leaf={leaf}, terms={terms}, category={category}: {measurements:?}, {work:?}"
                            );
                        }
                    }
                    measurements.push(work);
                }
            }
        }
    }
}

// A fixed input is not necessarily capture-independent: a preceding reference
// can authorize a branch-local replacement. Exercise that state transition at
// increasing sizes, alongside the capture-independent field-read control.
#[test]
fn capture_sensitive_branch_chains_have_linear_shape_discovery_work() {
    for (read_inside, capture) in [
        (false, "statement"),
        (true, "statement"),
        (true, "leaf"),
        (false, "peer"),
    ] {
        let mut measurements = Vec::<[usize; 5]>::new();
        for terms in [16, 32, 64, 128] {
            let read = if read_inside { " x.value\n" } else { "" };
            let branch = format!(
                "(if true\n{read} let x = {{value: 1}}\n x.value\n\
                 else\n{read} let x = {{value: 1}}\n x.value\nend)"
            );
            let mut expression = vec![branch; terms].join(" + ");
            if capture == "peer" {
                expression = format!("x.value + {expression}");
            }
            let preceding = if capture == "statement" {
                " x.value\n"
            } else {
                ""
            };
            let source = format!(
                "fn value() -> ()\n let x = {{value: 1}}\n defer\n{preceding}\
                 let sum = {expression}\n ()\nend\n ()\nend\n"
            );
            let work = measure_structured_numeric_source("capture-sensitive-if", terms, &source);
            if let Some(previous) = measurements.last() {
                for category in 0..work.len() {
                    assert!(
                        work[category] <= previous[category] * 2 + 64,
                        "capture={capture}, read_inside={read_inside}, terms={terms}, category={category}: {measurements:?}, {work:?}"
                    );
                }
            }
            measurements.push(work);
            // Count analysis separately, then verify the largest accepted source
            // still carries its scoped bindings through checked lowering.
            if terms == 128 {
                let (module, diagnostics) = analyze(&source);
                assert!(diagnostics.is_empty(), "{diagnostics:#?}");
                let lowered = lower_checked_surface_module(&module);
                assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
                assert!(lowered.core.is_some() && lowered.ir.is_some());
            }
        }
    }
    // Keep an equal-size, collision-free workload on the same counter path.
    for terms in [16, 32, 64, 128] {
        measure_structured_numeric_work("deferred-if-field", terms);
    }
}

#[test]
fn deferred_branch_shape_guard_checks_inputs_patterns_and_cleanup() {
    for (leaf, safe) in [
        ("if true\n x.value\nelse\n x.value\nend", true),
        (
            "if x.value > 0\n 1\nelse if x.value < 0\n 2\nelse\n 3\nend",
            true,
        ),
        ("match x\n {value: item} => item\nend", true),
        ("match true\n true => x.value\n false => x.value\nend", true),
        // Conditions and scrutinees matter even when both results are literal.
        ("if begin\n let x = 1\n true\nend\n 1\nelse\n 2\nend", false),
        (
            "if true\n 1\nelse if begin\n let x = 1\n true\nend\n 2\nelse\n 3\nend",
            false,
        ),
        (
            "match begin\n let x = 1\n true\nend\n true => 1\n false => 2\nend",
            false,
        ),
        ("match x\n {value: x} => x\nend", false),
        ("if true\n let x = 1\n x\nelse\n 2\nend", false),
        (
            "match true\n true => begin\n let x = 1\n x\nend\n false => 2\nend",
            false,
        ),
        ("if true\n defer\n ()\nend\n 1\nelse\n 2\nend", false),
        (
            "match true\n true => begin\n defer\n ()\nend\n 1\nend\n false => 2\nend",
            false,
        ),
    ] {
        let parsed = parse(&SourceFile::new(
            "main.veln",
            format!("fn value() -> Int\n {leaf}\nend\n"),
        ));
        assert!(
            parsed.diagnostics.is_empty(),
            "{leaf}: {:#?}",
            parsed.diagnostics
        );
        let module = lower_surface_ast(&parsed.tree);
        let veln_ast::BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
            panic!()
        };
        assert_eq!(
            crate::operator_rules::capture_independent_numeric_leaf(expr, |name| name == "x"),
            safe,
            "{leaf}"
        );
    }
}

// Analyze real source, not just the guard: an independent shape probe must not
// make a later reference precede a duplicate declaration, even inside an arm.
#[test]
fn deferred_branch_shapes_keep_first_capture_source_order() {
    for reference in [
        "if true\n x.value\nelse\n x.value\nend",
        "if x.value > 0.0\n 1.5\nelse if x.value < 0.0\n 2.5\nelse\n 3.5\nend",
        "match true\n true => x.value\n false => x.value\nend",
        "match x\n {value: item} => item\nend",
    ] {
        for shadow in [
            "begin\n let x = {value: 1.5}\n x.value\nend",
            "if true\n let x = {value: 1.5}\n x.value\nelse\n 1.5\nend",
            "match {value: {value: 1.5}}\n {value: x} => x.value\nend",
        ] {
            for reference_first in [false, true] {
                let expression = if reference_first {
                    format!("({reference}) + ({shadow}) + ({reference})")
                } else {
                    format!("({shadow}) + ({reference}) + ({reference})")
                };
                let source = format!(
                    "fn caller() -> ()\n let x = {{value: 1.5}}\n defer\n\
                     let sum = {expression}\n ()\nend\n\
                     let x = {{value: 2}}\n let current: Int = x.value + x.value\n ()\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                // A match pattern cannot shadow an outer name, even after
                // capture. Local let bindings use the captured-shadow rule.
                if reference_first && !shadow.starts_with("match") {
                    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                    assert!(lower_checked_surface_module(&module).diagnostics.is_empty());
                } else {
                    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                    assert_eq!(diagnostics[0].id, "name.duplicate");
                }
            }
        }
    }
}

// Unlike the all-Float controls above, the first operand's result is Int.
// Discovering the later Float mode still needs that operand's first capture.
#[test]
fn deferred_mixed_numeric_shapes_keep_first_capture_source_order() {
    for longer in [false, true] {
        for reference_first in [false, true] {
            let reference = "(begin\n x.value\n 1\nend)";
            let replacement = "(if true\n let x = {value: 1.5}\n x.value\nelse\n 1.5\nend)";
            let mut expression = if reference_first {
                format!("{reference} + {replacement}")
            } else {
                format!("{replacement} + {reference}")
            };
            if longer {
                expression.push_str(&format!(" + {reference}"));
            }
            let source = format!(
                "fn caller() -> ()\n let x = {{value: 1.5}}\n defer\n\
                 let sum = {expression}\n ()\nend\n ()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            if reference_first {
                assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
                assert!(lower_checked_surface_module(&module).diagnostics.is_empty());
            } else {
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
                assert_eq!(diagnostics[0].id, "name.duplicate");
            }
        }
    }
}

#[test]
fn deferred_branch_shapes_keep_arm_refinements_scoped() {
    let source = "pub type State\n Ready\n Closed\nend\n\
        fn mono(state: State::Ready) -> Float\n 1.5\nend\n\
        fn caller(state: State) -> ()\n let holder = {state: state}\n defer\n\
        let sum = (match holder.state\n Ready => mono(holder.state)\n Closed => 1.5\nend) + \
        (match holder.state\n Ready => mono(holder.state)\n Closed => 1.5\nend)\n\
        let invalid = mono(holder.state)\n ()\nend\n ()\nend\n";
    let (_, diagnostics) = analyze(source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.variant_mismatch");
    let span = diagnostics[0].span.as_ref().unwrap();
    assert_eq!(&source[span.start.offset..span.end.offset], "holder.state");
    assert!(span.start.offset > source.find("let invalid").unwrap());
    let (module, diagnostics) = analyze(&source.replace("let invalid = mono(holder.state)", ""));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
}

#[test]
fn branch_numeric_regions_freeze_external_input_eligibility_at_entry() {
    for leaf in [
        numeric_branch_leaf("if-field"),
        numeric_branch_leaf("match-field"),
        "(if true\n x.value\n let x = {value: 1}\n x.value\nelse\n x.value\nend)".to_owned(),
    ] {
        let parsed = parse(&SourceFile::new(
            "main.veln",
            format!("fn value() -> Int\n {leaf} + {leaf}\nend\n"),
        ));
        assert!(parsed.diagnostics.is_empty());
        let module = lower_surface_ast(&parsed.tree);
        let veln_ast::BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
            panic!()
        };
        let mut shapes = crate::operator_rules::LexicalNumericShapes::default();
        let mut input = Type::Record(vec![("value".into(), Type::Unknown)]);
        shapes.enter(expr, |name| (name == "x").then(|| input.clone()));
        input = Type::Record(vec![("value".into(), Type::float())]);
        let mut probes = 0;
        assert_eq!(
            shapes.shape_with_stable_leaves(expr, |_| {
                probes += 1;
                input.record_field("value").cloned()
            }),
            None
        );
        assert!(!shapes.needs_ordered_discovery(&[expr]));
        assert_eq!(
            shapes.shape_in_source_order(expr, |_| {
                probes += 1;
                Some(Type::int())
            }),
            None
        );
        assert_eq!(probes, 0, "pending inputs cannot become retained evidence");
    }
}
